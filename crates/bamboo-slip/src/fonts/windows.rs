//! Windows 的字体文件清单：Segoe UI、微软雅黑、Yu Gothic、宋体扩展字、Segoe UI Symbol 与 Segoe UI Emoji（COLRv0）。

use std::path::PathBuf;

fn fonts_dir() -> PathBuf {
    std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
        .join("Fonts")
}

pub(super) fn ui_fonts() -> Vec<PathBuf> {
    vec![
        fonts_dir().join("segoeui.ttf"),
        fonts_dir().join("arial.ttf"),
    ]
}

/// Segoe UI 的其余字重（样式里要别的字重时用）：细、半细、半粗、粗、特粗各一个文件。
pub(super) fn ui_weight_fonts() -> Vec<PathBuf> {
    let dir = fonts_dir();
    [
        "segoeuil.ttf",
        "segoeuisl.ttf",
        "seguisb.ttf",
        "segoeuib.ttf",
        "seguibl.ttf",
    ]
    .into_iter()
    .map(|file| dir.join(file))
    .collect()
}

/// 按当前 UI/输入法 locale 只在冷启加载主语种字体与符号字体（WW.2 懒加载），
/// 避免打开设置窗口瞬间 mmap 全部繁/日/韩/扩展区大字体文件。
pub(super) fn script_fonts_for_locale(locale: &str) -> Vec<PathBuf> {
    let dir = fonts_dir();
    let tag = locale.to_ascii_lowercase();
    let primary: &[&str] = if tag.starts_with("zh-tw")
        || tag.starts_with("zh-hk")
        || tag.starts_with("zh-mo")
        || tag.starts_with("zh-hant")
    {
        &["msjh.ttc", "msjhbd.ttc", "msjhl.ttc"]
    } else if tag.starts_with("ja") {
        &["YuGothR.ttc", "yugothm.ttc", "YuGothB.ttc", "YuGothL.ttc"]
    } else if tag.starts_with("ko") {
        &["malgun.ttf", "malgunbd.ttf", "malgunsl.ttf"]
    } else {
        &["msyh.ttc", "msyhbd.ttc", "msyhl.ttc"]
    };
    let mut fonts: Vec<PathBuf> = primary.iter().map(|file| dir.join(file)).collect();
    // ➤ 这类装饰符号雅黑与 Segoe UI 都没有，不加它就画成方块（#856）
    fonts.push(dir.join("seguisym.ttf"));
    fonts
}

/// 其余语种与超大生僻字扩展库：切换 locale 或显式请求回退时按需加载。
#[allow(dead_code)]
pub(super) fn deferred_script_fonts(locale: &str) -> Vec<PathBuf> {
    let dir = fonts_dir();
    let primary = script_fonts_for_locale(locale);
    let mut fonts: Vec<PathBuf> = [
        "msyh.ttc",
        "msyhbd.ttc",
        "msyhl.ttc",
        "msjh.ttc",
        "msjhbd.ttc",
        "msjhl.ttc",
        "YuGothR.ttc",
        "yugothm.ttc",
        "YuGothB.ttc",
        "YuGothL.ttc",
        "malgun.ttf",
        "malgunbd.ttf",
        "malgunsl.ttf",
        "simsunb.ttf",
        "SimsunExtG.ttf",
    ]
    .into_iter()
    .map(|file| dir.join(file))
    .filter(|path| !primary.contains(path))
    .collect();
    fonts.shrink_to_fit();
    fonts
}

pub(super) fn emoji_fonts() -> Vec<PathBuf> {
    vec![fonts_dir().join("seguiemj.ttf")]
}
