//! 系统登录 / 锁屏 / 授权宿主直通守卫（根治 issue `#190`）。
//!
//! 根因：原 `in_login_window()` 仅检查 `Host` 缓存的 `h.engine.application()`，
//! 忽略了当前按键事件 `client.bundle_identifier()`，也遗漏了其他系统认证宿主。
//! 当 `loginwindow` 在滞后回调或无 bundle 激活下送来模式键（如 `u` / `i`）时，
//! 缓存若仍停留在前一普通应用（或为 `None`），按键就会误入逸码组句。
//!
//! 不变式：
//! 1. 以当前事件的实时 `client_bundle` 为第一事实源；仅在 `client_bundle` 缺失时回退到 `cached_bundle`；
//! 2. 匹配范围覆盖 `loginwindow` 及系统认证/锁屏弹窗宿主（忽略首尾空白与 ASCII 大小写）；
//! 3. 命中时按键（含 `u` / `i`、方向键、修饰键边沿）一律返回 `false` 原样交还系统。

/// 不应进入逸码组句的系统登录 / 锁屏 / 认证界面 bundle identifier 列表。
pub(super) const SYSTEM_AUTH_BUNDLES: &[&str] = &[
    "com.apple.loginwindow",
    "com.apple.SecurityAgent",
    "com.apple.ScreenSaver.Engine",
    "com.apple.authorizationhost",
];

/// 判断单个 bundle identifier 是否属于系统登录 / 认证宿主。
pub(super) fn is_system_auth_bundle(bundle: &str) -> bool {
    let trimmed = bundle.trim();
    SYSTEM_AUTH_BUNDLES
        .iter()
        .any(|id| trimmed.eq_ignore_ascii_case(id))
}

/// 判断本次事件是否必须无条件放行给系统。
///
/// 实时 `client_bundle` 优先于 `cached_bundle`，避免：
/// - 缓存滞后为上一普通应用时，误将登录界面的 `u` / `i` 收入组句；
/// - 解锁切回普通应用后，因缓存仍停留在 `loginwindow` 而永久直通；
/// - `client_bundle` 为 `None` 但当前会话已确认是 `loginwindow` 时，漏判放行。
pub(super) fn should_passthrough_system_host(
    client_bundle: Option<&str>,
    cached_bundle: Option<&str>,
) -> bool {
    let effective = client_bundle
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| cached_bundle.map(str::trim).filter(|s| !s.is_empty()));
    effective.is_some_and(is_system_auth_bundle)
}

#[cfg(test)]
mod tests {
    use super::{is_system_auth_bundle, should_passthrough_system_host};

    #[test]
    fn recognizes_all_system_auth_hosts_case_insensitively() {
        for bundle in [
            "com.apple.loginwindow",
            "  COM.APPLE.LOGINWINDOW  ",
            "com.apple.SecurityAgent",
            "com.apple.ScreenSaver.Engine",
            "com.apple.authorizationhost",
        ] {
            assert!(is_system_auth_bundle(bundle), "{bundle} should match");
        }
        for normal in [
            "",
            "com.apple.Safari",
            "com.google.Chrome",
            "com.microsoft.VSCode",
            "com.apple.Spotlight",
        ] {
            assert!(!is_system_auth_bundle(normal), "{normal} should not match");
        }
    }

    #[test]
    fn live_client_bundle_overrides_stale_cached_application() {
        // 缓存仍是 TextEdit，但当前按键来自 loginwindow：必须放行（防止 u/i 进组句）
        assert!(should_passthrough_system_host(
            Some("com.apple.loginwindow"),
            Some("com.apple.TextEdit"),
        ));
        // 解锁后当前按键来自 TextEdit，缓存尚停留在 loginwindow：恢复正常输入
        assert!(!should_passthrough_system_host(
            Some("com.apple.TextEdit"),
            Some("com.apple.loginwindow"),
        ));
    }

    #[test]
    fn missing_client_bundle_falls_back_to_cached_host() {
        assert!(should_passthrough_system_host(
            None,
            Some("com.apple.loginwindow"),
        ));
        assert!(should_passthrough_system_host(
            Some("   "),
            Some("com.apple.SecurityAgent"),
        ));
        assert!(!should_passthrough_system_host(None, None));
        assert!(!should_passthrough_system_host(
            None,
            Some("com.apple.Terminal"),
        ));
    }
}
