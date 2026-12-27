package app.yima.inputmethod.settings.page

import android.content.Intent
import android.graphics.drawable.GradientDrawable
import android.net.Uri
import android.provider.OpenableColumns
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.LinearLayout
import app.yima.inputmethod.R
import app.yima.inputmethod.core.store.ThemeChoice
import app.yima.inputmethod.core.store.ThemePackages
import app.yima.inputmethod.core.store.Themes
import app.yima.inputmethod.settings.Settings
import app.yima.inputmethod.settings.widget.Notice
import app.yima.inputmethod.settings.widget.SettingsWidgets
import app.yima.inputmethod.settings.widget.ThemePreview
import app.yima.inputmethod.theme.Appearance
import app.yima.inputmethod.theme.Density
import app.yima.inputmethod.theme.Palette
import app.yima.inputmethod.theme.TextSize

/**
 * 外观二级页（对应 PC 设置程序的「外观」页）：当前主题的预览、深浅色、主题卡片、候选字号。
 * 主题与键盘配色都来自 PC 的主题库，键盘、候选条、面板与浮动编辑条一起换。改了马上写设置，开着的键盘跟着重建。
 */
class AppearanceActivity : PageActivity() {
    override val title = R.string.page_appearance

    override fun content(): List<View> {
        val settings = Settings.load(this)
        val dark = settings.appearance.dark(this)
        return listOf(
            spaced(preview(settings, dark)),
            ui.group(
                null,
                ui.segmentedRow(R.string.section_appearance, Appearance.entries.map { getString(it.label) }, settings.appearance.ordinal) {
                    prefs.edit().putString(Settings.KEY_APPEARANCE, Appearance.entries[it].key).apply()
                    Appearance.entries[it].applyToApp(this)
                    rebuild()
                },
                footer = R.string.appearance_note,
            ),
            ui.sectionTitle(R.string.section_theme),
            spaced(themeGrid(settings, dark)),
            ui.group(
                null,
                ui.segmentedRow(R.string.section_text_size, TextSize.entries.map { getString(it.label) }, settings.textSize.ordinal) {
                    prefs.edit().putString(Settings.KEY_TEXT_SIZE, TextSize.entries[it].key).apply()
                    rebuild()
                },
                footer = R.string.text_size_note,
            ),
            ui.group(
                null,
                ui.segmentedRow(R.string.section_density, Density.entries.map { getString(it.label) }, settings.density.ordinal) {
                    prefs.edit().putString(Settings.KEY_DENSITY, Density.entries[it].key).apply()
                    rebuild()
                },
                footer = R.string.density_note,
            ),
            ui.group(
                null,
                listOf(
                    ui.action(R.string.theme_import_title, getString(R.string.theme_import_note)) {
                        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
                            addCategory(Intent.CATEGORY_OPENABLE)
                            type = "*/*"
                        }
                        startActivityForResult(intent, REQUEST_IMPORT_THEME)
                    },
                    ui.action(R.string.theme_overrides_reset_title, getString(R.string.theme_overrides_reset_note)) {
                        ThemePackages.clearOverrides(this, settings.theme)
                        Notice.show(this, ui, getString(R.string.theme_overrides_reset_done), Notice.Kind.OK)
                        rebuild()
                    },
                ),
            ),
        )
    }

    @Deprecated("Deprecated in Java")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode != REQUEST_IMPORT_THEME || resultCode != RESULT_OK) return
        val uri = data?.data ?: return
        val name = queryName(uri)
        val fallbackId = name.substringBeforeLast('.').ifBlank { "custom_theme" }
        val result = contentResolver.openInputStream(uri)?.use { stream ->
            if (name.endsWith(".zip", ignoreCase = true)) {
                ThemePackages.importZip(this, stream, fallbackId)
            } else {
                ThemePackages.importJson(this, fallbackId, stream.bufferedReader(Charsets.UTF_8).readText())
            }
        } ?: ThemePackages.Result(false, message = "无法读取主题文件")
        if (result.ok && result.id.isNotEmpty()) {
            prefs.edit().putString(Settings.KEY_THEME, result.id).apply()
            Notice.show(this, ui, result.message, Notice.Kind.OK)
        } else {
            Notice.show(this, ui, result.message, Notice.Kind.FAIL)
        }
        rebuild()
    }

    private fun queryName(uri: Uri): String =
        contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
            if (c.moveToFirst()) c.getString(0) else null
        }.orEmpty()

    companion object {
        private const val REQUEST_IMPORT_THEME = 6201
    }

    /** 当前主题、外观与字号下的候选条和键盘，候选条按实际大小画。 */
    private fun preview(settings: Settings, dark: Boolean): View {
        val density = resources.displayMetrics.density
        val strip = Themes.preview(settings.theme, dark, density, settings.textSize.scale)
        return framed(ThemePreview(this, strip, Palette.of(settings.theme, dark), aspect = 0.42f, keyRadiusDp = 6f), selected = false, radiusDp = SettingsWidgets.CARD_RADIUS)
    }

    /** 主题卡片两列排：缩小的预览加名字，选中的描品牌色边。 */
    private fun themeGrid(settings: Settings, dark: Boolean): View {
        val column = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(ui.dp(14), ui.dp(14), ui.dp(14), ui.dp(4))
        }
        Themes.choices.chunked(2).forEach { pair ->
            val row = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
            pair.forEachIndexed { i, theme ->
                row.addView(themeCard(theme, theme.id == settings.theme, dark), LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply {
                    if (i == 1) marginStart = ui.dp(12)
                })
            }
            if (pair.size == 1) row.addView(View(this), LinearLayout.LayoutParams(0, 0, 1f).apply { marginStart = ui.dp(12) })
            column.addView(row)
        }
        return ui.card(column)
    }

    private fun themeCard(theme: ThemeChoice, selected: Boolean, dark: Boolean): View {
        val strip = Themes.preview(theme.id, dark, resources.displayMetrics.density * 0.62f, 1f)
        val preview = ThemePreview(this, strip, Palette.of(theme.id, dark), aspect = 0.4f, keyRadiusDp = 3f)
        return LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER_HORIZONTAL
            setPadding(0, 0, 0, ui.dp(14))
            setOnClickListener {
                prefs.edit().putString(Settings.KEY_THEME, theme.id).apply()
                rebuild()
            }
            addView(framed(preview, selected), LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            addView(ui.text(theme.name, 14f, if (selected) ui.colors.brand else ui.colors.text, bold = selected).apply {
                setPadding(0, ui.dp(8), 0, 0)
            })
        }
    }

    /** 圆角裁好的预览；选中时外面一圈品牌色。 */
    private fun framed(preview: View, selected: Boolean, radiusDp: Float = 14f): View {
        val radius = radiusDp * resources.displayMetrics.density
        val border = if (selected) ui.dp(2) else maxOf(1, ui.dp(1) / 2)
        return FrameLayout(this).apply {
            background = GradientDrawable().apply {
                cornerRadius = radius
                setColor(ui.colors.surface)
                setStroke(border, if (selected) ui.colors.brand else ui.colors.divider)
            }
            setPadding(border, border, border, border)
            clipToOutline = true
            addView(preview, FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        }
    }
}
