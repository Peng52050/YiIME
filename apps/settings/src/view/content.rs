//! 右边的内容区，按外观排：竹青整页可滚；macOS 顶上浮着一条工具栏（前后箭头加页名），下面居中一栏从它底下滚过；
//! Windows 内容区顶上是 28 点的页标题，跟着整页一起滚。

use std::sync::Arc;

use bamboo_slip::taffy::{
    AlignItems, Dimension, FlexDirection, LengthPercentage, LengthPercentageAuto, NodeId, Position,
    Rect, Size, Style,
};
use bamboo_slip::{
    BoxPaint, Fill, Interact, Look, RenderError, ScrollArea, TITLEBAR, Ui, Visual, paragraph,
};

use super::Page;
use super::icons::Glyph;
use crate::i18n::tr_args;
use crate::message::Message;

/// macOS 工具栏的高度与下沿渐隐的高度（点）。
const TOOLBAR: f32 = 52.0;

const TOOLBAR_FADE: f32 = 14.0;

/// 检查便携版 `data/` 目录下是否缺少可选核心扩展资产（返回 `(资产 id, 展示文件名)`）。
pub(crate) fn detect_missing_portable_assets() -> Vec<(&'static str, &'static str)> {
    let Some(exe) = std::env::current_exe().ok() else {
        return Vec::new();
    };
    let Some(bin) = exe.parent() else {
        return Vec::new();
    };
    let Some(root) = (if bin.file_name().is_some_and(|n| n.eq_ignore_ascii_case("bin")) {
        bin.parent()
    } else {
        Some(bin)
    }) else {
        return Vec::new();
    };
    let generated = root.join("data/generated");
    if !generated.is_dir() {
        return Vec::new();
    }
    let downloads = crate::jobs::download::downloads_dir();
    let legacy_user_downloads = crate::system::paths::user_dir().map(|d| d.join("downloads"));
    let has_any = |bundled_rels: &[&str], download_rels: &[&str]| -> bool {
        if bundled_rels.iter().any(|rel| root.join(rel).is_file()) {
            return true;
        }
        downloads
            .as_ref()
            .is_some_and(|dl| download_rels.iter().any(|rel| dl.join(rel).is_file()))
            || legacy_user_downloads
                .as_ref()
                .is_some_and(|dl| download_rels.iter().any(|rel| dl.join(rel).is_file()))
    };
    let checks: [(&str, &[&str], &[&str], &str); 3] = [
        (
            "zhangju-full",
            &["data/generated/zhangju-full.yim", "data/generated/zhangju-full.ymm"],
            &[
                "models/zhangju-full.yim",
                "models/zhangju-full.ymm",
                "models/zhangju-full/zhangju-full.yim",
                "models/zhangju-full/zhangju-full.ymm",
            ],
            "zhangju-full.yim",
        ),
        (
            "general",
            &["data/generated/dicts/general.yi", "data/generated/dicts/general.ym"],
            &["dicts/general.yi", "dicts/general.ym", "dicts/general.qj"],
            "general.yi",
        ),
        (
            "component-reverse",
            &["data/reverse/component.yirev", "data/reverse/component.ymrev"],
            &["reverse/component.yirev", "reverse/component.ymrev"],
            "component.yirev",
        ),
    ];
    checks
        .into_iter()
        .filter(|(_, bundled_rels, dl_rels, _)| !has_any(bundled_rels, dl_rels))
        .map(|(id, _, _, label)| (id, label))
        .collect()
}

/// 返回缺失的可选扩展资产 ID 列表，供一键自动下载使用。
pub(crate) fn detect_missing_portable_asset_ids() -> Vec<&'static str> {
    detect_missing_portable_assets()
        .into_iter()
        .map(|(id, _)| id)
        .collect()
}

/// 内容区左右的边距（点）。
pub fn padding(look: Look) -> f32 {
    match look {
        Look::Plain => 22.0,
        Look::Mac => 16.0,
        Look::Fluent => 16.0,
    }
}

/// 内容一栏最宽多少点：窗口拉宽时 macOS 居中、Windows 靠左。
pub fn max_width(look: Look) -> Option<f32> {
    match look {
        Look::Plain => None,
        Look::Mac => Some(620.0),
        Look::Fluent => Some(1000.0),
    }
}

pub fn content(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let look = page.theme.look;
    let start = ui.scene().node(
        Style {
            position: Position::Absolute,
            size: Size {
                width: Dimension::length(1.0),
                height: Dimension::length(1.0),
            },
            inset: Rect {
                left: LengthPercentageAuto::length(0.0),
                top: LengthPercentageAuto::length(0.0),
                ..Rect::auto()
            },
            ..Style::default()
        },
        Visual::Group,
        &[],
    )?;
    ui.interact(
        start,
        super::page_start_key(page.settings.page),
        Interact::new(),
    );
    let mut children = vec![start];
    if look == Look::Fluent {
        children.push(text(ui, page, page.settings.page.sidebar_owner().sidebar_label(), 28.0, 600)?);
    }
    let tabs: Vec<_> = page
        .settings
        .page
        .tab_group()
        .iter()
        .copied()
        .filter(|id| id.shown())
        .collect();
    if tabs.len() >= 2 {
        let mut tab_nodes = Vec::with_capacity(tabs.len());
        for tab in tabs {
            let mut builder = bamboo_slip::Button::new(tab.label());
            if tab == page.settings.page {
                builder = builder.primary();
            }
            let btn = builder.build(ui, &page.theme, ("page-tab", tab), Message::Page(tab))?;
            tab_nodes.push(btn);
        }
        let bar = ui.scene().node(
            Style {
                flex_direction: FlexDirection::Row,
                gap: page.gap(8.0),
                padding: Rect {
                    top: LengthPercentage::length(page.px(2.0)),
                    bottom: LengthPercentage::length(page.px(4.0)),
                    left: LengthPercentage::length(0.0),
                    right: LengthPercentage::length(0.0),
                },
                ..Style::default()
            },
            Visual::Group,
            &tab_nodes,
        )?;
        children.push(bar);
    }
    // 配置文件读不了时每页顶上都说一声：界面这时是缺省值，不是文件里写的
    if let Some(error) = &page.settings.config_error {
        let text = tr_args("common.config_error", &[("error", error)]);
        children.push(paragraph(ui, &page.theme, &text, None)?);
    }
    // 启动/切换时发现词库、方案或符号源文件比二进制缓存更新，提示一键重新部署
    if !page.settings.dirty_deploy.is_empty() {
        let items = page.settings.dirty_deploy.join(", ");
        let msg = tr_args("common.deploy_pending", &[("items", &items)]);
        let btn = bamboo_slip::Button::new(crate::i18n::tr("common.deploy_now")).build(
            ui,
            &page.theme,
            "deploy-all-binaries",
            Message::DeployAllBinaries,
        )?;
        let row = bamboo_slip::SettingRow::new(&msg)
            .stacked()
            .control(btn)
            .build(ui, &page.theme)?;
        children.push(row);
    }
    if let Some(("deploy", text)) = &page.settings.notice {
        children.push(paragraph(ui, &page.theme, text, None)?);
    }
    // 便携版轻量化部署资产健康检测：点击「去下载」直接批量自动下载，失败时提供可点击双源直链
    let missing_assets = detect_missing_portable_assets();
    if !missing_assets.is_empty() {
        let missing_label = missing_assets
            .iter()
            .map(|(_, label)| *label)
            .collect::<Vec<_>>()
            .join("、");
        let mut any_failed = false;
        let mut active_progress: Vec<String> = Vec::new();
        for (id, label) in &missing_assets {
            let item = if *id == "zhangju-full" {
                yiime_download::Item::Model((*id).to_owned())
            } else {
                yiime_download::Item::Dict((*id).to_owned())
            };
            match page.settings.download.stage_of(&item) {
                Some(yiime_download::Stage::Failed(_)) => any_failed = true,
                Some(yiime_download::Stage::Downloading { done, total }) if total > 0 => {
                    let pct = (done.saturating_mul(100) / total).min(100);
                    active_progress.push(format!("{label} {pct}%"));
                }
                Some(yiime_download::Stage::Queued | yiime_download::Stage::Downloading { .. }) => {
                    active_progress.push(format!("{label}…"));
                }
                Some(yiime_download::Stage::Installing) => {
                    active_progress.push(format!("{label} 安装中"));
                }
                _ => {}
            }
        }
        let msg = tr_args(
            "scheme_favorites.missing_assets_notice",
            &[("items", &missing_label)],
        );
        let btn = bamboo_slip::Button::new(crate::i18n::tr("scheme_favorites.missing_assets_action"))
            .primary()
            .disabled(!active_progress.is_empty())
            .build(ui, &page.theme, "download-missing-assets", Message::DownloadMissingAssets)?;
        let row = bamboo_slip::SettingRow::new(&msg)
            .stacked()
            .control(btn)
            .build(ui, &page.theme)?;
        children.push(row);
        if !active_progress.is_empty() {
            let line = format!("正在自动下载（YiIME 主源 → 知意备选源）：{}", active_progress.join("、"));
            children.push(paragraph(ui, &page.theme, &line, None)?);
        } else if let Some(("missing_assets", text)) = &page.settings.notice {
            children.push(paragraph(ui, &page.theme, text, None)?);
        }
        // 严格「先拉取，确定无法下载再展示跳转」：仅下载失败后才显示外部直链跳转按钮
        if any_failed {
            let hint = paragraph(
                ui,
                &page.theme,
                crate::i18n::tr("scheme_favorites.missing_assets_links_hint"),
                None,
            )?;
            let l1 = bamboo_slip::Button::new(crate::i18n::tr("scheme_favorites.missing_assets_yiime_link"))
                .build(ui, &page.theme, "missing-link-yiime", Message::Run(crate::system::action::Action::OpenYiimeAssetsRelease))?;
            let l2 = bamboo_slip::Button::new(crate::i18n::tr("scheme_favorites.missing_assets_zhiyi_link"))
                .build(ui, &page.theme, "missing-link-zhiyi", Message::Run(crate::system::action::Action::OpenZhiyiReleases))?;
            let l3 = bamboo_slip::Button::new(crate::i18n::tr("scheme_favorites.missing_assets_mirror_link"))
                .build(ui, &page.theme, "missing-link-mirror", Message::Run(crate::system::action::Action::OpenZhiyiModelScope))?;
            children.push(hint);
            children.push(bamboo_slip::toolbar(ui, &page.theme, &[l1, l2, l3])?);
        }
    }
    children.extend(super::page_children(ui, page, page.settings.page)?);
    children.extend(super::help::help(ui, page)?);
    let side = LengthPercentage::length(page.px(padding(look)));
    let top = match look {
        Look::Plain => TITLEBAR + 12.0,
        Look::Mac => TOOLBAR + 4.0,
        Look::Fluent => 4.0,
    };
    let column = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            gap: page.gap(6.0),
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            max_size: Size {
                width: max_width(look).map_or(LengthPercentageAuto::auto(), |width| {
                    LengthPercentageAuto::length(page.px(width + padding(look) * 2.0))
                }),
                height: LengthPercentageAuto::auto(),
            },
            padding: Rect {
                left: side,
                right: side,
                top: LengthPercentage::length(page.px(top)),
                bottom: LengthPercentage::length(page.px(18.0)),
            },
            ..Style::default()
        },
        Visual::Group,
        &children,
    )?;
    let column = if look == Look::Mac {
        ui.scene().node(
            Style {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::CENTER,
                ..Style::default()
            },
            Visual::Group,
            &[column],
        )?
    } else {
        column
    };
    // 每页各记各的滚动位置
    let mut scroll = ScrollArea::new(Style {
        flex_grow: 1.0,
        ..Style::default()
    });
    if look == Look::Mac {
        scroll = scroll.obscured_top(TOOLBAR);
    }
    let scroll = scroll.build(ui, &page.theme, ("content", page.settings.page), column)?;
    if look != Look::Mac {
        return Ok(scroll);
    }
    // 系统设置的工具栏浮在内容上：往下滚时内容从它底下穿过，下沿渐隐，不是一刀切齐
    let toolbar = toolbar(ui, page)?;
    ui.scene().node(
        Style {
            flex_grow: 1.0,
            flex_direction: FlexDirection::Column,
            min_size: Size {
                width: LengthPercentageAuto::length(0.0),
                height: LengthPercentageAuto::auto(),
            },
            ..Style::default()
        },
        Visual::Group,
        &[scroll, toolbar],
    )
}

/// macOS 的工具栏：前后箭头的胶囊加当前页名；不写应用名。
fn toolbar(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let settings = page.settings;
    let back = arrow(
        ui,
        page,
        Glyph::Back,
        (!settings.back.is_empty()).then_some(Message::Back),
    )?;
    let forward = arrow(
        ui,
        page,
        Glyph::Forward,
        (!settings.forward.is_empty()).then_some(Message::Forward),
    )?;
    let colors = &page.theme.colors;
    let capsule = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_shrink: 0.0,
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(colors.button)),
            border: Some((page.px(0.5).max(1.0), colors.line)),
            radius: page.px(14.0),
        }),
        &[back, forward],
    )?;
    let title = text(ui, page, settings.page.label(), 15.0, 700)?;
    let window = page.palette.window;
    let (height, fade) = (page.px(TOOLBAR), page.px(TOOLBAR + TOOLBAR_FADE));
    ui.scene().node(
        Style {
            position: Position::Absolute,
            inset: Rect {
                left: LengthPercentageAuto::length(0.0),
                right: LengthPercentageAuto::length(0.0),
                top: LengthPercentageAuto::length(0.0),
                bottom: LengthPercentageAuto::auto(),
            },
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: page.gap(10.0),
            size: Size {
                width: Dimension::auto(),
                height: Dimension::length(fade),
            },
            padding: Rect {
                left: LengthPercentage::length(page.px(16.0)),
                right: LengthPercentage::length(page.px(16.0)),
                top: LengthPercentage::length(0.0),
                bottom: LengthPercentage::length(fade - height),
            },
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Linear {
                angle: 180.0,
                stops: vec![
                    (window, 0.0),
                    (window, height / fade),
                    (window.transparent(), 1.0),
                ],
            }),
            border: None,
            radius: 0.0,
        }),
        &[capsule, title],
    )
}

/// 胶囊里的一个箭头；没得翻（`message` 为空）时变淡、点了没反应。
fn arrow(
    ui: &mut Ui<Message>,
    page: &Page,
    glyph: Glyph,
    message: Option<Message>,
) -> Result<NodeId, RenderError> {
    let secondary = page.theme.colors.secondary;
    let color = if message.is_some() {
        secondary
    } else {
        bamboo_slip::Color {
            a: secondary.a / 3,
            ..secondary
        }
    };
    let (side, size) = (page.px(28.0), page.px(14.0));
    let inset = LengthPercentageAuto::length((side - size) / 2.0);
    let icon = ui.scene().node(
        Style {
            size: Size {
                width: Dimension::length(size),
                height: Dimension::length(size),
            },
            margin: Rect {
                left: inset,
                top: inset,
                right: LengthPercentageAuto::length(0.0),
                bottom: LengthPercentageAuto::length(0.0),
            },
            ..Style::default()
        },
        Visual::Icon {
            icon: Arc::new(glyph),
            size,
            color,
        },
        &[],
    )?;
    let node = ui.scene().node(
        Style {
            size: Size {
                width: Dimension::length(side),
                height: Dimension::length(side),
            },
            ..Style::default()
        },
        Visual::Group,
        &[icon],
    )?;
    let key = ui.key(("toolbar", format!("{glyph:?}")));
    let interact = match message {
        Some(message) => Interact::new().on_click(message),
        None => Interact::new(),
    };
    ui.interact(node, key, interact);
    Ok(node)
}

fn text(
    ui: &mut Ui<Message>,
    page: &Page,
    text: &str,
    size: f32,
    weight: u16,
) -> Result<NodeId, RenderError> {
    ui.scene().node(
        Style::default(),
        Visual::Text {
            text: text.to_owned(),
            style: page.theme.text(size, weight, page.theme.colors.text),
        },
        &[],
    )
}
