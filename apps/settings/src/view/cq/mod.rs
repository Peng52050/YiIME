//! 澄青 HTML 1:1 视觉原语组件库（对齐 `YiIME-澄青-全模块预览.html`）。
//!
//! 仅呈现真实配置与运行态数据：立体键帽（`.keyboard`）、深海青切换胶囊（`.toast`）、
//! 警告/提示条（`.tip` / `.tip.warning`）、26 键顶功大小码实时矩阵（`.grid`）、
//! 配置来源徽章与进度条（`.meter`）。

pub(crate) mod icons;
pub(crate) mod illustrations;
pub(crate) mod motifs;
pub(crate) mod routes;
pub(crate) mod ui;

use bamboo_slip::taffy::{
    AlignItems, Dimension, FlexDirection, FlexWrap, JustifyContent, LengthPercentage, NodeId, Rect,
    Size, Style,
};
use bamboo_slip::{
    BoxPaint, Color, Effect, EffectKind, Fill, Interact, RenderError, Ui, Visual, paragraph,
};

use crate::message::Message;
use crate::view::Page;

/// 对齐 HTML `.light` / `.dark` 的完整语义令牌集合（`WCA.6` / `WCB.3`）。
#[allow(dead_code)]
pub struct CqTokens {
    pub control_edge: Color,
    pub heading: Color,
    pub link: Color,
    pub switch_off: Color,
    pub warning: Color,
    pub warning_surface: Color,
    pub danger: Color,
    pub danger_surface: Color,
    pub success: Color,
    pub toast_surface: Color,
    pub toast_border: Color,
    pub toast_text: Color,
    pub toast_label: Color,
    pub shadow: Color,
}

impl CqTokens {
    pub fn of(page: &Page) -> Self {
        if page.settings.effective_dark() {
            Self {
                control_edge: Color::rgb(0x48, 0x65, 0x77),
                heading: Color::rgb(0xF0, 0xF7, 0xFC),
                link: Color::rgb(0x7C, 0xE4, 0xD1),
                switch_off: Color::rgb(0x4A, 0x60, 0x73),
                warning: Color::rgb(0xFF, 0xD2, 0x8A),
                warning_surface: Color::rgb(0x3D, 0x2B, 0x11),
                danger: Color::rgb(0xFF, 0xA8, 0xA8),
                danger_surface: Color::rgb(0x3F, 0x1D, 0x21),
                success: Color::rgb(0x7C, 0xE4, 0xD1),
                toast_surface: Color::rgb(0x10, 0x26, 0x38),
                toast_border: Color::rgb(0x48, 0x65, 0x77),
                toast_text: Color::rgb(0xFF, 0xFF, 0xFF),
                toast_label: Color::rgb(0x8B, 0xEB, 0xD7),
                shadow: Color::rgba(0x00, 0x00, 0x00, 0x50),
            }
        } else {
            Self {
                control_edge: Color::rgb(0x75, 0x89, 0x9A),
                heading: Color::rgb(0x0E, 0x22, 0x33),
                link: Color::rgb(0x0E, 0x68, 0x8A),
                switch_off: Color::rgb(0x4F, 0x64, 0x75),
                warning: Color::rgb(0x85, 0x43, 0x00),
                warning_surface: Color::rgb(0xFF, 0xF1, 0xDF),
                danger: Color::rgb(0xA6, 0x1E, 0x24),
                danger_surface: Color::rgb(0xFD, 0xEB, 0xEC),
                success: Color::rgb(0x12, 0x67, 0x5F),
                toast_surface: Color::rgb(0x10, 0x26, 0x38),
                toast_border: Color::rgb(0x48, 0x65, 0x77),
                toast_text: Color::rgb(0xFF, 0xFF, 0xFF),
                toast_label: Color::rgb(0x8B, 0xEB, 0xD7),
                shadow: Color::rgba(0x0E, 0x22, 0x33, 0x1A),
            }
        }
    }
}

/// HTML `.keyboard` 立体键帽。
pub fn keycap(ui: &mut Ui<Message>, page: &Page, label: &str) -> Result<NodeId, RenderError> {
    let tok = CqTokens::of(page);
    let colors = &page.theme.colors;
    let txt = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: label.to_owned(),
            style: page.theme.text(12.5, 600, colors.text),
        },
        &[],
    )?;
    ui.scene().node(
        Style {
            padding: Rect {
                left: LengthPercentage::length(page.px(10.0)),
                right: LengthPercentage::length(page.px(10.0)),
                top: LengthPercentage::length(page.px(5.0)),
                bottom: LengthPercentage::length(page.px(5.0)),
            },
            align_items: AlignItems::CENTER,
            justify_content: JustifyContent::CENTER,
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(colors.well)),
            border: Some((page.px(1.0).max(1.0), tok.control_edge)),
            radius: page.px(7.0),
        }),
        &[txt],
    )
}

/// 键位行（左标签 + 右侧 `.keyboard` 键帽）。
pub fn keycap_row(
    ui: &mut Ui<Message>,
    page: &Page,
    title: &str,
    combo: &str,
) -> Result<NodeId, RenderError> {
    let colors = &page.theme.colors;
    let label = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: title.to_owned(),
            style: page.theme.text(13.0, 500, colors.secondary),
        },
        &[],
    )?;
    let cap = keycap(ui, page, combo)?;
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            justify_content: JustifyContent::SPACE_BETWEEN,
            flex_wrap: FlexWrap::Wrap,
            gap: page.gap(8.0),
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Group,
        &[label, cap],
    )
}

/// HTML `.toast` 深海青方案切换提示胶囊预览。
pub fn toast_pill(
    ui: &mut Ui<Message>,
    page: &Page,
    name: &str,
    mode_tag: &str,
) -> Result<NodeId, RenderError> {
    let tok = CqTokens::of(page);
    let title = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: name.to_owned(),
            style: page.theme.text(13.5, 650, tok.toast_text),
        },
        &[],
    )?;
    let tag = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: mode_tag.to_owned(),
            style: page.theme.text(12.5, 550, tok.toast_label),
        },
        &[],
    )?;
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: page.gap(10.0),
            padding: Rect {
                left: LengthPercentage::length(page.px(14.0)),
                right: LengthPercentage::length(page.px(14.0)),
                top: LengthPercentage::length(page.px(8.0)),
                bottom: LengthPercentage::length(page.px(8.0)),
            },
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(tok.toast_surface)),
            border: Some((page.px(1.0).max(1.0), tok.toast_border)),
            radius: page.px(10.0),
        }),
        &[title, tag],
    )
}

/// HTML `.tip` / `.tip.warning` 提示说明框。
pub fn tip_box(
    ui: &mut Ui<Message>,
    page: &Page,
    text: &str,
    warning: bool,
) -> Result<NodeId, RenderError> {
    let tok = CqTokens::of(page);
    let colors = &page.theme.colors;
    let (bg, fg) = if warning {
        (tok.warning_surface, tok.warning)
    } else {
        (colors.chip, colors.chip_text)
    };
    let node = paragraph(ui, &page.theme, text, Some(fg))?;
    ui.scene().node(
        Style {
            padding: Rect {
                left: LengthPercentage::length(page.px(14.0)),
                right: LengthPercentage::length(page.px(14.0)),
                top: LengthPercentage::length(page.px(10.0)),
                bottom: LengthPercentage::length(page.px(10.0)),
            },
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(bg)),
            border: None,
            radius: page.px(9.0),
        }),
        &[node],
    )
}

/// 配置来源徽章（`[全局]` / `[方案默认]` / `[个人覆写]`）。
pub fn source_badge(
    ui: &mut Ui<Message>,
    page: &Page,
    label: &str,
    overridden: bool,
) -> Result<NodeId, RenderError> {
    let colors = &page.theme.colors;
    let (bg, fg) = if overridden {
        (colors.chip, colors.chip_text)
    } else {
        (colors.well, colors.secondary)
    };
    let txt = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: label.to_owned(),
            style: page.theme.text(11.5, 600, fg),
        },
        &[],
    )?;
    ui.scene().node(
        Style {
            padding: Rect {
                left: LengthPercentage::length(page.px(8.0)),
                right: LengthPercentage::length(page.px(8.0)),
                top: LengthPercentage::length(page.px(2.0)),
                bottom: LengthPercentage::length(page.px(2.0)),
            },
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(bg)),
            border: None,
            radius: page.px(6.0),
        }),
        &[txt],
    )
}

/// 顶功 26 字母实时 `A 大码 / B 小码 / 缺失或冲突` 可视化矩阵（标准三行错位 QWERTY 普通键盘）。
pub fn ding_key_matrix(
    ui: &mut Ui<Message>,
    page: &Page,
    major_keys: &str,
    minor_keys: &str,
) -> Result<NodeId, RenderError> {
    const ROWS: [&str; 3] = ["qwertyuiop", "asdfghjkl", "zxcvbnm"];
    const ROW_INDENTS_PT: [f32; 3] = [0.0, 16.0, 34.0];

    let tok = CqTokens::of(page);
    let colors = &page.theme.colors;
    let major = major_keys.to_ascii_lowercase();
    let minor = minor_keys.to_ascii_lowercase();
    let mut rows_nodes = Vec::with_capacity(ROWS.len());
    let mut missing_or_conflict = Vec::new();

    for (row_idx, row_chars) in ROWS.iter().enumerate() {
        let mut keys = Vec::with_capacity(row_chars.len());
        for ch in row_chars.chars() {
            let is_major = major.contains(ch);
            let is_minor = minor.contains(ch);
            let (bg, fg, border_color) = if is_major && !is_minor {
                (colors.accent, colors.on_accent, colors.accent)
            } else if is_minor && !is_major {
                (colors.chip, colors.chip_text, tok.control_edge)
            } else {
                missing_or_conflict.push(ch.to_ascii_uppercase());
                (tok.warning_surface, tok.warning, tok.warning)
            };
            let label = ch.to_ascii_uppercase().to_string();
            let txt = ui.scene().node(
                Style::default(),
                Visual::Text {
                    text: label,
                    style: page.theme.text(12.5, 650, fg),
                },
                &[],
            )?;
            let cell = ui.scene().node(
                Style {
                    size: Size {
                        width: Dimension::length(page.px(32.0)),
                        height: Dimension::length(page.px(32.0)),
                    },
                    align_items: AlignItems::CENTER,
                    justify_content: JustifyContent::CENTER,
                    ..Style::default()
                },
                Visual::Box(BoxPaint {
                    fill: Some(Fill::Solid(bg)),
                    border: Some((page.px(1.0).max(1.0), border_color)),
                    radius: page.px(6.0),
                }),
                &[txt],
            )?;
            keys.push(cell);
        }
        rows_nodes.push(ui.scene().node(
            Style {
                flex_direction: FlexDirection::Row,
                gap: page.gap(6.0),
                padding: Rect {
                    left: LengthPercentage::length(page.px(ROW_INDENTS_PT[row_idx])),
                    right: LengthPercentage::length(0.0),
                    top: LengthPercentage::length(0.0),
                    bottom: LengthPercentage::length(0.0),
                },
                ..Style::default()
            },
            Visual::Group,
            &keys,
        )?);
    }
    let keyboard = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            gap: page.gap(6.0),
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Group,
        &rows_nodes,
    )?;
    let legend_text = if missing_or_conflict.is_empty() {
        "深翠 = 大码（A） · 浅翠 = 小码（B） · 26 键已全部覆盖".to_owned()
    } else {
        let chars: String = missing_or_conflict
            .into_iter()
            .map(|c| c.to_string())
            .collect::<Vec<_>>()
            .join(" / ");
        format!("深翠 = 大码（A） · 浅翠 = 小码（B） · 琥珀 = 漏键或冲突（{chars}）")
    };
    let legend = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: legend_text,
            style: page.theme.text(12.0, 500, colors.secondary),
        },
        &[],
    )?;
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            gap: page.gap(10.0),
            padding: Rect {
                left: LengthPercentage::length(page.px(14.0)),
                right: LengthPercentage::length(page.px(14.0)),
                top: LengthPercentage::length(page.px(12.0)),
                bottom: LengthPercentage::length(page.px(12.0)),
            },
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(colors.well)),
            border: Some((page.px(1.0).max(1.0), colors.line)),
            radius: page.px(10.0),
        }),
        &[keyboard, legend],
    )
}

/// 澄青 HTML 风格灰底圆角实时预览舞台（对齐截图 `管理方案` / `字体与材质` 右卡预览框）。
pub fn stage_box(
    ui: &mut Ui<Message>,
    page: &Page,
    children: &[NodeId],
) -> Result<NodeId, RenderError> {
    let colors = &page.theme.colors;
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            gap: page.gap(10.0),
            padding: Rect {
                left: LengthPercentage::length(page.px(18.0)),
                right: LengthPercentage::length(page.px(18.0)),
                top: LengthPercentage::length(page.px(16.0)),
                bottom: LengthPercentage::length(page.px(16.0)),
            },
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(colors.well)),
            border: Some((page.px(1.0).max(1.0), colors.line)),
            radius: page.px(10.0),
        }),
        children,
    )
}

/// 澄青 HTML 风格底部全宽薄荷绿提示条（`.tip`：`ⓘ  <text>`）。
pub fn tip_footer(ui: &mut Ui<Message>, page: &Page, text: &str) -> Result<NodeId, RenderError> {
    let colors = &page.theme.colors;
    let icon = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: "ⓘ".to_owned(),
            style: page.theme.text(14.0, 600, colors.chip_text),
        },
        &[],
    )?;
    let p = paragraph(ui, &page.theme, text, Some(colors.chip_text))?;
    let body = ui.scene().node(
        Style {
            flex_grow: 1.0,
            flex_shrink: 1.0,
            min_size: Size {
                width: bamboo_slip::taffy::LengthPercentageAuto::length(0.0),
                height: bamboo_slip::taffy::LengthPercentageAuto::auto(),
            },
            ..Style::default()
        },
        Visual::Group,
        &[p],
    )?;
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: page.gap(10.0),
            padding: Rect {
                left: LengthPercentage::length(page.px(18.0)),
                right: LengthPercentage::length(page.px(18.0)),
                top: LengthPercentage::length(page.px(13.0)),
                bottom: LengthPercentage::length(page.px(13.0)),
            },
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(colors.chip)),
            border: None,
            radius: page.px(10.0),
        }),
        &[icon, body],
    )
}

/// 对齐目标截图 2「字体与材质」右栏的实时字形/音标/英文预览舞台。
#[allow(dead_code)]
pub fn font_stage_preview(
    ui: &mut Ui<Message>,
    page: &Page,
    candidate_size: f32,
    annotation_size: f32,
    weight: u16,
    font_label: &str,
) -> Result<NodeId, RenderError> {
    let colors = &page.theme.colors;
    let tok = CqTokens::of(page);
    let badge_glyph = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: "逸".to_owned(),
            style: page.theme.text(18.0, 700, colors.chip_text),
        },
        &[],
    )?;
    let icon_tile = ui.scene().node(
        Style {
            size: Size {
                width: Dimension::length(page.px(42.0)),
                height: Dimension::length(page.px(42.0)),
            },
            align_items: AlignItems::CENTER,
            justify_content: JustifyContent::CENTER,
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(colors.chip)),
            border: None,
            radius: page.px(11.0),
        }),
        &[badge_glyph],
    )?;
    let heading = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: "逸输入法  YiIME".to_owned(),
            style: page.theme.text(15.5, 650, colors.text),
        },
        &[],
    )?;
    let sub = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: format!("候选字形、音标与英文预览 · {font_label}"),
            style: page.theme.text(12.0, 500, colors.secondary),
        },
        &[],
    )?;
    let title_col = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            gap: page.gap(2.0),
            ..Style::default()
        },
        Visual::Group,
        &[heading, sub],
    )?;
    let head_row = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: page.gap(12.0),
            ..Style::default()
        },
        Visual::Group,
        &[icon_tile, title_col],
    )?;

    let lead_size = candidate_size.clamp(13.0, 24.0);
    let ann_size = annotation_size.clamp(10.0, 18.0);
    let chip_word_txt = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: "开发".to_owned(),
            style: page.theme.text(lead_size, weight, colors.on_accent),
        },
        &[],
    )?;
    let chip_word = ui.scene().node(
        Style {
            padding: Rect {
                left: LengthPercentage::length(page.px(12.0)),
                right: LengthPercentage::length(page.px(12.0)),
                top: LengthPercentage::length(page.px(6.0)),
                bottom: LengthPercentage::length(page.px(6.0)),
            },
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(colors.accent)),
            border: None,
            radius: page.px(7.0),
        }),
        &[chip_word_txt],
    )?;
    let make_plain_chip = |ui: &mut Ui<Message>, label: &str| -> Result<NodeId, RenderError> {
        let t = ui.scene().node(
            Style::default(),
            Visual::Text {
                text: label.to_owned(),
                style: page.theme.text(ann_size, 500, colors.text),
            },
            &[],
        )?;
        ui.scene().node(
            Style {
                padding: Rect {
                    left: LengthPercentage::length(page.px(11.0)),
                    right: LengthPercentage::length(page.px(11.0)),
                    top: LengthPercentage::length(page.px(6.0)),
                    bottom: LengthPercentage::length(page.px(6.0)),
                },
                ..Style::default()
            },
            Visual::Box(BoxPaint {
                fill: Some(Fill::Solid(colors.surface)),
                border: Some((page.px(1.0).max(1.0), tok.control_edge)),
                radius: page.px(7.0),
            }),
            &[t],
        )
    };
    let py_chip = make_plain_chip(ui, "kāi fā")?;
    let en_chip = make_plain_chip(ui, "develop")?;
    let chips_row = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::CENTER,
            gap: page.gap(8.0),
            ..Style::default()
        },
        Visual::Group,
        &[chip_word, py_chip, en_chip],
    )?;
    stage_box(ui, page, &[head_row, chips_row])
}

/// 澄青 HTML 风格内嵌文字胶囊开关（`开 ○` / `○ 关`，height `28pt`、圆角 `99pt`）。
#[allow(dead_code)]
pub fn labeled_switch(
    ui: &mut Ui<Message>,
    page: &Page,
    key_id: &'static str,
    on: bool,
    on_toggle: Message,
) -> Result<NodeId, RenderError> {
    let tok = CqTokens::of(page);
    let colors = &page.theme.colors;
    let key = ui.key(("cq-switch", key_id));
    let (bg, fg, label) = if on {
        (colors.accent, colors.on_accent, "开")
    } else {
        (tok.switch_off, Color::rgb(0xFF, 0xFF, 0xFF), "关")
    };
    let text = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: label.to_owned(),
            style: page.theme.text(12.5, 650, fg),
        },
        &[],
    )?;
    let knob = ui.scene().node(
        Style {
            size: Size {
                width: Dimension::length(page.px(18.0)),
                height: Dimension::length(page.px(18.0)),
            },
            ..Style::default()
        },
        Visual::solid(Color::rgb(0xFF, 0xFF, 0xFF), page.px(9.0)),
        &[],
    )?;
    let children = if on { [text, knob] } else { [knob, text] };
    let node = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: page.gap(7.0),
            size: Size {
                width: Dimension::auto(),
                height: Dimension::length(page.px(28.0)),
            },
            padding: Rect {
                left: LengthPercentage::length(page.px(if on { 10.0 } else { 5.0 })),
                right: LengthPercentage::length(page.px(if on { 5.0 } else { 10.0 })),
                top: LengthPercentage::length(0.0),
                bottom: LengthPercentage::length(0.0),
            },
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(bg)),
            border: None,
            radius: page.px(99.0),
        }),
        &children,
    )?;
    ui.interact(node, key, Interact::new().on_click(on_toggle));
    Ok(node)
}

/// 澄青 HTML 风格右对齐动作链接（如 `选择目录 >` / `调整顺序 >`）。
#[allow(dead_code)]
pub fn action_link(
    ui: &mut Ui<Message>,
    page: &Page,
    key_id: &'static str,
    label: &str,
    on_click: Message,
) -> Result<NodeId, RenderError> {
    let tok = CqTokens::of(page);
    let key = ui.key(("cq-link", key_id));
    let txt = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: format!("{label}  ›"),
            style: page.theme.text(13.0, 600, tok.link),
        },
        &[],
    )?;
    ui.interact(txt, key, Interact::new().on_click(on_click));
    Ok(txt)
}

/// 澄青 HTML 风格带柔阴影的圆角白卡（`border-radius: 13pt`、`0 3px 9px` 阴影）。
#[allow(dead_code)]
pub fn cq_card(
    ui: &mut Ui<Message>,
    page: &Page,
    title: &str,
    trailing: Option<NodeId>,
    body: &[NodeId],
) -> Result<NodeId, RenderError> {
    let tok = CqTokens::of(page);
    let colors = &page.theme.colors;
    let heading = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: title.to_owned(),
            style: page.theme.text(17.0, 700, tok.heading),
        },
        &[],
    )?;
    let header_children = match trailing {
        Some(node) => vec![heading, node],
        None => vec![heading],
    };
    let header = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            justify_content: JustifyContent::SPACE_BETWEEN,
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Group,
        &header_children,
    )?;
    let mut children = Vec::with_capacity(body.len() + 1);
    children.push(header);
    children.extend_from_slice(body);
    let card = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            gap: page.gap(12.0),
            padding: Rect {
                left: LengthPercentage::length(page.px(24.0)),
                right: LengthPercentage::length(page.px(24.0)),
                top: LengthPercentage::length(page.px(22.0)),
                bottom: LengthPercentage::length(page.px(16.0)),
            },
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(colors.surface)),
            border: Some((page.px(1.0).max(1.0), colors.line)),
            radius: page.px(13.0),
        }),
        &children,
    )?;
    ui.scene().set_effects(
        card,
        vec![Effect {
            kind: EffectKind::DropShadow,
            x: 0.0,
            y: page.px(3.0),
            blur: page.px(9.0),
            spread: 0.0,
            color: tok.shadow,
        }],
    );
    Ok(card)
}
