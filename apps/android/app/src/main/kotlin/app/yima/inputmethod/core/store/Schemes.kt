package app.yima.inputmethod.core.store

import android.content.Context
import app.yima.inputmethod.core.BundledData
import app.yima.inputmethod.core.Engine
import app.yima.inputmethod.core.Native
import java.io.File
import org.json.JSONArray
import org.json.JSONObject

/** 输入方案列表与导入/删除/局域网导入包装（`WBO.6` / `WBO.7`）。 */
object Schemes {
    data class Entry(
        val id: String,
        val name: String,
        val kind: String,
        val dingMode: String,
        val hasTable: Boolean,
        val isCustom: Boolean,
        val shortcodesCount: Int,
        val auxCodeEnabled: Boolean,
        val reversePrefix: String,
    )

    data class OpResult(
        val ok: Boolean,
        val id: String,
        val message: String,
    )

    fun list(context: Context): List<Entry> {
        val dataDir = BundledData.ensure(context).path
        val userDir = Engine.userDir(context).path
        val json = runCatching { Native.schemes(dataDir, userDir) }.getOrNull() ?: return emptyList()
        val array = JSONArray(json)
        return List(array.length()) { i ->
            val obj = array.getJSONObject(i)
            Entry(
                id = obj.getString("id"),
                name = obj.getString("name"),
                kind = obj.optString("kind", "custom"),
                dingMode = obj.optString("ding_mode", "auto"),
                hasTable = obj.optBoolean("has_table", false),
                isCustom = obj.optBoolean("is_custom", false),
                shortcodesCount = obj.optInt("shortcodes_count", 0),
                auxCodeEnabled = obj.optBoolean("aux_code_enabled", true),
                reversePrefix = obj.optString("reverse_prefix", "z"),
            )
        }
    }

    fun importFile(context: Context, file: File): OpResult {
        val json = runCatching { Native.importScheme(Engine.userDir(context).path, file.path) }.getOrNull()
            ?: return OpResult(false, "", "导入方案失败")
        return parseResult(json)
    }

    fun remove(context: Context, id: String): OpResult {
        val json = runCatching { Native.removeScheme(Engine.userDir(context).path, id) }.getOrNull()
            ?: return OpResult(false, id, "删除方案失败")
        return parseResult(json)
    }

    /** 局域网扫码/配对传入的方案包 JSON 载荷校验与落盘钩子（净室实现）。 */
    fun importLanPayload(context: Context, payloadJson: String): OpResult {
        val json = runCatching { Native.importLanScheme(Engine.userDir(context).path, payloadJson) }.getOrNull()
            ?: return OpResult(false, "", "局域网方案导入失败")
        return parseResult(json)
    }

    private fun parseResult(json: String): OpResult {
        val obj = JSONObject(json)
        return OpResult(
            ok = obj.optBoolean("ok", false),
            id = obj.optString("id", ""),
            message = obj.optString("message", ""),
        )
    }
}
