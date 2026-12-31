//! 「外观」页可视化配色微调与实时 WCAG 对比度仪（`WBH.5`，纯 `bamboo-slip`，零 WebView）。

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{RenderError, SettingRow, Ui, group, section_title};
use yiime_render::{
    ThemeColorOverrides, WCAG_AA_CONTRAST, format_hex_color, glass_alpha_ok, theme_wcag_pairs,
};

use crate::i18n::{tr, tr_args};
use crate::message::Message;
use crate::view::Page;

pub(super) fn render(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let general = &page.settings.config.general;
    let active_id = general.theme_id();
    let preview_id = settings_preview_id(page, active_id);
    let active_theme = page
        .settings
        .theme(preview_id)
        .with_dark(page.settings.candidate_dark());

    let user_dir = yiime_platform::dirs::user_dir();
    let overrides = user_dir
        .as_deref()
        .map(|dir| load_overrides_cached(dir, preview_id))
        .unwrap_or_default();
    let effective = active_theme.with_color_overrides(&overrides);

    let [surface, highlight, accent, text] =
        effective.swatch_colors(page.settings.candidate_dark());
    let (contrast, gloss_contrast, hl_contrast) =
        theme_wcag_pairs(&effective, page.settings.candidate_dark());
    let contrast_label = if contrast >= WCAG_AA_CONTRAST {
        tr_args(
            "appearance.color_tweaks_contrast_ok",
            &[("ratio", &format!("{contrast:.1}"))],
        )
    } else {
        tr_args(
            "appearance.color_tweaks_contrast_warn",
            &[("ratio", &format!("{contrast:.1}"))],
        )
    };
    let glass_note = if glass_alpha_ok(surface) {
        format!("α={}", surface.a)
    } else {
        format!("α={} (>236)", surface.a)
    };
    let summary = format!(
        "surface {} ({glass_note}) · highlight {} · accent {} · text {} · WCAG text {contrast:.1}:1 / gloss {gloss_contrast:.1}:1 / hl {hl_contrast:.1}:1",
        format_hex_color(surface),
        format_hex_color(highlight),
        format_hex_color(accent),
        format_hex_color(text),
    );
    let meter = crate::view::cq::illustrations::contrast_meter(ui, page, contrast)?;
    let row = SettingRow::new(&contrast_label)
        .info(&summary)
        .detail(tr("appearance.color_tweaks_info"))
        .build(ui, theme)?;

    Ok(vec![
        section_title(ui, theme, tr("appearance.color_tweaks_section"))?,
        group(ui, theme, &[meter, row])?,
    ])
}

fn settings_preview_id<'a>(page: &'a Page, active_id: &'a str) -> &'a str {
    page.settings
        .theme_preview_id
        .as_deref()
        .unwrap_or(active_id)
}

fn load_overrides_cached(user_dir: &std::path::Path, theme_id: &str) -> ThemeColorOverrides {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::time::SystemTime;
    type CacheKey = (std::path::PathBuf, String);
    type CacheVal = (Option<(Option<SystemTime>, u64)>, ThemeColorOverrides);
    thread_local! {
        static CACHE: RefCell<HashMap<CacheKey, CacheVal>> = RefCell::new(HashMap::new());
    }
    let path = ThemeColorOverrides::file_path(user_dir, theme_id);
    let stamp = std::fs::metadata(&path)
        .ok()
        .map(|m| (m.modified().ok(), m.len()));
    CACHE.with(|cache| {
        let mut map = cache.borrow_mut();
        let key = (user_dir.to_path_buf(), theme_id.to_owned());
        if let Some((old_stamp, val)) = map.get(&key)
            && *old_stamp == stamp
        {
            return val.clone();
        }
        let val = ThemeColorOverrides::load_for_theme(user_dir, theme_id);
        map.insert(key, (stamp, val.clone()));
        val
    })
}
