//! 「方案切换名单表单化管理」面板：统一表格式管理内置拼音/双拼/注音、形码与自定义方案，
//! 勾选加入 `enabled_schemes` 即进入快捷键切换名单，`favorite_schemes` 控制常用顺序与轮切排序。

use bamboo_slip::taffy::{AlignItems, FlexDirection, NodeId, Style};
use bamboo_slip::{Button, RenderError, SettingRow, Ui, Visual};
use yiime_platform::Scheme;

use crate::i18n::{tr, tr_args};
use crate::message::Message;
use crate::view::Page;
use crate::view::parts::branch::branch;

fn short_type_badge(id: &str, fallback: &str) -> String {
    let bare = id.strip_prefix("code:").unwrap_or(id);
    match bare {
        "yima_yi" => "形·42顶".to_owned(),
        "yima_yi_fixed3" => "形·3码定长".to_owned(),
        "yima" | "yima_v20" => "形·2码顶".to_owned(),
        "yima_easy" => "形·42顶".to_owned(),
        "yima_easy_fixed3" => "形·3码定长".to_owned(),
        "wubi86" | "wubi98" => "形·4码定长".to_owned(),
        _ => fallback.to_owned(),
    }
}

pub(super) fn scheme_favorites_branch(
    ui: &mut Ui<Message>,
    page: &Page,
) -> Result<bamboo_slip::Branch, RenderError> {
    let theme = &page.theme;
    let general = &page.settings.config.general;
    let kind_builtin_phonetic = tr("scheme_favorites.kind_builtin_phonetic");
    let kind_builtin_code = tr("scheme_favorites.kind_builtin_code");
    let kind_custom_code = tr("scheme_favorites.kind_custom_code");
    let kind_custom_sp = tr("scheme_favorites.kind_custom_shuangpin");
    let kind_custom_aux = tr("scheme_favorites.kind_custom_aux");

    let mut all_ids: Vec<(String, String, &str)> = Scheme::ALL
        .into_iter()
        .filter(|s| !matches!(s, Scheme::Off | Scheme::Custom))
        .map(|s| {
            (
                s.key().to_owned(),
                s.label().to_owned(),
                kind_builtin_phonetic,
            )
        })
        .collect();
    for e in &page.settings.library.code_schemes {
        let kind = if e.bundled {
            kind_builtin_code
        } else {
            kind_custom_code
        };
        all_ids.push((format!("code:{}", e.id), e.label.clone(), kind));
    }
    for e in &page.settings.library.shuangpin_schemes {
        if !all_ids.iter().any(|(id, ..)| id == &e.id) {
            all_ids.push((e.id.clone(), e.label.clone(), kind_custom_sp));
        }
    }
    for e in &page.settings.library.aux_schemes {
        if !all_ids.iter().any(|(id, ..)| id == &e.stem) {
            all_ids.push((e.stem.clone(), e.name.clone(), kind_custom_aux));
        }
    }

    // 表单排序：已加入切换顺序（favorite_schemes）的优先按顺序排在顶部，其次已启用，最后未启用。
    all_ids.sort_by_key(|(id, ..)| {
        if let Some(pos) = general.favorite_schemes.iter().position(|f| f == id) {
            (0usize, pos)
        } else if general.is_scheme_enabled(id) {
            (1usize, usize::MAX)
        } else {
            (2usize, usize::MAX)
        }
    });

    let all_id_keys: Vec<String> = all_ids.iter().map(|(id, ..)| id.clone()).collect();
    let enabled_order: Vec<String> = if general.favorite_schemes.is_empty() {
        all_ids
            .iter()
            .filter(|(id, ..)| general.is_scheme_enabled(id))
            .map(|(id, ..)| id.clone())
            .collect()
    } else {
        general.favorite_schemes.clone()
    };
    let enabled_count = all_ids
        .iter()
        .filter(|(id, ..)| general.is_scheme_enabled(id))
        .count();
    let fav_count = general.favorite_schemes.len();
    let head_title = if fav_count > 0 {
        tr_args("scheme_favorites.header_count", &[("count", &fav_count)])
    } else {
        tr("scheme_favorites.header_default").to_owned()
    };
    let head = SettingRow::new(&head_title).build(ui, theme)?;
    branch(ui, page, "scheme-favorites", head, |ui| {
        let mut mgr_rows = Vec::with_capacity(all_ids.len() + 1);
        let hdr_right = ui.scene().node(
            Style::default(),
            Visual::Text {
                text: tr("scheme_favorites.col_actions").to_owned(),
                style: theme.text(theme.small, 600, theme.colors.secondary),
            },
            &[],
        )?;
        mgr_rows.push(
            SettingRow::new(tr("scheme_favorites.col_scheme"))
                .detail(tr("scheme_favorites.table_hint"))
                .control(hdr_right)
                .build(ui, theme)?,
        );

        for (id, label, kind) in &all_ids {
            let enabled = general.is_scheme_enabled(id);
            let favorite = general.is_scheme_favorite(id);
            let role = if !enabled {
                tr("scheme_favorites.role_disabled")
            } else if favorite {
                tr("scheme_favorites.role_favorite")
            } else {
                tr("scheme_favorites.role_auxiliary")
            };
            let badge = short_type_badge(id, kind);
            let order_pos = enabled_order.iter().position(|x| x == id);
            let detail = match order_pos {
                Some(idx) if enabled && favorite => {
                    format!("#{} · {badge} · {role}", idx + 1)
                }
                _ => format!("{badge} · {role}"),
            };

            let mut next_enabled = if general.enabled_schemes.is_empty() {
                all_id_keys.clone()
            } else {
                general.enabled_schemes.clone()
            };
            if enabled {
                next_enabled.retain(|x| x != id);
            } else if !next_enabled.iter().any(|x| x == id) {
                next_enabled.push(id.clone());
            }
            let en_btn = Button::new(tr(if enabled {
                "scheme_favorites.btn_enabled"
            } else {
                "scheme_favorites.btn_enable"
            }))
            .disabled(enabled && enabled_count <= 1)
            .build(
                ui,
                theme,
                ("scheme-enable", id.clone()),
                Message::SetList("general", "enabled_schemes", next_enabled),
            )?;

            let mut next_fav = general.favorite_schemes.clone();
            if favorite {
                next_fav.retain(|x| x != id);
            } else {
                next_fav.push(id.clone());
            }
            let fav_btn = Button::new(tr(if favorite {
                "scheme_favorites.btn_favorited"
            } else {
                "scheme_favorites.btn_favorite"
            }))
            .disabled(!enabled)
            .build(
                ui,
                theme,
                ("scheme-fav", id.clone()),
                Message::SetList("general", "favorite_schemes", next_fav),
            )?;

            let can_up = enabled && order_pos.is_some_and(|i| i > 0);
            let can_down = enabled && order_pos.is_some_and(|i| i + 1 < enabled_order.len());
            let mut up_list = enabled_order.clone();
            if let Some(i) = order_pos
                && i > 0
            {
                up_list.swap(i, i - 1);
            }
            let up_btn = Button::new("↑").disabled(!can_up).build(
                ui,
                theme,
                ("scheme-up", id.clone()),
                Message::SetList("general", "favorite_schemes", up_list),
            )?;
            let mut down_list = enabled_order.clone();
            if let Some(i) = order_pos
                && i + 1 < down_list.len()
            {
                down_list.swap(i, i + 1);
            }
            let down_btn = Button::new("↓").disabled(!can_down).build(
                ui,
                theme,
                ("scheme-down", id.clone()),
                Message::SetList("general", "favorite_schemes", down_list),
            )?;

            let controls = ui.scene().node(
                Style {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::CENTER,
                    gap: page.gap(6.0),
                    ..Style::default()
                },
                Visual::Group,
                &[en_btn, fav_btn, up_btn, down_btn],
            )?;
            mgr_rows.push(
                SettingRow::new(label)
                    .detail(&detail)
                    .control(controls)
                    .build(ui, theme)?,
            );
        }
        Ok::<Vec<NodeId>, RenderError>(mgr_rows)
    })
}
