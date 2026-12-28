//! 主题最低应用版本校验（`WBW.4`）。

use super::ThemeError;

fn parse_semver_triple(v: &str) -> Option<(u64, u64, u64)> {
    let core = v.trim().trim_start_matches('v').split('-').next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

/// 校验当前应用版本是否满足主题 `meta.min_version`。
pub fn check_theme_min_version(required: Option<&str>, current: &str) -> Result<(), ThemeError> {
    let Some(req_raw) = required.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(());
    };
    let (Some(req), Some(cur)) = (parse_semver_triple(req_raw), parse_semver_triple(current))
    else {
        return Ok(());
    };
    if cur < req {
        return Err(ThemeError::VersionTooOld {
            required: req_raw.to_owned(),
            current: current.to_owned(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wbw4_checks_theme_min_version_semver() {
        assert!(check_theme_min_version(None, "1.4.1").is_ok());
        assert!(check_theme_min_version(Some("1.4.0"), "1.4.1").is_ok());
        assert!(check_theme_min_version(Some("v1.4.1"), "1.4.1").is_ok());
        assert!(matches!(
            check_theme_min_version(Some("1.5.0"), "1.4.1"),
            Err(ThemeError::VersionTooOld { .. })
        ));
    }
}
