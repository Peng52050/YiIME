package app.yima.inputmethod.core.store

import android.content.Context
import app.yima.inputmethod.core.Engine
import app.yima.inputmethod.core.Native
import java.io.File
import java.io.InputStream
import java.util.zip.ZipInputStream
import org.json.JSONArray
import org.json.JSONObject

/**
 * 外部 `theme.json` / `.zip` 主题包安全导入与 `ThemeColorOverrides` 持久化（`WBO.7`）。
 * 解压 `.zip` 前经 Rust 侧条目与体积校验，并在 Kotlin 侧二次检查 canonicalPath 防止路径穿越。
 */
object ThemePackages {
    private const val MAX_ZIP_BYTES = 16L * 1024L * 1024L

    data class Result(val ok: Boolean, val id: String = "", val message: String = "")

    fun listWithUser(context: Context): List<ThemeChoice> {
        val json = runCatching { Native.themesWithUser(Engine.userDir(context).path) }.getOrNull()
            ?: return Themes.choices
        val array = JSONArray(json)
        return List(array.length()) { i ->
            val obj = array.getJSONObject(i)
            ThemeChoice(obj.getString("id"), obj.getString("name"))
        }
    }

    fun importJson(context: Context, id: String, jsonText: String): Result {
        val raw = runCatching {
            Native.importThemeJson(Engine.userDir(context).path, id, jsonText)
        }.getOrNull() ?: return Result(false, message = "导入主题失败")
        val obj = JSONObject(raw)
        return Result(
            ok = obj.optBoolean("ok", false),
            id = obj.optString("id", id),
            message = obj.optString("message", if (obj.optBoolean("ok")) "已导入主题" else "导入失败"),
        )
    }

    /** 安全解包外部 `.zip` 主题包：双重校验路径穿越与总解压体积上限。 */
    fun importZip(context: Context, input: InputStream, fallbackId: String): Result {
        val tempZip = File.createTempFile("yima-theme-", ".zip", context.cacheDir)
        val extractDir = File(context.cacheDir, "yima-theme-extract-${System.nanoTime()}").apply { mkdirs() }
        return try {
            tempZip.outputStream().use { input.copyTo(it) }
            val entriesMeta = JSONArray()
            val extractedSizes = mutableListOf<Pair<String, Long>>()
            ZipInputStream(tempZip.inputStream().buffered()).use { zis ->
                var totalBytes = 0L
                val rootCanonical = extractDir.canonicalPath + File.separator
                while (true) {
                    val entry = zis.nextEntry ?: break
                    val name = entry.name
                    if (name.contains('\u0000') || name.contains('\\') || name.startsWith("/")) {
                        return Result(false, message = "拒绝非法主题包路径：$name")
                    }
                    val target = File(extractDir, name)
                    if (!target.canonicalPath.startsWith(rootCanonical)) {
                        return Result(false, message = "拒绝路径穿越条目：$name")
                    }
                    if (!entry.isDirectory) {
                        target.parentFile?.mkdirs()
                        var entryBytes = 0L
                        target.outputStream().use { out ->
                            val buf = ByteArray(8192)
                            while (true) {
                                val read = zis.read(buf)
                                if (read <= 0) break
                                totalBytes += read
                                entryBytes += read
                                if (totalBytes > MAX_ZIP_BYTES) {
                                    return Result(false, message = "主题包解压超过 16 MiB 上限")
                                }
                                out.write(buf, 0, read)
                            }
                        }
                        extractedSizes += name to entryBytes
                    }
                    zis.closeEntry()
                }
            }
            extractedSizes.forEach { (name, size) ->
                entriesMeta.put(JSONObject().put("name", name).put("size", size))
            }
            val checkRaw = runCatching { Native.validateThemeArchive(entriesMeta.toString()) }.getOrNull()
                ?: return Result(false, message = "主题包校验失败")
            val check = JSONObject(checkRaw)
            if (!check.optBoolean("ok", false)) {
                return Result(false, message = check.optString("message", "主题包校验失败"))
            }
            val themeEntry = check.getString("entry")
            val themeFile = File(extractDir, themeEntry)
            val jsonText = themeFile.readText(Charsets.UTF_8)
            val imported = importJson(context, fallbackId, jsonText)
            if (imported.ok) {
                val destDir = File(Engine.userDir(context), "themes/${imported.id}").apply { mkdirs() }
                themeFile.parentFile?.walkTopDown()?.forEach { src ->
                    if (src.isFile && src != themeFile) {
                        val rel = src.relativeTo(themeFile.parentFile!!).path
                        val dst = File(destDir, rel)
                        if (dst.canonicalPath.startsWith(destDir.canonicalPath + File.separator)) {
                            dst.parentFile?.mkdirs()
                            src.copyTo(dst, overwrite = true)
                        }
                    }
                }
            }
            imported
        } catch (e: Exception) {
            Result(false, message = "解包主题失败：${e.message ?: "未知错误"}")
        } finally {
            tempZip.delete()
            extractDir.deleteRecursively()
        }
    }

    fun saveOverrides(context: Context, themeId: String, colors: Map<String, String>): Result {
        val json = JSONObject().put("colors", JSONObject(colors)).toString()
        val raw = runCatching {
            Native.saveThemeOverrides(Engine.userDir(context).path, themeId, json)
        }.getOrNull() ?: return Result(false, themeId, "保存配色微调失败")
        val obj = JSONObject(raw)
        return Result(obj.optBoolean("ok", false), themeId, obj.optString("message", ""))
    }

    fun loadOverrides(context: Context, themeId: String): Map<String, String> {
        val raw = runCatching {
            Native.loadThemeOverrides(Engine.userDir(context).path, themeId)
        }.getOrNull() ?: return emptyMap()
        val colors = JSONObject(raw).optJSONObject("colors") ?: return emptyMap()
        val out = linkedMapOf<String, String>()
        colors.keys().forEach { k -> out[k] = colors.optString(k, "") }
        return out
    }

    fun clearOverrides(context: Context, themeId: String): Boolean =
        runCatching { Native.clearThemeOverrides(Engine.userDir(context).path, themeId) }.getOrDefault(false)
}
