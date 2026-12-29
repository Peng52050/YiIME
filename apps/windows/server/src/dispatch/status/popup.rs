//! `WBY.4` / `WBY.5`: 独立 `TransientPopup`（`ModePopup v2`）瞬态弹窗视图契约。
//!
//! 彻底脱离 `UiCommand::StatusShow` 寄生耦合：
//! - 豁免点击托盘导致的 `ime_active = false` 焦点误判；
//! - 关闭悬浮状态条、隐藏托盘图标时仍可正常显示与无副作用预览；
//! - 同一操作同时切换语言与方案时合并为单条胶囊（如 `[中] 奕码  形·42顶`）；
//! - 切换失败时诚实展示失败原因与实际保留的原方案，绝不弹虚假成功图标。

pub use yiime_platform::{PopupIconStyle, ToastPosition};

/// 瞬态弹窗内容载荷。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransientPopupKind {
    /// 0.8 秒中/英文图标提示。
    ModeIcon {
        english: bool,
        style: PopupIconStyle,
    },
    /// 1.8 秒方案名称与类型胶囊（含诚实失败提示）。
    SchemePill {
        scheme_name: String,
        type_tag: Option<String>,
        failed: bool,
        retained_scheme: Option<String>,
        reason: Option<String>,
    },
    /// 语言与方案同时变化时的合并单胶囊（如 `[中] 奕码  形·42顶`）。
    MergedPill {
        lang_badge: String,
        english: bool,
        scheme_name: String,
        type_tag: Option<String>,
    },
}

/// 交给 UI 线程独立渲染的瞬态弹窗描述。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransientPopupView {
    pub kind: TransientPopupKind,
    /// 显示总时长（毫秒）；图标默认 800ms，方案胶囊默认 1800ms。
    pub duration_ms: u32,
    pub position: ToastPosition,
    /// 开启后取消淡出动画，满时长直接隐藏。
    pub reduce_motion: bool,
    /// 可选输入光标屏幕物理坐标（`ToastPosition::Caret` 时优先使用）。
    pub anchor: Option<(i32, i32)>,
    pub dark: bool,
    /// 可选主题强调色（RGB），供 `PopupIconStyle::ThemeTint` 与胶囊描边使用。
    pub accent_rgb: Option<(u8, u8, u8)>,
}

impl TransientPopupView {
    pub const DEFAULT_ICON_DURATION_MS: u32 = yiime_platform::DEFAULT_ICON_DURATION_MS;
    pub const DEFAULT_SCHEME_DURATION_MS: u32 = yiime_platform::DEFAULT_SCHEME_DURATION_MS;

    /// 由配置构造图标提示弹窗（支持真实切换与无副作用预览）。
    pub fn mode_icon(
        english: bool,
        cfg: &yiime_platform::TransientPopupConfig,
        anchor: Option<(i32, i32)>,
        dark: bool,
    ) -> Self {
        Self {
            kind: TransientPopupKind::ModeIcon {
                english,
                style: cfg.icon_style,
            },
            duration_ms: cfg.clamped_icon_duration_ms(),
            position: cfg.toast_position,
            reduce_motion: cfg.reduce_motion,
            anchor,
            dark,
            accent_rgb: None,
        }
    }

    /// 由配置构造方案切换成功胶囊（支持无副作用预览）。
    pub fn scheme_pill(
        scheme_name: impl Into<String>,
        type_tag: Option<String>,
        cfg: &yiime_platform::TransientPopupConfig,
        anchor: Option<(i32, i32)>,
        dark: bool,
    ) -> Self {
        Self {
            kind: TransientPopupKind::SchemePill {
                scheme_name: scheme_name.into(),
                type_tag,
                failed: false,
                retained_scheme: None,
                reason: None,
            },
            duration_ms: cfg.clamped_scheme_duration_ms(),
            position: cfg.toast_position,
            reduce_motion: cfg.reduce_motion,
            anchor,
            dark,
            accent_rgb: None,
        }
    }

    /// 由配置构造诚实失败提示胶囊：明确展示保留的原方案与真实错误原因。
    pub fn scheme_failure(
        retained_scheme: impl Into<String>,
        reason: impl Into<String>,
        cfg: &yiime_platform::TransientPopupConfig,
        anchor: Option<(i32, i32)>,
        dark: bool,
    ) -> Self {
        let retained = retained_scheme.into();
        let reason_str = reason.into();
        Self {
            kind: TransientPopupKind::SchemePill {
                scheme_name: retained.clone(),
                type_tag: None,
                failed: true,
                retained_scheme: Some(retained),
                reason: (!reason_str.trim().is_empty()).then_some(reason_str),
            },
            duration_ms: cfg.clamped_scheme_duration_ms(),
            position: cfg.toast_position,
            reduce_motion: cfg.reduce_motion,
            anchor,
            dark,
            accent_rgb: None,
        }
    }

    /// 语言与方案同一次操作同时变化时的合并单胶囊（`[中] 奕码  形·42顶`）。
    pub fn merged_pill(
        lang_badge: impl Into<String>,
        english: bool,
        scheme_name: impl Into<String>,
        type_tag: Option<String>,
        cfg: &yiime_platform::TransientPopupConfig,
        anchor: Option<(i32, i32)>,
        dark: bool,
    ) -> Self {
        Self {
            kind: TransientPopupKind::MergedPill {
                lang_badge: lang_badge.into(),
                english,
                scheme_name: scheme_name.into(),
                type_tag,
            },
            duration_ms: cfg.clamped_scheme_duration_ms(),
            position: cfg.toast_position,
            reduce_motion: cfg.reduce_motion,
            anchor,
            dark,
            accent_rgb: None,
        }
    }

    /// 生成单行显示文案，供渲染器与单元测试共用。
    pub fn pill_text(&self) -> (Option<&str>, String, Option<&str>) {
        match &self.kind {
            TransientPopupKind::ModeIcon { english, .. } => {
                (None, if *english { "EN" } else { "中" }.to_owned(), None)
            }
            TransientPopupKind::SchemePill {
                scheme_name,
                type_tag,
                failed,
                retained_scheme,
                reason,
            } => {
                if *failed {
                    let retained = retained_scheme
                        .as_deref()
                        .filter(|s| !s.is_empty())
                        .unwrap_or("原方案");
                    let head = format!("切换失败，保留：{retained}");
                    let tail = reason
                        .as_deref()
                        .filter(|s| !s.is_empty())
                        .or(type_tag.as_deref());
                    (Some("⚠"), head, tail)
                } else {
                    (None, scheme_name.clone(), type_tag.as_deref())
                }
            }
            TransientPopupKind::MergedPill {
                lang_badge,
                scheme_name,
                type_tag,
                ..
            } => (
                Some(lang_badge.as_str()),
                scheme_name.clone(),
                type_tag.as_deref(),
            ),
        }
    }

    /// 供日志与断言核对的紧凑文本表示（如 `[中] 奕码  形·42顶`）。
    pub fn display_summary(&self) -> String {
        let (badge, main, tag) = self.pill_text();
        let mut out = String::new();
        if let Some(b) = badge {
            out.push('[');
            out.push_str(b);
            out.push_str("] ");
        }
        out.push_str(&main);
        if let Some(t) = tag
            && !t.is_empty()
        {
            out.push_str("  ");
            out.push_str(t);
        }
        out
    }

    pub fn is_failure(&self) -> bool {
        matches!(
            self.kind,
            TransientPopupKind::SchemePill { failed: true, .. }
        )
    }
}

/// 计算淡出帧透明度（0–255）：
/// - `elapsed_ms >= duration_ms` 返回 `0`（收起窗口）；
/// - `reduce_motion == true` 在显示期内恒为 `255`（无淡出动画）；
/// - 否则前 70% 时长全不透明，后 30% 线性淡出（800ms ≈ 560ms 实显 + 240ms 淡出）。
pub fn alpha_for_elapsed(elapsed_ms: u32, duration_ms: u32, reduce_motion: bool) -> u8 {
    let dur = duration_ms.max(1);
    if elapsed_ms >= dur {
        return 0;
    }
    if reduce_motion {
        return 255;
    }
    let hold_ms = (u64::from(dur) * 70 / 100) as u32;
    if elapsed_ms < hold_ms {
        return 255;
    }
    let fade_ms = dur.saturating_sub(hold_ms).max(1);
    let remain = dur.saturating_sub(elapsed_ms);
    ((u64::from(remain) * 255) / u64::from(fade_ms)).min(255) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merged_pill_and_failure_summary_format_honestly() {
        let cfg = yiime_platform::TransientPopupConfig::default();
        let merged = TransientPopupView::merged_pill(
            "中",
            false,
            "奕码",
            Some("形·42顶".to_owned()),
            &cfg,
            None,
            false,
        );
        assert_eq!(merged.display_summary(), "[中] 奕码  形·42顶");
        assert_eq!(merged.duration_ms, 1800);
        assert!(!merged.is_failure());

        let failed = TransientPopupView::scheme_failure("全拼", "码表缺失", &cfg, None, true);
        assert!(failed.is_failure());
        assert_eq!(
            failed.display_summary(),
            "[⚠] 切换失败，保留：全拼  码表缺失"
        );
    }

    #[test]
    fn alpha_curve_respects_duration_and_reduce_motion() {
        assert_eq!(alpha_for_elapsed(0, 800, false), 255);
        assert_eq!(alpha_for_elapsed(500, 800, false), 255);
        let mid_fade = alpha_for_elapsed(680, 800, false);
        assert!(mid_fade > 0 && mid_fade < 255);
        assert_eq!(alpha_for_elapsed(800, 800, false), 0);

        // reduce_motion 禁用淡出，满时长直接消失
        assert_eq!(alpha_for_elapsed(0, 800, true), 255);
        assert_eq!(alpha_for_elapsed(799, 800, true), 255);
        assert_eq!(alpha_for_elapsed(800, 800, true), 0);

        assert_eq!(alpha_for_elapsed(1000, 1800, false), 255);
        assert_eq!(alpha_for_elapsed(1800, 1800, false), 0);
    }
}
