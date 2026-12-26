//! 原生「主题自定义（Theme Studio）」消息定义（`WBJ.3`–`WBJ.7`）。

use bamboo_slip::{Color, DragPhase, Edit};
use yiime_render::{IndicatorPos, StudioAppearance};

/// 编辑区 6 大正交页签。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StudioTab {
    #[default]
    Colors,
    MaterialText,
    Geometry,
    Companions,
    Source,
}

impl StudioTab {
    pub const ALL: [Self; 5] = [
        Self::Colors,
        Self::MaterialText,
        Self::Geometry,
        Self::Companions,
        Self::Source,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Colors => crate::i18n::tr("appearance.studio_tab_colors"),
            Self::MaterialText => crate::i18n::tr("appearance.studio_tab_material_text"),
            Self::Geometry => crate::i18n::tr("appearance.studio_tab_geometry"),
            Self::Companions => crate::i18n::tr("appearance.studio_tab_companions"),
            Self::Source => crate::i18n::tr("appearance.studio_tab_source"),
        }
    }
}

/// 真引擎预览舞台四视图切换。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StudioPreviewView {
    #[default]
    CandidateVertical,
    CandidateHorizontal,
    CandidateStrip,
    Status,
    Panel,
    Keyboard,
}

impl StudioPreviewView {
    pub const ALL: [Self; 6] = [
        Self::CandidateVertical,
        Self::CandidateHorizontal,
        Self::CandidateStrip,
        Self::Status,
        Self::Panel,
        Self::Keyboard,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::CandidateVertical => crate::i18n::tr("appearance.studio_view_vertical"),
            Self::CandidateHorizontal => crate::i18n::tr("appearance.studio_view_horizontal"),
            Self::CandidateStrip => crate::i18n::tr("appearance.studio_view_strip"),
            Self::Status => crate::i18n::tr("appearance.studio_view_status"),
            Self::Panel => crate::i18n::tr("appearance.studio_view_panel"),
            Self::Keyboard => crate::i18n::tr("appearance.studio_view_keyboard"),
        }
    }
}

/// 三桌面底板切换（检验半透明毛玻璃与投影）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StudioBackdrop {
    #[default]
    Mountain,
    White,
    Black,
}

impl StudioBackdrop {
    pub const ALL: [Self; 3] = [Self::Mountain, Self::White, Self::Black];

    pub fn label(self) -> &'static str {
        match self {
            Self::Mountain => crate::i18n::tr("appearance.studio_backdrop_mountain"),
            Self::White => crate::i18n::tr("appearance.studio_backdrop_white"),
            Self::Black => crate::i18n::tr("appearance.studio_backdrop_black"),
        }
    }
}

/// 色彩编辑模式：浅色板 / 深色板 / 浅深同步锁定。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StudioPaletteMode {
    #[default]
    Light,
    Dark,
    SyncBoth,
}

impl StudioPaletteMode {
    pub const ALL: [Self; 3] = [Self::Light, Self::Dark, Self::SyncBoth];

    pub fn label(self) -> &'static str {
        match self {
            Self::Light => crate::i18n::tr("appearance.studio_palette_light"),
            Self::Dark => crate::i18n::tr("appearance.studio_palette_dark"),
            Self::SyncBoth => crate::i18n::tr("appearance.studio_palette_sync"),
        }
    }
}

/// 主题自定义元数据字段。
#[derive(Debug, Clone)]
pub enum StudioMetaEdit {
    Id(Edit),
    Name(Edit),
    Author(Edit),
    License(Edit),
    Appearance(StudioAppearance),
}

/// 主题材质字段。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudioMaterialKind {
    Opaque,
    Glass,
    Image,
}

impl StudioMaterialKind {
    pub const ALL: [Self; 3] = [Self::Opaque, Self::Glass, Self::Image];

    pub fn label(self) -> &'static str {
        match self {
            Self::Opaque => crate::i18n::tr("appearance.studio_mat_opaque"),
            Self::Glass => crate::i18n::tr("appearance.studio_mat_glass"),
            Self::Image => crate::i18n::tr("appearance.studio_mat_image"),
        }
    }
}

/// 几何与胶囊参数更新。
#[derive(Debug, Clone, Copy)]
pub enum StudioGeometryEdit {
    WindowPad(usize, f32),
    WindowRadius(f32),
    WindowBorderWidth(f32),
    ShadowBlur(f32),
    ShadowY(f32),
    RimLight(bool),
    RowHeight(f32),
    ItemGap(f32),
    HlRadius(f32),
    HlGradientAngle(f32),
    HlBorderWidth(f32),
    HlGlowBlur(f32),
    HlIndicatorEnabled(bool),
    HlIndicatorPos(IndicatorPos),
    HlIndicatorThickness(f32),
    HlIndicatorInset(f32),
    HlIndicatorRadius(f32),
    SqueezeHighlight(bool),
    CellsVertical(bool),
}

/// 字体与高亮字效参数更新。
#[derive(Debug, Clone)]
pub enum StudioTextEdit {
    GammaLight(f32),
    GammaDark(f32),
    StyleSize(String, f32),
    StyleLineHeight(String, f32),
    StyleWeight(String, u16),
    HlBold(bool),
    HlStrokeWidth(f32),
    HlGlowBlur(f32),
    FamilyText(Edit),
    CommitFamily,
}

/// 配套子窗口参数更新。
#[derive(Debug, Clone, Copy)]
pub enum StudioCompanionEdit {
    StatusPadding(f32),
    StatusRadius(f32),
    StatusSeparatorWidth(f32),
    StatusGearSize(f32),
    PanelPadding(f32),
    PanelRadius(f32),
    PanelCell(f32),
    PanelCellGap(f32),
    PanelCellRadius(f32),
    PanelPillPadX(f32),
    PanelPillPadY(f32),
    KbKeyWidth(f32),
    KbKeyHeight(f32),
    KbRootKeyWidth(f32),
    KbRootKeyHeight(f32),
    KbGap(f32),
    KbPadding(f32),
    KbRadius(f32),
    KbKeyRadius(f32),
    MenuBorderWidth(f32),
    MenuRadius(f32),
}

#[derive(Debug, Clone)]
pub enum StudioMessage {
    ToggleOpen,
    LoadFromActive,
    SelectTab(StudioTab),
    SelectView(StudioPreviewView),
    SelectBackdrop(StudioBackdrop),
    ToggleSplit,
    ToggleCompareOriginal,
    SelectSample(usize),
    SelectCandidate(usize),
    PaletteMode(StudioPaletteMode),
    ToggleColorPicker(String),
    ColorDrag(String, Color, DragPhase),
    EditHex(String, Edit),
    CommitHex(String),
    ResetColor(String),
    CopyColor(String),
    FillAccentEnds,
    EditCustomVarName(Edit),
    AddCustomVar,
    RemoveCustomVar(String),
    Meta(StudioMetaEdit),
    SetMaterialKind(StudioMaterialKind),
    ToggleNineSlice,
    CalibrateGlass,
    AutoFixContrast,
    ImportAssetImage,
    ImportBundledFont,
    Text(StudioTextEdit),
    Geometry(StudioGeometryEdit),
    Companion(StudioCompanionEdit),
    EditSource(Edit),
    ApplySource,
    CopySource,
    Undo,
    Redo,
    ResetAll,
    SaveOverride,
    SaveAsNew,
    CreateBlank,
    CloneCurrent,
    ExportJson,
    ExportZip,
    BatchImport,
}
