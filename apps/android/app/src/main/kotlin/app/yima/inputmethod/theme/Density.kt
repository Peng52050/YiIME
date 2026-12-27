package app.yima.inputmethod.theme

import app.yima.inputmethod.R

/**
 * 候选条渲染密度预设，与 `yiime_render::DensityPreset` 对齐（`WBM.4` / `WBO.7`）。
 */
enum class Density(val key: String, val label: Int) {
    COMFORTABLE("comfortable", R.string.density_comfortable),
    COMPACT("compact", R.string.density_compact),
    ULTRA_COMPACT("ultra_compact", R.string.density_ultra_compact);

    companion object {
        fun of(key: String?): Density = entries.firstOrNull { it.key == key } ?: COMFORTABLE
    }
}
