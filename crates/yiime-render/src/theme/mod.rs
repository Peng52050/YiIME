//! 主题：`theme.json`（含 JSONC 注释/尾逗号）+ 浅/深外观，支持 `"extends"` 与用户覆写（`overrides.rs`）。

mod assets;
mod density;
mod error;
mod extends;
pub(crate) mod file;
mod font;
mod jsonc;
mod keyboard;
mod library;
mod menu;
mod overrides;
mod skin_toml;
pub mod skin_zhiyi;
pub mod studio;
mod surface_files;
mod text_sizes;
mod validate;
mod version_guard;
pub use version_guard::check_theme_min_version;

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use bamboo_slip::tiny_skia::Pixmap;
use bamboo_slip::{Color, FamilyTable, FontSpec, FontWeight, SvgImage};

/// 面板的圆角（点）。给壳与用例读，主题没写时是 `PanelSpec` 的缺省。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanelCorners {
    pub radius: f32,
    pub cell_radius: f32,
}

pub use density::DensityPreset;
pub use error::ThemeError;
use font::FontFamilies;
pub use keyboard::KeyboardColors;
pub use library::{ThemeIndex, ThemeLibrary, ThemeMeta};
pub use overrides::{
    GLASS_ALPHA_MAX, ThemeColorOverrides, WCAG_AA_CONTRAST, format_hex_color, glass_alpha_ok,
    parse_hex_color, patch_theme_jsonc_variables, worst_case_contrast,
};
pub use skin_zhiyi::{
    CaretOverlapMode, ZhiyiExpandedSpec, ZhiyiSkinManifest, is_safe_skin_rel_path,
    jpeg_exif_orientation, resolve_follow_system_skin, validate_skin_image_bytes,
};
pub use studio::*;
pub use text_sizes::TextSizes;

use assets::Assets;
use file::{ColorRef, FontRef, LockedAppearance, SCHEMA, ThemeFile};
/// 内置主题编进程序的图片：主题里写的路径与文件内容。
type EmbeddedFiles = &'static [(&'static str, &'static [u8])];
/// 内置主题：id、源文件与图片，按设置界面列出的顺序；第一个是缺省主题。
const BUILTINS: [(&str, &str, EmbeddedFiles); 16] = [
    (
        "zhiyi",
        include_str!("../../themes/zhiyi/theme.json"),
        &[
            (
                "images/highlight.svg",
                include_bytes!("../../themes/zhiyi/images/highlight.svg"),
            ),
            (
                "images/sparkle.svg",
                include_bytes!("../../themes/zhiyi/images/sparkle.svg"),
            ),
        ],
    ),
    ("yima", include_str!("../../themes/yima/theme.json"), &[]),
    (
        "yiime-jade",
        include_str!("../../themes/yiime-jade/theme.json"),
        &[],
    ),
    (
        "system-blue",
        include_str!("../../themes/system-blue/theme.json"),
        &[],
    ),
    (
        "wechat",
        include_str!("../../themes/wechat/theme.json"),
        &[],
    ),
    (
        "sujian",
        include_str!("../../themes/sujian/theme.json"),
        &[],
    ),
    (
        "high-contrast-light",
        include_str!("../../themes/high-contrast-light/theme.json"),
        &[],
    ),
    (
        "high-contrast-dark",
        include_str!("../../themes/high-contrast-dark/theme.json"),
        &[],
    ),
    ("glass", include_str!("../../themes/glass/theme.json"), &[]),
    (
        "shuishan-glass",
        include_str!("../../themes/shuishan-glass/theme.json"),
        &[],
    ),
    (
        "liquid-highlight",
        include_str!("../../themes/liquid-highlight/theme.json"),
        &[],
    ),
    ("slate", include_str!("../../themes/slate/theme.json"), &[]),
    (
        "sakura",
        include_str!("../../themes/sakura/theme.json"),
        &[
            (
                "images/character.png",
                include_bytes!("../../themes/sakura/images/character.png"),
            ),
            (
                "images/charm.png",
                include_bytes!("../../themes/sakura/images/charm.png"),
            ),
            (
                "images/cat.png",
                include_bytes!("../../themes/sakura/images/cat.png"),
            ),
            (
                "images/blossom.png",
                include_bytes!("../../themes/sakura/images/blossom.png"),
            ),
            (
                "images/bow.svg",
                include_bytes!("../../themes/sakura/images/bow.svg"),
            ),
            (
                "images/crown.svg",
                include_bytes!("../../themes/sakura/images/crown.svg"),
            ),
            (
                "images/heart.svg",
                include_bytes!("../../themes/sakura/images/heart.svg"),
            ),
            (
                "images/sparkle.svg",
                include_bytes!("../../themes/sakura/images/sparkle.svg"),
            ),
            (
                "images/petal.svg",
                include_bytes!("../../themes/sakura/images/petal.svg"),
            ),
            (
                "images/settings.svg",
                include_bytes!("../../themes/sakura/images/settings.svg"),
            ),
            (
                "images/chevron-left.svg",
                include_bytes!("../../themes/sakura/images/chevron-left.svg"),
            ),
            (
                "images/chevron-right.svg",
                include_bytes!("../../themes/sakura/images/chevron-right.svg"),
            ),
        ],
    ),
    (
        "dafeiyu",
        include_str!("../../themes/dafeiyu/theme.json"),
        &[
            (
                "images/girl-side.png",
                include_bytes!("../../themes/dafeiyu/images/girl-side.png"),
            ),
            (
                "images/girl-sleep.png",
                include_bytes!("../../themes/dafeiyu/images/girl-sleep.png"),
            ),
            (
                "images/girl-top.png",
                include_bytes!("../../themes/dafeiyu/images/girl-top.png"),
            ),
            (
                "images/bubble.svg",
                include_bytes!("../../themes/dafeiyu/images/bubble.svg"),
            ),
            (
                "images/chevron-left.svg",
                include_bytes!("../../themes/dafeiyu/images/chevron-left.svg"),
            ),
            (
                "images/chevron-right.svg",
                include_bytes!("../../themes/dafeiyu/images/chevron-right.svg"),
            ),
            (
                "images/settings.svg",
                include_bytes!("../../themes/dafeiyu/images/settings.svg"),
            ),
            (
                "images/speech-bubble.svg",
                include_bytes!("../../themes/dafeiyu/images/speech-bubble.svg"),
            ),
            (
                "images/waves.svg",
                include_bytes!("../../themes/dafeiyu/images/waves.svg"),
            ),
            (
                "images/whale.svg",
                include_bytes!("../../themes/dafeiyu/images/whale.svg"),
            ),
        ],
    ),
    (
        "miku",
        include_str!("../../themes/miku/theme.json"),
        &[
            (
                "images/miku-side.png",
                include_bytes!("../../themes/miku/images/miku-side.png"),
            ),
            (
                "images/miku-sleep.png",
                include_bytes!("../../themes/miku/images/miku-sleep.png"),
            ),
            (
                "images/miku-top.png",
                include_bytes!("../../themes/miku/images/miku-top.png"),
            ),
            (
                "images/chevron-left.svg",
                include_bytes!("../../themes/miku/images/chevron-left.svg"),
            ),
            (
                "images/chevron-right.svg",
                include_bytes!("../../themes/miku/images/chevron-right.svg"),
            ),
            (
                "images/corner-accent.svg",
                include_bytes!("../../themes/miku/images/corner-accent.svg"),
            ),
            (
                "images/equalizer.svg",
                include_bytes!("../../themes/miku/images/equalizer.svg"),
            ),
            (
                "images/music-note.svg",
                include_bytes!("../../themes/miku/images/music-note.svg"),
            ),
            (
                "images/panel-horizontal.svg",
                include_bytes!("../../themes/miku/images/panel-horizontal.svg"),
            ),
            (
                "images/panel-status.svg",
                include_bytes!("../../themes/miku/images/panel-status.svg"),
            ),
            (
                "images/panel-vertical.svg",
                include_bytes!("../../themes/miku/images/panel-vertical.svg"),
            ),
            (
                "images/settings.svg",
                include_bytes!("../../themes/miku/images/settings.svg"),
            ),
        ],
    ),
    (
        "bocchi",
        include_str!("../../themes/bocchi/theme.json"),
        &[
            (
                "images/amp.png",
                include_bytes!("../../themes/bocchi/images/amp.png"),
            ),
            (
                "images/girl-box.png",
                include_bytes!("../../themes/bocchi/images/girl-box.png"),
            ),
            (
                "images/girl-side.png",
                include_bytes!("../../themes/bocchi/images/girl-side.png"),
            ),
            (
                "images/girl-top.png",
                include_bytes!("../../themes/bocchi/images/girl-top.png"),
            ),
            (
                "images/audio-cable.svg",
                include_bytes!("../../themes/bocchi/images/audio-cable.svg"),
            ),
            (
                "images/chevron-left.svg",
                include_bytes!("../../themes/bocchi/images/chevron-left.svg"),
            ),
            (
                "images/chevron-right.svg",
                include_bytes!("../../themes/bocchi/images/chevron-right.svg"),
            ),
            (
                "images/note-gold.svg",
                include_bytes!("../../themes/bocchi/images/note-gold.svg"),
            ),
            (
                "images/note.svg",
                include_bytes!("../../themes/bocchi/images/note.svg"),
            ),
            (
                "images/pick.svg",
                include_bytes!("../../themes/bocchi/images/pick.svg"),
            ),
            (
                "images/settings.svg",
                include_bytes!("../../themes/bocchi/images/settings.svg"),
            ),
            (
                "images/star-pink.svg",
                include_bytes!("../../themes/bocchi/images/star-pink.svg"),
            ),
            (
                "images/star.svg",
                include_bytes!("../../themes/bocchi/images/star.svg"),
            ),
        ],
    ),
];

/// 最底层的主题：没写 `extends` 的主题都以它为底，它自己不再往下找。
const ROOT_THEME: &str = "yima";

/// 引用不到的文字样式退回这个（点）。
const FALLBACK_FONT: FontSpec = FontSpec::new(16.0, 19.0);

#[derive(Debug, Clone)]
pub struct Theme {
    /// 解析后的主题文件，同一主题的浅色 / 深色共用。
    file: Arc<ThemeFile>,

    /// 用深色那一套值。
    dark: bool,

    /// 图片与字体素材，同一主题的浅色 / 深色共用。无论内置或用户主题均按需通过 `OnceLock` 延迟解码。
    assets: Arc<OnceLock<Assets>>,

    /// 用户主题目录；内置或纯 JSON 主题为 `None`。
    assets_dir: Option<PathBuf>,

    /// 内置主题（或其继承主题）编进程序的图片；别的主题为空。
    embedded: EmbeddedFiles,

    /// 字族表与命名样式，同一主题的浅色 / 深色共用。
    families: Arc<FontFamilies>,

    /// 设置里的字号，盖过主题的。
    sizes: TextSizes,

    /// 设置里的候选字字重，盖过主题 `candidate` 样式的；节点上自己写了字重的（键位提示的键帽字）不动。
    candidate_weight: Option<FontWeight>,
    annotation_weight: Option<FontWeight>,

    /// 设置里选了字体：主题写死的正文字族让给它（见 [`Theme::with_user_font`]）。
    user_font: bool,

    /// 设置里关了过渡动画时为 `false`：过渡直接跳到终点，循环动画停在第一帧。
    animations: bool,

    /// 渲染密度预设：舒适 / 紧凑 / 极紧凑。
    density: DensityPreset,

    /// 水杉风格自定义候选窗圆角（点，0–32）；`None` 表示跟随皮肤/系统默认。
    corner_radius: Option<f32>,

    /// 无系统材质时的面板纯 Alpha 底色不透明度覆盖（40–100；`None` 跟随皮肤 `@surface` 默认）。
    panel_opacity: Option<u8>,
}

impl Theme {
    /// 缺省内置主题，浅色。
    pub fn light() -> Self {
        Self::default_builtin().clone()
    }

    /// 缺省内置主题，深色。
    pub fn dark() -> Self {
        Self::default_builtin().with_dark(true)
    }

    /// 按 id 找内置主题；没有这个 id 时为 `None`。
    pub fn builtin(id: &str, dark: bool) -> Option<Self> {
        builtins()
            .iter()
            .find(|theme| theme.id() == id)
            .map(|theme| theme.with_dark(dark))
    }

    /// 全部内置主题（浅色），按设置界面列出的顺序。
    pub fn builtins() -> &'static [Theme] {
        builtins()
    }

    /// 从 `theme.json` 的内容读主题。可以 `extends` 内置主题；引用不到的名字只记警告。
    /// 没写 `extends` 时以逸码青为底（逸码青自己除外）。
    pub fn from_json(json: &str, dark: bool) -> Result<Self, ThemeError> {
        let value = jsonc::parse(json).map_err(|source| ThemeError::Syntax {
            file: surface_files::THEME_FILE.to_owned(),
            source,
        })?;
        Self::from_value(value, &[], dark)
    }

    /// 读主题目录：`dir/theme.json`、同目录的显示面文件（见 `surface_files.rs`），图片与字体按需延迟解码。
    pub fn from_dir(dir: &Path, dark: bool) -> Result<Self, ThemeError> {
        let source = surface_files::read_dir(dir)?;
        let inherited = extends::base_id(&source.value).map_or(&[][..], |id| builtin_files(&id));
        let mut theme = Self::from_value(source.value, &source.surfaces, dark)?;
        theme.assets_dir = Some(dir.to_path_buf());
        theme.embedded = inherited;
        Ok(theme)
    }

    /// 读水杉外部皮肤目录（`dir/skin.toml`）。
    pub fn from_skin_toml_dir(dir: &Path, id: &str, dark: bool) -> Result<Self, ThemeError> {
        let value = skin_toml::read_dir(dir, id)?;
        let inherited = extends::base_id(&value).map_or(&[][..], |base| builtin_files(&base));
        let mut theme = Self::from_value(value, &[skin_toml::SKIN_FILE], dark)?;
        theme.assets_dir = Some(dir.to_path_buf());
        theme.embedded = inherited;
        Ok(theme)
    }

    /// 读知意外部皮肤目录（`dir/skin.json`）。
    pub fn from_skin_zhiyi_dir(dir: &Path, id: &str, dark: bool) -> Result<Self, ThemeError> {
        let value = skin_zhiyi::read_dir(dir, id)?;
        let inherited = extends::base_id(&value).map_or(&[][..], |base| builtin_files(&base));
        let mut theme = Self::from_value(value, &[skin_zhiyi::SKIN_JSON_FILE], dark)?;
        theme.assets_dir = Some(dir.to_path_buf());
        theme.embedded = inherited;
        Ok(theme)
    }

    /// `surfaces` 是写了内容的显示面文件，结构报错时用来指出文件。
    pub(crate) fn from_value(
        value: serde_json::Value,
        surfaces: &[&str],
        dark: bool,
    ) -> Result<Self, ThemeError> {
        let value = extends::resolve(value, &builtin_source, ROOT_THEME)?;
        let file: ThemeFile = surface_files::deserialize(value, surfaces)?;
        if file.schema > SCHEMA {
            tracing::warn!(
                id = file.meta.id,
                schema = file.schema,
                supported = SCHEMA,
                "theme schema is newer than supported; drawing only the parts it knows"
            );
        }
        check_theme_min_version(file.meta.min_version.as_deref(), env!("CARGO_PKG_VERSION"))?;
        for problem in validate::problems(&file) {
            tracing::warn!(id = file.meta.id, "theme reference problem: {problem}");
        }
        let theme = Self {
            families: Arc::new(FontFamilies::new(&file.text, false)),
            sizes: TextSizes::default(),
            candidate_weight: None,
            annotation_weight: None,
            user_font: false,
            animations: true,
            density: DensityPreset::Comfortable,
            corner_radius: None,
            panel_opacity: None,
            file: Arc::new(file),
            dark,
            assets: Arc::default(),
            assets_dir: None,
            embedded: &[],
        };
        Ok(theme.with_dark(dark))
    }

    /// 现在用的是不是深色外观（锁定外观时是锁定的那种）。
    pub(crate) fn is_dark(&self) -> bool {
        self.dark
    }

    /// 同一主题换外观；主题锁定了外观（`meta.appearance`）时不换。
    pub fn with_dark(&self, dark: bool) -> Self {
        Self {
            file: Arc::clone(&self.file),
            dark: self.locked_dark().unwrap_or(dark),
            assets: Arc::clone(&self.assets),
            assets_dir: self.assets_dir.clone(),
            embedded: self.embedded,
            families: Arc::clone(&self.families),
            sizes: self.sizes,
            candidate_weight: self.candidate_weight,
            annotation_weight: self.annotation_weight,
            user_font: self.user_font,
            animations: self.animations,
            density: self.density,
            corner_radius: self.corner_radius,
            panel_opacity: self.panel_opacity,
        }
    }

    /// 同一主题换上设置里的字号。
    pub fn with_text_sizes(&self, sizes: TextSizes) -> Self {
        Self {
            sizes,
            ..self.clone()
        }
    }

    /// 同一主题换上设置里的候选字字重（100–900）；`None` 用主题的。
    pub fn with_candidate_weight(&self, weight: Option<u16>) -> Self {
        Self {
            candidate_weight: weight.map(FontWeight),
            ..self.clone()
        }
    }
    pub fn with_annotation_weight(&self, weight: Option<u16>) -> Self {
        Self {
            annotation_weight: weight.map(FontWeight),
            ..self.clone()
        }
    }
    pub fn with_latin_fonts(&self, candidate_latin: &str, annotation_latin: &str) -> Self {
        if candidate_latin.trim().is_empty() && annotation_latin.trim().is_empty() {
            return self.clone();
        }
        Self {
            families: Arc::new(
                self.families
                    .with_latin_overrides(candidate_latin, annotation_latin),
            ),
            ..self.clone()
        }
    }

    /// 设置里选了字体时传 `true`（壳已把那个字体登记成 `system`）：主题的缺省字族与候选、注释、序号、拼音的字族都换成它，
    /// 否则写死了字族的主题（樱花的宋体、大肥鱼的苹方 / 微软雅黑）里选字体没有效果（#957）。
    pub fn with_user_font(&self, user_font: bool) -> Self {
        if user_font == self.user_font {
            return self.clone();
        }
        Self {
            families: Arc::new(FontFamilies::new(&self.file.text, user_font)),
            user_font,
            ..self.clone()
        }
    }

    /// 主题自己写的字重（不算设置里的）：设置界面拿它当字重框的初始值。
    pub fn theme_weight(&self, name: &str) -> Option<u16> {
        self.families.style(name).map(|spec| spec.weight.0)
    }

    /// 同一主题换上设置里的动画开关。
    pub fn with_animations(&self, animations: bool) -> Self {
        Self {
            animations,
            ..self.clone()
        }
    }

    pub(crate) fn animations(&self) -> bool {
        self.animations
    }

    /// 同一主题开启 / 关闭高占比紧凑面板模式。
    pub fn with_compact(&self, compact: bool) -> Self {
        self.with_density(if compact {
            DensityPreset::Compact
        } else {
            DensityPreset::Comfortable
        })
    }

    pub fn is_compact(&self) -> bool {
        self.density.is_compact()
    }

    /// 覆盖候选窗/状态条/面板圆角半径（水杉风格，0–32 pt；`None` 跟随皮肤默认）。
    pub fn with_corner_radius(&self, radius: Option<f32>) -> Self {
        Self {
            corner_radius: radius.map(|r| r.clamp(0.0, 32.0)),
            ..self.clone()
        }
    }

    pub fn corner_radius(&self) -> Option<f32> {
        self.corner_radius
    }

    /// 覆盖无系统材质时的面板纯 Alpha 底色不透明度百分比（40–100；`None` 跟随皮肤 `@surface` 默认）。
    pub fn with_panel_opacity(&self, opacity_pct: Option<u8>) -> Self {
        Self {
            panel_opacity: opacity_pct.map(|p| p.clamp(40, 100)),
            ..self.clone()
        }
    }

    pub fn panel_opacity(&self) -> Option<u8> {
        self.panel_opacity
    }

    /// 当前外观下皮肤原生 `@surface` 的不透明度整数百分比（0–100）。
    pub fn theme_surface_opacity_pct(&self) -> u8 {
        let a = u16::from(self.color(&ColorRef::Variable("surface".into())).a);
        ((a * 100 + 127) / 255) as u8
    }

    /// 主题是否开启可选 `1.5pt` 挤压高亮呼吸感预设（`WAN.4`）；关闭动效时联动禁用。
    pub fn squeeze_highlight(&self) -> bool {
        self.animations && self.file.squeeze_highlight
    }

    /// 主题是否开启可选竹简竖列布局预设（`WAN.4`）。
    pub fn cells_vertical(&self) -> bool {
        self.file.cells_vertical
    }

    /// 主题是否声明了系统材质（玻璃 / 毛玻璃）。
    /// 智能材质门禁：`surface` 不透明度 >= 93%（`alpha >= 237`）时免触发系统 DWM 模糊，
    /// 避免几乎不透明的主题白交 GPU/DWM 合成开销。
    pub fn has_material(&self) -> bool {
        if self.file.material.is_none() {
            return false;
        }
        self.color(&ColorRef::Variable("surface".into())).a <= 236
    }

    /// 设置里的候选字号相对主题的比例：表格行高与键位提示键盘跟着它缩放。
    pub(crate) fn candidate_scale(&self) -> f32 {
        self.sizes.ratio("candidate", |name| self.theme_size(name))
    }

    /// 主题自己写的字号（不算设置里的）：设置界面拿它当字号框的初始值。
    pub fn theme_size(&self, name: &str) -> Option<f32> {
        self.families.style(name).map(|spec| spec.size)
    }

    /// 手机键盘每个键的圆角（主题 `keyboard.touch_key_radius`，点）；主题没写是 `None`，手机壳用自己的缺省。
    pub fn touch_key_radius(&self) -> Option<f32> {
        self.file.keyboard.touch_key_radius
    }

    /// 手机键盘整块的圆角（主题 `keyboard.touch_radius`，点）；主题没写是 `None`。
    pub fn touch_radius(&self) -> Option<f32> {
        self.file.keyboard.touch_radius
    }

    /// 主题 id。
    pub fn id(&self) -> &str {
        &self.file.meta.id
    }

    /// 显示名。
    pub fn name(&self) -> &str {
        &self.file.meta.name
    }

    pub fn author(&self) -> &str {
        &self.file.meta.author
    }

    /// SPDX 许可证标识。
    pub fn license(&self) -> &str {
        &self.file.meta.license
    }

    /// 主题是否锁定为仅浅色 (`Some(false)`) / 仅深色 (`Some(true)`)；双模式跟随外观时返回 `None`。
    pub fn appearance_locked(&self) -> Option<bool> {
        self.file
            .meta
            .appearance
            .map(|appearance| matches!(appearance, LockedAppearance::Dark))
    }

    /// 样式里写到的系统字族名（不含 `system`）。壳按名字查出字体文件，交给 [`crate::Renderer::load_theme_fonts`]。
    /// 主题变量按当前外观取的颜色（`surface`、`accent`…）；没有这个变量时为 `None`。
    /// 渲染器之外还要配色的地方用（手机壳的候选条底色、键盘）。
    pub fn variable(&self, name: &str) -> Option<Color> {
        self.file
            .variables
            .get(name)
            .map(|value| value.get(self.dark).0)
    }

    pub fn font_families(&self) -> Vec<String> {
        self.families.table().names()
    }

    /// 随主题带的字体文件（已检查在主题目录里）。
    pub fn font_files(&self) -> &[PathBuf] {
        self.assets().fonts()
    }

    /// 主题归档导入时的严格校验；手动放入的主题仍可按原规则回退缺失资源。
    pub fn import_problems(&self) -> Vec<String> {
        let mut problems = validate::problems(&self.file);
        problems.extend_from_slice(self.assets().problems());
        for font in self.font_files() {
            if !bamboo_slip::FontLibrary::is_drawable_file(font) {
                let name = font.file_name().map_or_else(
                    || font.display().to_string(),
                    |name| name.to_string_lossy().into_owned(),
                );
                problems.push(format!("font {name}: invalid or unsupported font"));
            }
        }
        problems.sort_unstable();
        problems.dedup();
        problems
    }

    fn assets(&self) -> &Assets {
        self.assets.get_or_init(|| match &self.assets_dir {
            Some(dir) => Assets::load(&self.file, dir, self.embedded),
            None if self.embedded.is_empty() => Assets::default(),
            None => Assets::embedded(&self.file, self.embedded),
        })
    }

    fn default_builtin() -> &'static Theme {
        &builtins()[0]
    }

    /// 返回供外观页未光栅化主题卡瞬时先绘的 4 色几何色板：`[surface, highlight, accent, text]`。
    pub fn swatch_colors(&self, dark: bool) -> [Color; 4] {
        let themed = self.with_dark(dark);
        let fallback_surface = if dark {
            Color::rgb(34, 37, 44)
        } else {
            Color::rgb(245, 247, 250)
        };
        let fallback_highlight = if dark {
            Color::rgba(74, 132, 224, 90)
        } else {
            Color::rgba(37, 99, 235, 42)
        };
        let fallback_accent = if dark {
            Color::rgb(110, 193, 255)
        } else {
            Color::rgb(37, 99, 235)
        };
        let fallback_text = if dark {
            Color::rgb(232, 236, 244)
        } else {
            Color::rgb(28, 32, 40)
        };
        let pick = |names: &[&str], fallback: Color| -> Color {
            for &name in names {
                let c = themed.color(&ColorRef::Variable(name.to_owned()));
                if c.a > 0 {
                    return c;
                }
            }
            fallback
        };
        [
            pick(&["surface", "background", "bg", "window"], fallback_surface),
            pick(&["highlight", "selected", "pill"], fallback_highlight),
            pick(&["accent", "primary", "brand"], fallback_accent),
            pick(&["text", "candidate", "fg"], fallback_text),
        ]
    }

    /// 锁定的外观：`Some(true)` 只有深色，`Some(false)` 只有浅色。
    pub fn locked_dark(&self) -> Option<bool> {
        self.file
            .meta
            .appearance
            .map(|appearance| appearance == LockedAppearance::Dark)
    }

    /// 候选窗口根的圆角（点）。主题把窗口半径写成 0 就是方角主题（墨岩那种）：
    /// 壳据此决定要不要垫系统材质——Windows 11 的亚克力由 DWM 自己按圆角裁，
    /// 方角主题垫上去反而会被裁回圆角。
    pub fn window_radius(&self) -> f32 {
        crate::theme::file::node::NodeKind::radius_of(&self.file().windows.vertical.kind)
    }

    /// 符号 / 翻译 / 搜索 / 表情面板的圆角。方角主题（墨岩）这里是 0。
    pub fn panel_corners(&self) -> PanelCorners {
        PanelCorners {
            radius: self.file().panel.radius,
            cell_radius: self.file().panel.cell_radius,
        }
    }

    pub(crate) fn file(&self) -> &ThemeFile {
        &self.file
    }

    /// 颜色引用按当前外观取值；变量不存在时透明。
    pub(crate) fn color(&self, color: &ColorRef) -> Color {
        match color {
            ColorRef::Literal(color) => *color,
            ColorRef::Variable(name) => self
                .file
                .variables
                .get(name)
                .map_or(Color::rgba(0, 0, 0, 0), |value| value.get(self.dark).0),
        }
    }

    /// 主题里写的图片路径对应的位图；没有、没读进来或是 SVG 时为 `None`。
    pub(crate) fn image(&self, path: &str) -> Option<Arc<Pixmap>> {
        self.assets().image(path)
    }

    /// 主题里写的 SVG 图片；没有、没读进来或不是 SVG 时为 `None`。
    pub(crate) fn svg(&self, path: &str) -> Option<Arc<SvgImage>> {
        self.assets().svg(path)
    }

    /// 命名文字样式（点）。
    pub(crate) fn font(&self, name: &str) -> FontSpec {
        let spec = self.style(name).unwrap_or(FALLBACK_FONT);
        let scaled = text_sizes::scaled(spec, self.sizes.ratio(name, |base| self.theme_size(base)));
        density::scale_font_for_density(scaled, self.density)
    }

    /// 主题里的命名样式，候选字换上设置里的字重。
    fn style(&self, name: &str) -> Option<FontSpec> {
        let spec = self.families.style(name)?;
        Some(match name {
            "candidate" => self
                .candidate_weight
                .map_or(spec, |weight| FontSpec { weight, ..spec }),
            "annotation" => self
                .annotation_weight
                .map_or(spec, |weight| FontSpec { weight, ..spec }),
            _ => spec,
        })
    }

    /// 字族表，画笔按 [`bamboo_slip::FamilyId`] 查回退链；两份 `Theme` 共用同一张表时指针相同。
    pub(crate) fn families(&self) -> &Arc<FamilyTable> {
        self.families.table()
    }

    /// 节点里的 `font`：样式名，或在样式上改字号 / 字重。
    /// 在样式上写死的字号也按设置里那个样式的比例缩放（手机候选条在 `candidate` 上写 19 点，用户调大候选字号时它跟着大）。
    pub(crate) fn font_ref(&self, font: &FontRef) -> FontSpec {
        let Some(name) = font.base() else {
            return font.apply(FALLBACK_FONT);
        };
        let ratio = self.sizes.ratio(name, |base| self.theme_size(base));
        let base = self.style(name).unwrap_or(FALLBACK_FONT);
        let scaled = text_sizes::scaled(font.apply(base), ratio);
        density::scale_font_for_density(scaled, self.density)
    }

    /// 当前外观下的文字覆盖率 gamma。
    pub(crate) fn text_gamma(&self) -> f32 {
        self.file.text.gamma.get(self.dark)
    }
}

/// 解析好的内置主题，第一次用到时解析。内置主题是随包的，解析失败是 bug。
fn builtins() -> &'static [Theme] {
    static THEMES: OnceLock<Vec<Theme>> = OnceLock::new();
    THEMES.get_or_init(|| {
        BUILTINS
            .iter()
            .map(|(id, source, files)| {
                let mut theme = Theme::from_json(source, false)
                    .unwrap_or_else(|error| panic!("内置主题 {id} 解析失败：{error}"));
                debug_assert_eq!(theme.id(), *id, "内置主题 id 与目录名不一致");
                theme.embedded = files;
                theme
            })
            .collect()
    })
}

/// 内置主题编进程序的图片；不是内置主题为空。
fn builtin_files(id: &str) -> EmbeddedFiles {
    BUILTINS
        .iter()
        .find(|(builtin, ..)| *builtin == id)
        .map_or(&[], |(.., files)| *files)
}

/// `extends` 按 id 找内置主题的源文件（兼容新 `"yiime"` 及旧 `"yima"`、`"qingjian"`）。
fn builtin_source(id: &str) -> Option<&'static str> {
    let canonical = if matches!(id, "yiime" | "qingjian") {
        "yima"
    } else {
        id
    };
    BUILTINS
        .iter()
        .find(|(builtin, ..)| *builtin == canonical)
        .map(|(_, source, _)| *source)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_themes_parse_without_problems() {
        for theme in Theme::builtins() {
            assert!(
                validate::problems(theme.file()).is_empty(),
                "{}: {:?}",
                theme.id(),
                validate::problems(theme.file())
            );
        }
        assert_eq!(Theme::builtins().len(), BUILTINS.len());
        let theme = Theme::light();
        assert_eq!(theme.id(), "zhiyi");
        assert!(Theme::builtin("wechat", true).is_some());
        assert!(Theme::builtin("nope", false).is_none());
        assert_eq!(
            theme.color(&ColorRef::Variable("accent".to_owned())),
            Color::rgb(0x2d, 0x52, 0xc9)
        );
        assert_eq!(
            Theme::dark().color(&ColorRef::Variable("accent".to_owned())),
            Color::rgb(0x41, 0x5f, 0xcd)
        );
    }

    #[test]
    fn wbd15_inline_bottom_pager_keeps_first_candidate_at_top() {
        use crate::frame::{Frame, Row};
        use crate::layout::Layout;
        use crate::renderer::HitTarget;

        let mut r = crate::Renderer::new(bamboo_slip::FontLibrary::system("zh-CN").unwrap());
        let single = Frame {
            rows: vec![Row::plain(1, "键入"), Row::plain(2, "渐入")],
            highlighted: Some(0),
            ..Frame::default()
        };
        let multi = Frame {
            footer: Some("1/3".into()),
            next_page: true,
            ..single.clone()
        };
        for id in [
            "zhiyi",
            "yima",
            "glass",
            "shuishan-glass",
            "system-blue",
            "wechat",
            "sujian",
            "slate",
            "high-contrast-light",
            "high-contrast-dark",
            "liquid-highlight",
        ] {
            for dark in [false, true] {
                let theme = Theme::builtin(id, dark).unwrap();
                for layout in [Layout::Vertical, Layout::Horizontal] {
                    for scale in [1.0_f32, 1.25, 1.5, 2.0] {
                        let s_ren = r.render(&single, layout, &theme, scale).unwrap();
                        let m_ren = r.render(&multi, layout, &theme, scale).unwrap();
                        let cand_y_single = s_ren
                            .hits
                            .iter()
                            .find(|h| h.target == HitTarget::Candidate(0))
                            .unwrap()
                            .y;
                        let cand_y_multi = m_ren
                            .hits
                            .iter()
                            .find(|h| h.target == HitTarget::Candidate(0))
                            .unwrap()
                            .y;
                        let next_page_y = m_ren
                            .hits
                            .iter()
                            .find(|h| h.target == HitTarget::Page(1))
                            .expect("multi-page inline frame must expose next_page hit target")
                            .y;
                        assert!(
                            (cand_y_single - cand_y_multi).abs() <= 1.0,
                            "{id} dark={dark} {layout:?} scale={scale}: cand Y shifted {cand_y_single} -> {cand_y_multi}"
                        );
                        assert!(
                            next_page_y > cand_y_multi,
                            "{id} dark={dark} {layout:?} scale={scale}: next_page Y {next_page_y} must be below candidate 0 Y {cand_y_multi}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn theme_file_accepts_comments_trailing_commas_and_schema_key() {
        let theme = Theme::from_json(
            r##"{
                "$schema": "https://github.com/Peng52050/YiIME/schema/theme-1.json",
                "extends": "yima", // 以逸码青为底
                "schema": 1,
                "meta": { "id": "jsonc", "name": "注释", },
                /* 只改高亮色 */
                "variables": { "accent": "#ffb7d5", },
            }"##,
            false,
        )
        .unwrap();
        assert_eq!(theme.id(), "jsonc");
        assert_eq!(
            theme.color(&ColorRef::Variable("accent".to_owned())),
            Color::rgb(0xff, 0xb7, 0xd5)
        );
    }

    #[test]
    fn builtin_images_are_all_embedded() {
        for theme in Theme::builtins() {
            for path in assets::image_paths(theme.file()) {
                assert!(
                    theme.image(&path).is_some() || theme.svg(&path).is_some(),
                    "内置主题 {} 用到的 {path} 没有编进程序",
                    theme.id()
                );
            }
        }
    }

    #[test]
    fn user_theme_inherits_builtin_images() {
        let dir = std::env::temp_dir().join("yima-theme-inherits-sakura");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("theme.json"),
            r##"{ "extends": "sakura", "schema": 1, "meta": { "id": "my-sakura", "name": "我的樱花" },
                 "variables": { "text": "#000000" } }"##,
        )
        .unwrap();
        let theme = Theme::from_dir(&dir, false).unwrap();
        assert!(theme.image("images/character.png").is_some());
        assert!(theme.svg("images/heart.svg").is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn user_theme_without_extends_builds_on_yima() {
        let theme = Theme::from_json(
            r##"{ "schema": 1, "meta": { "id": "red", "name": "红" }, "variables": { "accent": "#ff0000" } }"##,
            false,
        )
        .unwrap();
        assert_eq!(
            theme.color(&ColorRef::Variable("accent".to_owned())),
            Color::rgb(255, 0, 0)
        );
        assert_eq!(
            theme.font("candidate"),
            Theme::builtin("yima", false).unwrap().font("candidate")
        );
    }

    #[test]
    fn text_sizes_scale_styles_and_rows() {
        let theme = Theme::light();
        let (candidate, index, annotation) = (
            theme.font("candidate"),
            theme.font("index"),
            theme.font("annotation"),
        );
        let ratio = 26.0 / candidate.size;
        let sized = theme.with_text_sizes(TextSizes::new(26.0, 0.0));
        assert!((sized.font("candidate").size - 26.0).abs() < 1e-4);
        assert_eq!(
            sized.font("candidate").line_height,
            candidate.line_height * ratio
        );
        assert_eq!(sized.font("index").size, index.size * ratio);
        assert_eq!(sized.font("annotation"), annotation);
        assert_eq!(sized.candidate_scale(), ratio);
        // 换外观不丢设置里的字号
        assert!((sized.with_dark(true).font("candidate").size - 26.0).abs() < 1e-4);
        // 在样式上写死的字号（手机候选条）按同一比例缩放
        let inline: FontRef =
            serde_json::from_str(r#"{ "base": "candidate", "size": 19, "line_height": 23 }"#)
                .unwrap();
        assert_eq!(theme.font_ref(&inline).size, 19.0);
        assert_eq!(sized.font_ref(&inline).size, 19.0 * ratio);
        assert_eq!(sized.font_ref(&inline).line_height, 23.0 * ratio);
        // 不是正数当没填
        assert_eq!(TextSizes::new(-1.0, f32::NAN), TextSizes::default());
    }

    #[test]
    fn candidate_weight_overrides_the_candidate_style_only() {
        let theme = Theme::light();
        let bold = theme.with_candidate_weight(Some(700));
        assert_eq!(bold.font("candidate").weight, FontWeight(700));
        assert_eq!(bold.font("annotation"), theme.font("annotation"));
        assert_eq!(
            bold.with_dark(true).font("candidate").weight,
            FontWeight(700)
        );
        assert_eq!(
            bold.theme_weight("candidate"),
            theme.theme_weight("candidate")
        );
        // 节点上自己写了字重的不动，只写字号的跟着设置
        let semibold: FontRef =
            serde_json::from_str(r#"{ "base": "candidate", "weight": "semibold" }"#).unwrap();
        assert_eq!(bold.font_ref(&semibold).weight, FontWeight(600));
        let sized: FontRef =
            serde_json::from_str(r#"{ "base": "candidate", "size": 19 }"#).unwrap();
        assert_eq!(bold.font_ref(&sized).weight, FontWeight(700));
        assert_eq!(
            theme.with_candidate_weight(None).font("candidate"),
            theme.font("candidate")
        );
    }

    fn composite_over(fg: Color, bg: (f32, f32, f32)) -> (f32, f32, f32) {
        let a = f32::from(fg.a) / 255.0;
        (
            f32::from(fg.r) / 255.0 * a + bg.0 * (1.0 - a),
            f32::from(fg.g) / 255.0 * a + bg.1 * (1.0 - a),
            f32::from(fg.b) / 255.0 * a + bg.2 * (1.0 - a),
        )
    }

    fn rel_lum(c: (f32, f32, f32)) -> f32 {
        let lin = |v: f32| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(c.0) + 0.7152 * lin(c.1) + 0.0722 * lin(c.2)
    }

    fn contrast_ratio(a: (f32, f32, f32), b: (f32, f32, f32)) -> f32 {
        let (l1, l2) = (rel_lum(a), rel_lum(b));
        (l1.max(l2) + 0.05) / (l1.min(l2) + 0.05)
    }

    #[test]
    fn builtin_glass_and_contrast_themes_meet_wcag_aa() {
        let lib = ThemeLibrary::load(None);
        for (id, dark_modes) in [
            ("yima", &[false, true][..]),
            ("yiime-jade", &[false, true][..]),
            ("zhiyi", &[false, true][..]),
            ("wechat", &[false, true][..]),
            ("system-blue", &[false, true][..]),
            ("sujian", &[false, true][..]),
            ("slate", &[false, true][..]),
            ("glass", &[false, true][..]),
            ("shuishan-glass", &[false, true][..]),
            ("liquid-highlight", &[false, true][..]),
            ("high-contrast-light", &[false][..]),
            ("high-contrast-dark", &[true][..]),
        ] {
            for &dark in dark_modes {
                let theme = lib.resolve(id, dark);
                let backdrop = if dark {
                    (0.12, 0.13, 0.16)
                } else {
                    (0.95, 0.96, 0.98)
                };
                let surface =
                    composite_over(theme.color(&ColorRef::Variable("surface".into())), backdrop);
                for var in ["text", "gloss", "faint"] {
                    let fg = composite_over(theme.color(&ColorRef::Variable(var.into())), surface);
                    let ratio = contrast_ratio(fg, surface);
                    assert!(
                        ratio >= 4.5,
                        "theme {id} (dark={dark}) `{var}` contrast {ratio:.2} < 4.5"
                    );
                }
                let accent =
                    composite_over(theme.color(&ColorRef::Variable("accent".into())), surface);
                let hl_text =
                    composite_over(theme.color(&ColorRef::Variable("hl_text".into())), accent);
                let hl_ratio = contrast_ratio(hl_text, accent);
                assert!(
                    hl_ratio >= 4.5,
                    "theme {id} (dark={dark}) `hl_text` on `accent` contrast {hl_ratio:.2} < 4.5"
                );
                let mut hl_bgs: Vec<(&str, (f32, f32, f32))> = Vec::new();
                if id.starts_with("high-contrast") {
                    hl_bgs.push(("accent", accent));
                } else {
                    let top = composite_over(
                        theme.color(&ColorRef::Variable("hl_bg_top".into())),
                        surface,
                    );
                    let bottom = composite_over(
                        theme.color(&ColorRef::Variable("hl_bg_bottom".into())),
                        surface,
                    );
                    hl_bgs.push(("hl_bg_top", top));
                    hl_bgs.push(("hl_bg_bottom", bottom));
                }
                if id == "zhiyi" && !dark {
                    hl_bgs.push((
                        "svg:#1d5bd6",
                        (
                            0x1d as f32 / 255.0,
                            0x5b as f32 / 255.0,
                            0xd6 as f32 / 255.0,
                        ),
                    ));
                    hl_bgs.push((
                        "svg:#2d55d6",
                        (
                            0x2d as f32 / 255.0,
                            0x55 as f32 / 255.0,
                            0xd6 as f32 / 255.0,
                        ),
                    ));
                    hl_bgs.push((
                        "svg:#693de0",
                        (
                            0x69 as f32 / 255.0,
                            0x3d as f32 / 255.0,
                            0xe0 as f32 / 255.0,
                        ),
                    ));
                }
                for (bg_name, bg) in hl_bgs {
                    for var in ["hl_text", "hl_gloss", "hl_faint", "hl_fresh", "hl_diff"] {
                        let fg = composite_over(theme.color(&ColorRef::Variable(var.into())), bg);
                        let ratio = contrast_ratio(fg, bg);
                        assert!(
                            ratio >= 4.5,
                            "theme {id} (dark={dark}) `{var}` on `{bg_name}` contrast {ratio:.2} < 4.5"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn wbe3_inline_mode_with_trailing_renders_single_bottom_pager_below_first_candidate() {
        use crate::frame::{Frame, Row};
        use crate::layout::Layout;
        use crate::renderer::HitTarget;

        let mut r = crate::Renderer::new(bamboo_slip::FontLibrary::system("zh-CN").unwrap());
        let plain = Frame {
            rows: vec![Row::plain(1, "键入"), Row::plain(2, "渐入")],
            highlighted: Some(0),
            ..Frame::default()
        };
        let with_trailing = Frame {
            sentence: Some("很高兴认识你".into()),
            footer: Some("1/3".into()),
            next_page: true,
            ..plain.clone()
        };
        for id in ["yima", "zhiyi", "glass", "shuishan-glass"] {
            for dark in [false, true] {
                let theme = Theme::builtin(id, dark).unwrap();
                for layout in [Layout::Vertical, Layout::Horizontal] {
                    let p_ren = r.render(&plain, layout, &theme, 1.0).unwrap();
                    let t_ren = r.render(&with_trailing, layout, &theme, 1.0).unwrap();
                    let cand_y_plain = p_ren
                        .hits
                        .iter()
                        .find(|h| h.target == HitTarget::Candidate(0))
                        .unwrap()
                        .y;
                    let cand0 = t_ren
                        .hits
                        .iter()
                        .find(|h| h.target == HitTarget::Candidate(0))
                        .unwrap();
                    let next_hits: Vec<_> = t_ren
                        .hits
                        .iter()
                        .filter(|h| h.target == HitTarget::Page(1))
                        .collect();
                    assert_eq!(
                        next_hits.len(),
                        1,
                        "{id} dark={dark} {layout:?}: expected single next_page hit, got {}",
                        next_hits.len()
                    );
                    assert!(
                        (cand_y_plain - cand0.y).abs() <= 1.0,
                        "{id} dark={dark} {layout:?}: cand Y shifted {} -> {}",
                        cand_y_plain,
                        cand0.y
                    );
                    assert!(
                        next_hits[0].y >= cand0.y + cand0.height - 0.5,
                        "{id} dark={dark} {layout:?}: next_page Y {} must be below cand0 bottom {}",
                        next_hits[0].y,
                        cand0.y + cand0.height
                    );
                }
            }
        }
    }

    #[test]
    fn builtin_themes_match_zhiyi_baseline_and_compact_mode_shrinks_cleanly() {
        let lib = ThemeLibrary::load(None);
        for id in [
            "yima",
            "zhiyi",
            "glass",
            "shuishan-glass",
            "liquid-highlight",
            "slate",
            "sujian",
            "system-blue",
            "wechat",
            "high-contrast-light",
            "high-contrast-dark",
        ] {
            let normal = lib.resolve(id, false).with_compact(false);
            let cand = normal.font("candidate");
            let idx = normal.font("index");
            let ann = normal.font("annotation");
            assert!(
                (cand.size - 18.7).abs() < 0.01,
                "{id} candidate size={}",
                cand.size
            );
            assert!(
                (cand.line_height - 24.0).abs() < 0.01,
                "{id} candidate lh={}",
                cand.line_height
            );
            assert!(
                (idx.size - 15.0).abs() < 0.01,
                "{id} index size={}",
                idx.size
            );
            assert!(
                (ann.size - 14.0).abs() < 0.01,
                "{id} annotation size={}",
                ann.size
            );

            let frame = crate::Frame {
                preedit: Some(crate::Preedit {
                    segments: vec![crate::PreeditSegment {
                        text: "zhiyi".into(),
                        style: crate::PreeditStyle::Typed,
                    }],
                    cursor: 5,
                }),
                rows: vec![crate::Row::plain(1, "知意"), crate::Row::plain(2, "逸码")],
                highlighted: Some(0),
                footer: Some("1/2".into()),
                previous_page: false,
                next_page: true,
                ..crate::Frame::default()
            };
            let mut renderer =
                crate::Renderer::new(bamboo_slip::FontLibrary::system("zh-CN").unwrap());
            let vn = renderer
                .render(&frame, crate::Layout::Vertical, &normal, 1.0)
                .unwrap();
            let compact = normal.with_compact(true);
            let vc = renderer
                .render(&frame, crate::Layout::Vertical, &compact, 1.0)
                .unwrap();
            assert!(
                vc.content_height < vn.content_height,
                "{id} vertical compact height {} should be < normal {}",
                vc.content_height,
                vn.content_height
            );
            assert!(
                vc.content_width <= vn.content_width,
                "{id} vertical compact width {} should be <= normal {}",
                vc.content_width,
                vn.content_width
            );
            let hn = renderer
                .render(&frame, crate::Layout::Horizontal, &normal, 1.0)
                .unwrap();
            let hc = renderer
                .render(&frame, crate::Layout::Horizontal, &compact, 1.0)
                .unwrap();
            assert!(
                hc.content_height < hn.content_height,
                "{id} horizontal compact height {} should be < normal {}",
                hc.content_height,
                hn.content_height
            );
            println!(
                "{id:20} V: {}x{} -> {}x{} | H: {}x{} -> {}x{}",
                vn.content_width,
                vn.content_height,
                vc.content_width,
                vc.content_height,
                hn.content_width,
                hn.content_height,
                hc.content_width,
                hc.content_height
            );
        }
    }

    #[test]
    fn wan4_squeeze_highlight_and_cells_vertical_default_false_and_parse_true() {
        let base = Theme::light();
        assert!(!base.squeeze_highlight());
        assert!(!base.cells_vertical());

        let raw = include_str!("../../themes/zhiyi/theme.json");
        let patched = raw.replace(
            "\"schema\": 1,",
            "\"schema\": 1,\n  \"squeeze_highlight\": true,\n  \"cells_vertical\": true,",
        );
        let custom = Theme::from_json(&patched, false).expect("parse theme with wan4 presets");
        assert!(custom.squeeze_highlight());
        assert!(custom.cells_vertical());
        assert!(!custom.with_animations(false).squeeze_highlight());
    }
}
