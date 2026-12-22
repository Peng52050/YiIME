//! 「方案启用与常用目录」折叠面板：统一展示内置拼音/双拼/注音、形码与自定义双拼，支持启用/停用与常用/辅助分层。

use bamboo_slip::taffy::{FlexDirection, NodeId, Style};
use bamboo_slip::{Button, RenderError, SettingRow, Ui, Visual};
use yiime_platform::Scheme;

use crate::i18n::{tr, tr_args};
use crate::message::Message;
use crate::view::Page;
use crate::view::parts::branch::branch;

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
    let all_id_keys: Vec<String> = all_ids.iter().map(|(id, ..)| id.clone()).collect();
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
        let mut mgr_rows = Vec::new();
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
            let detail = format!("{kind} · {role}");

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

            let pair = ui.scene().node(
                Style {
                    flex_direction: FlexDirection::Row,
                    gap: page.gap(8.0),
                    ..Style::default()
                },
                Visual::Group,
                &[en_btn, fav_btn],
            )?;
            mgr_rows.push(
                SettingRow::new(label)
                    .detail(&detail)
                    .control(pair)
                    .build(ui, theme)?,
            );
        }
        Ok::<Vec<NodeId>, RenderError>(mgr_rows)
    })
}
