//! `04/05`「管理方案 → 类型与标签」双栏工作台（`WBY.2` / `WBY.3`）。
//!
//! 左栏：导入方案 + 搜索（名称/类型/标签/ID）+ 五分类筛选（`全部 | 音码 | 形码 | 混输 | 辅码`）+ 能力徽章与 `[编辑标签]`。
//! 右栏：`<方案名> 类型与标签` + `恢复自动` + `方案类型` + `显示标签` + `个人标签` + `切换时显示类型`
//!       + 动态当前生效子模式预览（例如奕码四二顶时仅展示 `奕码  形·42顶`，三码定长时仅展示 `奕码  形·三顶定`）
//!       + `待确认` 准入门禁（未确认或未过校验的自定义方案严禁进入可切换轮切环）。

use bamboo_slip::taffy::{
    AlignItems, Dimension, FlexDirection, FlexWrap, JustifyContent, LengthPercentage, NodeId, Rect,
    Size, Style,
};
use bamboo_slip::{
    BoxPaint, Button, Fill, RenderError, Segmented, SettingRow, TextField, Ui, Visual, group,
    paragraph, section_title,
};
use yiime_core::CodeInputMode;
use yiime_platform::{Scheme, SchemeTypeOverride, SchemeUserMeta};

use super::overview::active_code_mode_badge;
use crate::i18n::{tr, tr_args};
use crate::message::{FieldId, Message, SchemeFilterTab};
use crate::view::Page;
use crate::view::parts::actions::with_notice;
use crate::view::parts::controls::{pick, switch};

struct SchemeRowItem {
    id: String,
    name: String,
    auto_category: SchemeFilterTab,
    effective_category: SchemeFilterTab,
    list_badge: String,
    active_preview_badge: String,
    is_custom: bool,
    is_code: bool,
    needs_confirm: bool,
    tags: Vec<String>,
}

fn category_label(cat: SchemeFilterTab) -> &'static str {
    match cat {
        SchemeFilterTab::All => tr("input.filter_all"),
        SchemeFilterTab::Phonetic => tr("input.filter_phonetic"),
        SchemeFilterTab::Shape => tr("input.filter_shape"),
        SchemeFilterTab::Mixed => tr("input.filter_mixed"),
        SchemeFilterTab::Aux => tr("input.filter_aux"),
    }
}

fn effective_cat(auto_cat: SchemeFilterTab, meta: Option<&SchemeUserMeta>) -> SchemeFilterTab {
    let explicit = meta.map(|m| m.type_override).unwrap_or_default();
    let resolved = if explicit.is_explicit() {
        explicit
    } else if let Some(tags) = meta.map(|m| m.personal_tags.as_slice())
        && let Some(inferred) = SchemeTypeOverride::infer_from_tags(tags)
    {
        inferred
    } else {
        SchemeTypeOverride::Auto
    };
    match resolved {
        SchemeTypeOverride::Auto => auto_cat,
        SchemeTypeOverride::Phonetic => SchemeFilterTab::Phonetic,
        SchemeTypeOverride::Shape => SchemeFilterTab::Shape,
        SchemeTypeOverride::Mixed => SchemeFilterTab::Mixed,
        SchemeTypeOverride::Aux => SchemeFilterTab::Aux,
    }
}

fn list_code_badge(id: &str, mode: CodeInputMode) -> String {
    if mode != CodeInputMode::Auto {
        return active_code_mode_badge(id, mode).to_owned();
    }
    match id {
        "yima_yi" => "形·42顶".to_owned(),
        "yima_yi_fixed3" => "形·3码定长".to_owned(),
        "yima" | "yima_v20" => "形·2码顶".to_owned(),
        "yima_easy" => "形·42顶".to_owned(),
        "yima_easy_fixed3" => "形·3码定长".to_owned(),
        "wubi86" | "wubi98" => "形·4码定长".to_owned(),
        _ => active_code_mode_badge(id, mode).to_owned(),
    }
}

fn collect_items(page: &Page) -> Vec<SchemeRowItem> {
    let config = &page.settings.config;
    let mut items = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for s in Scheme::ALL {
        if matches!(s, Scheme::Off | Scheme::Custom) {
            continue;
        }
        let id = s.key().to_owned();
        if !seen.insert(id.clone()) {
            continue;
        }
        let meta = config.scheme_meta.get(&id);
        let badge = meta
            .map(|m| m.display_label.trim())
            .filter(|s| !s.is_empty())
            .map_or_else(|| "音码".to_owned(), str::to_owned);
        items.push(SchemeRowItem {
            id,
            name: s.label().to_owned(),
            auto_category: SchemeFilterTab::Phonetic,
            effective_category: effective_cat(SchemeFilterTab::Phonetic, meta),
            list_badge: badge.clone(),
            active_preview_badge: badge,
            is_custom: false,
            is_code: false,
            needs_confirm: meta.is_some_and(|m| m.needs_confirm),
            tags: meta.map(|m| m.personal_tags.clone()).unwrap_or_default(),
        });
    }

    for entry in &page.settings.library.code_schemes {
        let id = entry.id.clone();
        if !seen.insert(id.clone()) {
            continue;
        }
        let rules = config.code_rules(&id);
        let resolved = entry.clone().with_rules(rules);
        let meta = config.scheme_meta.get(&id);
        let default_list = list_code_badge(&id, resolved.input_mode);
        let default_active = active_code_mode_badge(&id, resolved.input_mode).to_owned();
        let display_override = meta
            .map(|m| m.display_label.trim())
            .filter(|s| !s.is_empty());
        let list_badge = display_override.map_or(default_list, str::to_owned);
        let active_preview_badge = display_override.map_or(default_active, str::to_owned);
        items.push(SchemeRowItem {
            id,
            name: entry.label.clone(),
            auto_category: SchemeFilterTab::Shape,
            effective_category: effective_cat(SchemeFilterTab::Shape, meta),
            list_badge,
            active_preview_badge,
            is_custom: !entry.bundled,
            is_code: true,
            needs_confirm: meta.is_some_and(|m| m.needs_confirm),
            tags: meta.map(|m| m.personal_tags.clone()).unwrap_or_default(),
        });
    }

    for entry in &page.settings.library.shuangpin_schemes {
        let id = entry.id.clone();
        if !seen.insert(id.clone()) {
            continue;
        }
        let meta = config.scheme_meta.get(&id);
        let badge = meta
            .map(|m| m.display_label.trim())
            .filter(|s| !s.is_empty())
            .map_or_else(|| "音·双拼".to_owned(), str::to_owned);
        items.push(SchemeRowItem {
            id,
            name: entry.label.clone(),
            auto_category: SchemeFilterTab::Phonetic,
            effective_category: effective_cat(SchemeFilterTab::Phonetic, meta),
            list_badge: badge.clone(),
            active_preview_badge: badge,
            is_custom: true,
            is_code: false,
            needs_confirm: meta.is_some_and(|m| m.needs_confirm),
            tags: meta.map(|m| m.personal_tags.clone()).unwrap_or_default(),
        });
    }

    for entry in &page.settings.library.aux_schemes {
        let id = entry.stem.clone();
        if !seen.insert(id.clone()) {
            continue;
        }
        let meta = config.scheme_meta.get(&id);
        let badge = meta
            .map(|m| m.display_label.trim())
            .filter(|s| !s.is_empty())
            .map_or_else(|| "辅·音形辅码".to_owned(), str::to_owned);
        items.push(SchemeRowItem {
            id,
            name: entry.name.clone(),
            auto_category: SchemeFilterTab::Aux,
            effective_category: effective_cat(SchemeFilterTab::Aux, meta),
            list_badge: badge.clone(),
            active_preview_badge: badge,
            is_custom: true,
            is_code: false,
            needs_confirm: meta.is_some_and(|m| m.needs_confirm),
            tags: meta.map(|m| m.personal_tags.clone()).unwrap_or_default(),
        });
    }

    items
}

pub(super) fn render(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let items = collect_items(page);
    let query = page
        .settings
        .fields
        .get(&FieldId::SchemeSearch)
        .map(|e| e.text().trim().to_ascii_lowercase())
        .unwrap_or_default();
    let filter = page.settings.scheme_filter;

    let filtered: Vec<&SchemeRowItem> = items
        .iter()
        .filter(|it| {
            let tab_ok = match filter {
                SchemeFilterTab::All => true,
                other => it.effective_category == other,
            };
            if !tab_ok {
                return false;
            }
            if query.is_empty() {
                return true;
            }
            it.id.to_ascii_lowercase().contains(&query)
                || it.name.to_ascii_lowercase().contains(&query)
                || it.list_badge.to_ascii_lowercase().contains(&query)
                || category_label(it.effective_category)
                    .to_ascii_lowercase()
                    .contains(&query)
                || it
                    .tags
                    .iter()
                    .any(|t| t.to_ascii_lowercase().contains(&query))
        })
        .collect();

    let selected_item = items
        .iter()
        .find(|it| it.id == page.settings.selected_scheme_id)
        .or_else(|| filtered.first().copied())
        .or_else(|| items.first());

    let left_pane = render_left_pane(ui, page, &filtered, selected_item.map(|i| i.id.as_str()))?;
    let right_pane = render_right_pane(ui, page, selected_item)?;

    let stacked = page.content_width < page.px(880.0);
    let board = if stacked {
        ui.scene().node(
            Style {
                flex_direction: FlexDirection::Column,
                gap: page.gap(16.0),
                size: Size {
                    width: Dimension::percent(1.0),
                    height: Dimension::auto(),
                },
                ..Style::default()
            },
            Visual::Group,
            &[left_pane, right_pane],
        )?
    } else {
        let left_wrap = ui.scene().node(
            Style {
                flex_grow: 1.06,
                flex_basis: Dimension::length(0.0),
                min_size: Size {
                    width: bamboo_slip::taffy::LengthPercentageAuto::length(0.0),
                    height: bamboo_slip::taffy::LengthPercentageAuto::auto(),
                },
                flex_direction: FlexDirection::Column,
                gap: page.gap(10.0),
                ..Style::default()
            },
            Visual::Group,
            &[left_pane],
        )?;
        let right_wrap = ui.scene().node(
            Style {
                flex_grow: 1.0,
                flex_basis: Dimension::length(0.0),
                min_size: Size {
                    width: bamboo_slip::taffy::LengthPercentageAuto::length(0.0),
                    height: bamboo_slip::taffy::LengthPercentageAuto::auto(),
                },
                flex_direction: FlexDirection::Column,
                gap: page.gap(10.0),
                ..Style::default()
            },
            Visual::Group,
            &[right_pane],
        )?;
        ui.scene().node(
            Style {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::FLEX_START,
                gap: page.gap(18.0),
                size: Size {
                    width: Dimension::percent(1.0),
                    height: Dimension::auto(),
                },
                ..Style::default()
            },
            Visual::Group,
            &[left_wrap, right_wrap],
        )?
    };

    Ok(vec![
        section_title(ui, theme, tr("input.workbench_title"))?,
        board,
    ])
}

fn render_left_pane(
    ui: &mut Ui<Message>,
    page: &Page,
    filtered: &[&SchemeRowItem],
    selected_id: Option<&str>,
) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let import_btn = Button::new(tr("input.workbench_import")).build(
        ui,
        theme,
        "workbench-import-scheme",
        Message::OpenSchemesDir,
    )?;
    let head = SettingRow::new(tr("input.workbench_left_title"))
        .control(import_btn)
        .build(ui, theme)?;

    let mut rows = vec![head];
    if let Some(search_edit) = page.settings.fields.get(&FieldId::SchemeSearch) {
        let search_input = TextField::new(search_edit)
            .raw_keys()
            .placeholder(tr("input.workbench_search_ph"))
            .width(260.0)
            .build(
                ui,
                theme,
                "workbench-scheme-search",
                |e| Message::Edit(FieldId::SchemeSearch, e),
                None,
                None,
            )?;
        rows.push(
            SettingRow::new(tr("input.workbench_search_label"))
                .control(search_input)
                .build(ui, theme)?,
        );
    }

    let tab_labels = SchemeFilterTab::ALL.map(SchemeFilterTab::label);
    let tab_idx = SchemeFilterTab::ALL
        .iter()
        .position(|t| *t == page.settings.scheme_filter)
        .unwrap_or(0);
    let filter_seg =
        Segmented::new(&tab_labels, tab_idx).build(ui, theme, "workbench-filter-tabs", |idx| {
            Message::SchemeFilter(SchemeFilterTab::ALL[idx])
        })?;
    rows.push(filter_seg);

    if filtered.is_empty() {
        rows.push(paragraph(
            ui,
            theme,
            tr("input.workbench_empty"),
            Some(theme.colors.secondary),
        )?);
    } else {
        let all_switch_keys: Vec<String> = page
            .settings
            .library
            .code_schemes
            .iter()
            .map(|e| format!("code:{}", e.id))
            .chain(
                Scheme::ALL
                    .into_iter()
                    .filter(|s| !matches!(s, Scheme::Off | Scheme::Custom))
                    .map(|s| s.key().to_owned()),
            )
            .collect();
        for item in filtered {
            let is_selected = selected_id == Some(item.id.as_str());
            let switch_key = if item.is_code {
                format!("code:{}", item.id)
            } else {
                item.id.clone()
            };
            let in_switch_list = page.settings.config.general.is_scheme_enabled(&switch_key)
                || page.settings.config.general.is_scheme_enabled(&item.id);
            let mut next_enabled = if page.settings.config.general.enabled_schemes.is_empty() {
                all_switch_keys.clone()
            } else {
                page.settings.config.general.enabled_schemes.clone()
            };
            if in_switch_list {
                next_enabled.retain(|x| x != &switch_key && x != &item.id);
            } else {
                next_enabled.push(switch_key.clone());
            }
            let enabled_count = page.settings.config.general.enabled_schemes.len();
            let toggle_list_btn = Button::new(tr(if in_switch_list {
                "scheme_favorites.btn_enabled"
            } else {
                "scheme_favorites.btn_enable"
            }))
            .disabled(
                in_switch_list
                    && !page.settings.config.general.enabled_schemes.is_empty()
                    && enabled_count <= 1,
            )
            .build(
                ui,
                theme,
                ("workbench-switch-list", item.id.clone()),
                Message::SetList("general", "enabled_schemes", next_enabled),
            )?;
            let mut detail = format!("[{}] · {}", item.list_badge, item.id);
            if !item.tags.is_empty() {
                detail.push_str(&format!(" · {}", item.tags.join(" / ")));
            }
            if item.needs_confirm {
                detail.push_str(&format!(" · {}", tr("input.badge_needs_confirm")));
            }
            let badge_label_node = ui.scene().node(
                Style::default(),
                Visual::Text {
                    text: if item.needs_confirm {
                        tr("input.badge_needs_confirm").to_owned()
                    } else {
                        item.list_badge.clone()
                    },
                    style: theme.text(theme.small, 500, theme.colors.chip_text),
                },
                &[],
            )?;
            let badge_chip = ui.scene().node(
                Style {
                    padding: Rect {
                        left: LengthPercentage::length(page.px(6.0)),
                        right: LengthPercentage::length(page.px(6.0)),
                        top: LengthPercentage::length(page.px(2.0)),
                        bottom: LengthPercentage::length(page.px(2.0)),
                    },
                    ..Style::default()
                },
                Visual::Box(BoxPaint {
                    fill: Some(Fill::Solid(if item.needs_confirm {
                        theme.colors.pressed
                    } else {
                        theme.colors.chip
                    })),
                    border: None,
                    radius: page.px(5.0),
                }),
                &[badge_label_node],
            )?;
            let btn_label = if item.is_custom || is_selected {
                tr("input.workbench_edit_tags")
            } else {
                tr("input.workbench_inspect")
            };
            let edit_btn = Button::new(btn_label).build(
                ui,
                theme,
                ("workbench-select", item.id.clone()),
                Message::SelectSchemeMeta(item.id.clone()),
            )?;
            let use_btn = Button::new(tr("input.custom_use"))
                .disabled(item.needs_confirm)
                .build(
                    ui,
                    theme,
                    ("workbench-activate", item.id.clone()),
                    Message::ActivateCustomScheme {
                        id: item.id.clone(),
                        is_code: item.is_code,
                    },
                )?;
            let right_ctrls = ui.scene().node(
                Style {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    align_items: AlignItems::CENTER,
                    justify_content: JustifyContent::FLEX_END,
                    gap: page.gap(6.0),
                    ..Style::default()
                },
                Visual::Group,
                &[badge_chip, toggle_list_btn, edit_btn, use_btn],
            )?;
            let title = if is_selected {
                format!("▸ {}", item.name)
            } else {
                item.name.clone()
            };
            rows.push(
                SettingRow::new(&title)
                    .detail(&detail)
                    .control(right_ctrls)
                    .build(ui, theme)?,
            );
        }
    }
    group(ui, theme, &rows)
}

fn render_right_pane(
    ui: &mut Ui<Message>,
    page: &Page,
    selected: Option<&SchemeRowItem>,
) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let Some(item) = selected else {
        let empty = paragraph(
            ui,
            theme,
            tr("input.workbench_empty"),
            Some(theme.colors.secondary),
        )?;
        return group(ui, theme, &[empty]);
    };
    let meta = page
        .settings
        .config
        .scheme_meta
        .get(&item.id)
        .cloned()
        .unwrap_or_default();
    let title = tr_args("input.workbench_right_title", &[("name", &item.name)]);
    let reset_btn = Button::new(tr("input.workbench_reset_auto")).build(
        ui,
        theme,
        ("workbench-reset", item.id.clone()),
        Message::ResetSchemeMeta(item.id.clone()),
    )?;
    let mut rows = vec![with_notice(
        ui,
        page,
        SettingRow::new(&title)
            .detail(&tr_args("input.workbench_id_line", &[("id", &item.id)]))
            .control(reset_btn),
        "scheme_meta",
    )?];

    // 澄青 HTML 目标截图 1：灰底圆角实时预览舞台 + 深海青胶囊对照
    let stage_row = if meta.show_type_on_switch {
        crate::view::cq::toast_pill(ui, page, &item.name, &item.active_preview_badge)?
    } else {
        crate::view::cq::toast_pill(ui, page, &item.name, "")?
    };
    let preview_stage = crate::view::cq::stage_box(ui, page, &[stage_row])?;
    rows.push(
        SettingRow::new(tr("input.workbench_preview_label"))
            .info(tr("input.workbench_preview_info"))
            .below(preview_stage)
            .build(ui, theme)?,
    );

    // 方案类型覆盖
    let auto_type_text = format!(
        "{} · {}",
        tr("input.type_auto"),
        category_label(item.auto_category)
    );
    let type_labels = [
        auto_type_text.as_str(),
        tr("input.filter_phonetic"),
        tr("input.filter_shape"),
        tr("input.filter_mixed"),
        tr("input.filter_aux"),
    ];
    let type_idx = SchemeTypeOverride::ALL
        .iter()
        .position(|t| *t == meta.type_override)
        .unwrap_or(0);
    let item_id_for_type = item.id.clone();
    let type_ctrl = pick(
        ui,
        page,
        "workbench-type-override",
        (&type_labels, type_idx),
        false,
        move |idx| Message::SetSchemeMetaType {
            id: item_id_for_type.clone(),
            value: SchemeTypeOverride::ALL[idx].key(),
        },
    )?;
    let type_label = if item.is_custom && !meta.type_override.is_explicit() {
        format!("{} *（必填）", tr("input.workbench_type_label"))
    } else {
        tr("input.workbench_type_label").to_owned()
    };
    let type_info = if item.is_custom {
        format!(
            "{}｜自定义方案确认前必选 4 类之一；填写标签也可自动预选归类",
            tr("input.workbench_type_info")
        )
    } else {
        tr("input.workbench_type_info").to_owned()
    };
    rows.push(
        SettingRow::new(&type_label)
            .info(&type_info)
            .control(type_ctrl)
            .build(ui, theme)?,
    );

    // 显示标签（不改底层编码规则）
    if let Some(label_edit) = page.settings.fields.get(&FieldId::SchemeDisplayLabel) {
        let field = TextField::new(label_edit)
            .placeholder(&item.active_preview_badge)
            .width(220.0)
            .build(
                ui,
                theme,
                "workbench-display-label",
                |e| Message::Edit(FieldId::SchemeDisplayLabel, e),
                Some(Message::Commit(FieldId::SchemeDisplayLabel)),
                Some(Message::Cancel(FieldId::SchemeDisplayLabel)),
            )?;
        rows.push(
            SettingRow::new(tr("input.workbench_display_label"))
                .info(tr("input.workbench_display_info"))
                .control(field)
                .build(ui, theme)?,
        );
    }

    // 个人标签（仅用于搜索与分组）
    if let Some(tag_edit) = page.settings.fields.get(&FieldId::SchemePersonalTags) {
        let field = TextField::new(tag_edit)
            .placeholder(tr("input.workbench_tags_ph"))
            .width(220.0)
            .build(
                ui,
                theme,
                "workbench-personal-tags",
                |e| Message::Edit(FieldId::SchemePersonalTags, e),
                Some(Message::Commit(FieldId::SchemePersonalTags)),
                Some(Message::Cancel(FieldId::SchemePersonalTags)),
            )?;
        rows.push(
            SettingRow::new(tr("input.workbench_tags_label"))
                .info(tr("input.workbench_tags_info"))
                .control(field)
                .build(ui, theme)?,
        );
    }

    // 切换时显示类型
    let show_type_sw = switch(page, meta.show_type_on_switch).build(
        ui,
        theme,
        "workbench-show-type",
        Message::SetSchemeMetaShowType {
            id: item.id.clone(),
            value: !meta.show_type_on_switch,
        },
    )?;
    rows.push(
        SettingRow::new(tr("input.workbench_show_type"))
            .control(show_type_sw)
            .build(ui, theme)?,
    );

    // 准入门禁：`待确认` 阻断态
    if item.needs_confirm {
        let confirm_btn = Button::new(tr("input.workbench_confirm_btn"))
            .primary()
            .build(
                ui,
                theme,
                ("workbench-confirm", item.id.clone()),
                Message::ConfirmSchemeMeta(item.id.clone()),
            )?;
        rows.push(
            SettingRow::new(tr("input.badge_needs_confirm"))
                .detail(tr("input.workbench_confirm_info"))
                .control(confirm_btn)
                .build(ui, theme)?,
        );
    }

    // WCL.6: 键位提示统一集中入口（含大小、透明度展开项与自定义键位图格式规范提示）
    let kh = super::fixed_shape::key_hint(ui, page)?;
    rows.push(crate::view::parts::branch::nested(ui, page, vec![kh])?);
    rows.push(
        SettingRow::new("key_hint.json / .toml / .svg / .png / .webp")
            .info("JSON/TOML <= 512KB (key SVG <= 16KB), PNG/WebP <= 2MB; no <script>/external URL")
            .build(ui, theme)?,
    );

    rows.push(crate::view::cq::ui::cq_tip_banner(
        ui,
        page,
        tr("input.workbench_safe_notice"),
        false,
    )?);

    group(ui, theme, &rows)
}
