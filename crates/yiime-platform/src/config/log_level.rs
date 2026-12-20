use serde::{Deserialize, Serialize};

use crate::i18n::tr;

/// 运行日志级别。
///
/// - `off`：完全关闭运行日志（不建目录、不写文件、不起后台写线程；`RUST_LOG` 环境变量仍可临时覆盖）。
/// - `error`：仅记录错误与异常路径。
/// - `info`（缺省）：记录启动、加载、错误、配置变化与慢查采样，不含用户输入正文。
/// - `debug`：逐键、逐次上屏全量排查日志（含 TSF DLL 落盘）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    /// 完全关闭运行日志。
    Off,

    /// 仅记录错误与异常路径。
    Error,

    /// 常规模式：启动、加载、错误、配置变化与慢查采样。
    #[default]
    #[serde(alias = "normal")]
    Info,

    /// 详细模式：逐键、逐次上屏全量记录。
    #[serde(alias = "verbose")]
    Debug,
}

impl LogLevel {
    /// 全部取值，设置界面按这个顺序列出。
    pub const ALL: [Self; 4] = [Self::Off, Self::Error, Self::Info, Self::Debug];

    /// 界面上的名字。
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => tr("log_level.off"),
            Self::Error => tr("log_level.error"),
            Self::Info => tr("log_level.info"),
            Self::Debug => tr("log_level.debug"),
        }
    }

    /// 配置文件里的写法。
    pub fn key(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Error => "error",
            Self::Info => "info",
            Self::Debug => "debug",
        }
    }

    /// 是否完全关闭日志输出。
    pub fn is_off(self) -> bool {
        self == Self::Off
    }

    /// 是否允许 TSF 进程内 DLL 落盘排查日志（仅 `Debug`）。
    pub fn enables_tsf(self) -> bool {
        self == Self::Debug
    }

    /// 对应的 `EnvFilter` 表达式（`debug` 下压低网络库噪声）。
    pub fn filter_expr(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Error => "error",
            Self::Info => "info",
            Self::Debug => "debug,hyper=info,hyper_util=info,reqwest=info,h2=info,rustls=info",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_four_tiers_and_trace_mode_aliases() {
        for (raw, expected) in [
            ("\"off\"", LogLevel::Off),
            ("\"error\"", LogLevel::Error),
            ("\"info\"", LogLevel::Info),
            ("\"normal\"", LogLevel::Info),
            ("\"debug\"", LogLevel::Debug),
            ("\"verbose\"", LogLevel::Debug),
        ] {
            let parsed: LogLevel = serde_json::from_str(raw).unwrap();
            assert_eq!(parsed, expected);
        }
        assert!(LogLevel::Off.is_off());
        assert!(!LogLevel::Info.enables_tsf());
        assert!(LogLevel::Debug.enables_tsf());
    }
}
