//! 逸码设置程序（新）：三平台共用、画在 bamboo-slip 上，读写输入法同一份配置文件，改动即时生效。
//!
//! - `yiime-settings`：开窗口，读写用户配置（`paths::config_path`）。
//! - `--config <文件>`：换一份配置文件读写（试用时不碰真配置）。
//! - `--png <目录>`：不开窗口，拷一份配置到目录里，按脚本点几下，每步存一张截图。
#![cfg_attr(windows, windows_subsystem = "windows")]

mod docs;
mod i18n;
mod jobs;
mod library;
mod message;
mod offscreen;
mod page_id;
mod phrase_editor;
mod search;
mod settings;
mod shortcut;
mod stats;
mod support;
mod system;
mod view;
mod vocabulary;

use std::path::PathBuf;

use bamboo_slip::{WindowOptions, run_window};

use settings::Settings;
use system::paths;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut config_arg = paths::config_path();
    let mut png_dir: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--config" => config_arg = args.next().map(PathBuf::from),
            "--png" => {
                let directory = args.next().map(PathBuf::from).ok_or("--png 后面要给目录")?;
                png_dir = Some(directory);
            }
            other => return Err(format!("不认识的参数：{other}").into()),
        }
    }
    let loaded = config_arg.as_ref().map(|path| {
        let _ = dotenvy::from_path(path.with_file_name(".env"));
        let _ = yiime_platform::Config::rewrite_retired_values(path);
        match yiime_platform::Config::load(path) {
            Ok(cfg) => (cfg, None),
            Err(error) => (yiime_platform::Config::default(), Some(error.to_string())),
        }
    });
    let log_level = loaded
        .as_ref()
        .map(|(cfg, _)| cfg.general.log_level)
        .unwrap_or(yiime_platform::LogLevel::Info);
    init_logging(log_level);
    let result = run(config_arg, png_dir, loaded);
    if let Err(error) = &result {
        tracing::error!(%error, "设置程序退出");
    }
    result
}

/// 日志同时写 stderr 与输入法日志目录下的 `yiime-settings.<日期>.log`（留 7 天）：Windows 上没有控制台，打不开时看这个文件。
fn init_logging(configured: yiime_platform::LogLevel) {
    use tracing_subscriber::fmt::writer::MakeWriterExt;
    let env_override = std::env::var_os("RUST_LOG").is_some_and(|v| !v.is_empty());
    if !env_override && configured.is_off() {
        return;
    }
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(configured.filter_expr()));
    let file = paths::log_dir().and_then(|dir| {
        let _ = std::fs::create_dir_all(&dir);
        tracing_appender::rolling::Builder::new()
            .rotation(tracing_appender::rolling::Rotation::DAILY)
            .filename_prefix("yiime-settings")
            .filename_suffix("log")
            .max_log_files(7)
            .build(dir)
            .ok()
    });
    let builder = tracing_subscriber::fmt().with_env_filter(filter);
    match file {
        Some(file) => builder
            .with_ansi(false)
            .with_writer(std::io::stderr.and(file))
            .init(),
        None => builder.init(),
    }
}

fn run(
    config: Option<PathBuf>,
    png_dir: Option<PathBuf>,
    loaded: Option<(yiime_platform::Config, Option<String>)>,
) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(directory) = png_dir {
        return offscreen::snapshot::run(config.as_deref(), &directory);
    }
    #[cfg(windows)]
    if !system::single_instance::acquire() {
        return Ok(());
    }
    let config_path = config.ok_or("找不到配置文件的位置")?;
    if let Some(dirs) = paths::user_dirs() {
        dirs.prepare();
    }
    let mut settings = match loaded {
        Some((cfg, err)) => Settings::from_loaded(config_path, cfg, err),
        None => Settings::load(config_path),
    };
    let look = view::look::current();
    let mode = bamboo_slip::BackdropMode::parse(settings.config.general.settings_backdrop.key());
    let backdrop = mode.resolve_effective().to_backdrop();
    settings.backdrop = backdrop.is_some();
    let mut options = WindowOptions::new(
        i18n::tr("common.window_title"),
        view::look::window_size(look),
    )
    .backdrop(backdrop)
    .custom_titlebar(look == bamboo_slip::Look::Fluent)
    .unified_titlebar(look == bamboo_slip::Look::Mac);
    options.min_size = (640.0, 420.0);
    options.locale = yiime_platform::glyph_locale::ui_glyph_locale().to_owned();
    run_window(settings, options)?;
    Ok(())
}
