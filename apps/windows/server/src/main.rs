//! Server 进程入口：读配置、装配 Engine、在命名管道上服务 TSF DLL。逻辑在库部分，这里只装配与启动。
//! release 编成 GUI 子系统（登录自启静默跑，日志走文件）；debug 保留控制台看 stderr。
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod panic_log;
#[cfg(windows)]
mod portable;
mod startup_dictionary;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use yiime_core::Language;
use yiime_platform::pronunciations::ENGLISH_PRONUNCIATIONS_FILE;
use yiime_platform::{Config, ConfigError, UserDirs, resources};
use yiime_windows_server::assembly::{glossary_file, learning_language};
use yiime_windows_server::{
    AssemblySpec, LanguageModelFiles, Router, RouterConfig, ServerError, assembly, dispatch,
};

/// 用户数据目录 `%APPDATA%\Yima`。非 Windows 拿不到。
fn user_dir() -> Option<PathBuf> {
    yiime_platform::dirs::user_dir()
}

fn config_path() -> Option<PathBuf> {
    yiime_platform::dirs::config_path()
}

/// 首次启动把带说明的配置模板写到 `%APPDATA%\Yima\config.toml`（与 macOS 一致）；
/// 这时日志还没装好，结果交给 `main` 记。已有文件返回 `Ok(false)`。
fn write_config_template() -> Option<Result<bool, ConfigError>> {
    Some(Config::write_template_if_missing(&config_path()?))
}

/// 文件不存在按默认值；解析失败记错误退回默认。
fn load_config() -> Config {
    match config_path() {
        Some(path) => Config::load(&path).unwrap_or_else(|error| {
            tracing::error!(%error, path = %path.display(), "配置解析失败，用默认值");
            Config::default()
        }),
        None => Config::default(),
    }
}

/// 读密钥：工作目录 `.env`，再叠加 `%APPDATA%\Yima\.env`；不覆盖已有环境变量。
fn load_env() {
    let _ = dotenvy::dotenv();
    if let Some(env_file) = user_dir().map(|dir| dir.join(".env")) {
        let _ = dotenvy::from_path(&env_file);
    }
}

/// `<root>/data/generated/<name>`，不存在为 `None`。
fn generated(root: &Path, name: &str) -> Option<PathBuf> {
    yiime_platform::resources::find_compatible_file(&root.join("data/generated").join(name))
}

/// `<root>/data/assets/<rel>` 优先，回落开发态 `<root>/assets/<rel>`。
fn asset(root: &Path, rel: &str) -> Option<PathBuf> {
    existing(root.join("data/assets").join(rel)).or_else(|| existing(root.join("assets").join(rel)))
}

fn existing(path: PathBuf) -> Option<PathBuf> {
    yiime_platform::resources::find_compatible_file(&path)
}

fn sample_dict(root: &Path) -> PathBuf {
    asset(root, "sample/dict.tsv").unwrap_or_else(|| root.join("assets/sample/dict.tsv"))
}

/// 三个进程共用的日志目录 `%LOCALAPPDATA%\Yima\logs`（见 `yiime_platform::dirs`），这里顺手建出来。
fn init_logging(config: &Config) -> Option<tracing_appender::non_blocking::WorkerGuard> {
    yiime_windows_server::logging::init(config.general.log_level)
}

/// 主题投稿用：把主题目录画成预览图写进它的 preview/，不起服务（主题仓库的 tools/preview.py 调它）。
fn theme_preview(dir: Option<String>) -> i32 {
    attach_parent_console();
    let Some(dir) = dir else {
        eprintln!(
            "用法：yima-server {} <主题目录>",
            yiime_render::preview::FLAG
        );
        return 2;
    };
    #[cfg(windows)]
    let family_files = yiime_render::system_fonts::family_files;
    #[cfg(not(windows))]
    let family_files = |_: &str| Vec::new();
    yiime_render::preview::run(Path::new(&dir), family_files)
}

/// release 是 GUI 子系统，从 cmd / PowerShell 直接运行时没有标准输出：挂到父进程的控制台上。
/// 被管道调用（tools/preview.py）时已经有输出句柄，不动。
#[cfg(windows)]
fn attach_parent_console() {
    use windows::Win32::System::Console::{
        ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE,
    };
    // SAFETY: 只查询与挂接本进程的控制台，不涉及内存
    unsafe {
        let has_stdout = GetStdHandle(STD_OUTPUT_HANDLE).is_ok_and(|handle| !handle.is_invalid());
        if !has_stdout {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

#[cfg(not(windows))]
fn attach_parent_console() {}

fn main() -> ExitCode {
    #[cfg(windows)]
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let wide = windows::core::HSTRING::from(dir.as_os_str());
        let _ = unsafe { windows::Win32::System::LibraryLoader::SetDllDirectoryW(&wide) };
    }
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    if raw_args.first().map(String::as_str) == Some(yiime_render::preview::FLAG) {
        return ExitCode::from(u8::try_from(theme_preview(raw_args.get(1).cloned())).unwrap_or(1));
    }
    #[cfg(windows)]
    if let portable::PreRun::Exit(code) = portable::handle_startup(&raw_args) {
        return code;
    }
    load_env();

    // 尽早安装 panic hook，确保日志初始化或启动早期异常也能落盘排查
    panic_log::install();
    // 日志级别取自配置，所以先写模板、读配置，再装日志。
    let template = write_config_template();
    let config = load_config();
    let _log_guard = init_logging(&config);
    let logs_dir = yiime_platform::dirs::log_dir();
    let startup_primary =
        yiime_platform::PrimarySchemeId::from_axes(&config.general.scheme, &config.general.code);
    panic_log::set_context(
        logs_dir.clone(),
        "startup",
        &startup_primary.canonical_key(),
        1,
    );
    if raw_args.first().map(String::as_str) == Some("--deploy") {
        let Some(user) = yiime_platform::dirs::user_dirs() else {
            tracing::error!("--deploy 失败：找不到用户数据目录");
            return ExitCode::FAILURE;
        };
        user.prepare();
        return match yiime_platform::deploy::deploy_all(&user, &config) {
            Ok(summary) => {
                let _ = yiime_platform::deploy::send_reload_binaries();
                tracing::info!(
                    schemes = summary.compiled_schemes,
                    symbols = summary.compiled_symbols,
                    tips = summary.compiled_tips,
                    entries = summary.total_entries,
                    "CLI --deploy 完成"
                );
                ExitCode::SUCCESS
            }
            Err(error) => {
                tracing::error!(%error, "CLI --deploy 失败");
                ExitCode::FAILURE
            }
        };
    }
    tracing::info!(pid = std::process::id(), "Server process started");
    #[cfg(windows)]
    let _instance = {
        let wait_restart = raw_args.iter().any(|a| a == "--restart-wait");
        let retries = if wait_restart { 30 } else { 1 };
        let mut acquired = None;
        for attempt in 0..retries {
            if let Some(inst) = yiime_windows_server::ipc::instance::Instance::acquire() {
                acquired = Some(inst);
                break;
            }
            if attempt + 1 < retries {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
        let Some(inst) = acquired else {
            tracing::info!("another yima-server is already running, exiting");
            return ExitCode::SUCCESS;
        };
        inst
    };
    // A03: 取得单实例互斥后再检查与写入启动守卫，避免第二实例退出时干扰活跃服务记录。
    if let Some(dir) = logs_dir.as_deref()
        && let Some(prev) = yiime_platform::SchemeBootGuard::previous_interrupted(dir)
    {
        tracing::warn!(
            phase = %prev.phase,
            scheme = %prev.active_scheme.canonical_key(),
            epoch = prev.scheme_epoch,
            "检测到上次运行在方案启动或切换阶段异常中断"
        );
    }
    let mut boot_guard = logs_dir.as_deref().map(|dir| {
        yiime_platform::SchemeBootGuard::begin(dir, &startup_primary, 1, "startup_assemble")
    });
    match template {
        Some(Ok(true)) => tracing::info!("config template written"),
        Some(Err(error)) => tracing::warn!(%error, "failed to write config template"),
        _ => {}
    }
    let language = learning_language(&config);
    // 装机布局与 exe 同级，开发布局是仓库 `ime/`；都找不到回落工作目录。
    let root = resources::bundled_root().unwrap_or_else(|| PathBuf::from("."));
    let override_dict = std::env::var_os("YIMA_DICT").map(PathBuf::from);
    let sample = sample_dict(&root);
    let user = yiime_platform::dirs::user_dirs();
    if let Some(user) = &user {
        user.prepare();
    }
    let downloads = user.as_ref().map(UserDirs::downloads);
    let glossary_path = language
        .filter(|lang| {
            config
                .dictionaries
                .is_glossary_enabled(&format!("glossary-{}", lang.code()))
        })
        .and_then(|language| {
            std::env::var_os("YIMA_GLOSSARY")
                .map(PathBuf::from)
                .or_else(|| glossary_file(&root, downloads.as_deref(), language))
                .filter(|path| path.is_file())
        });
    let glossary = language.zip(glossary_path);
    let bundled_dicts_dir = Some(root.join("data/generated/dicts")).filter(|dir| dir.is_dir());
    let bundled_codes_dir = Some(root.join("data/generated/codes")).filter(|dir| dir.is_dir());
    let pure_shape_only =
        config.general.scheme() == yiime_platform::Scheme::Off && config.general.code().is_some();
    let mut spec = AssemblySpec {
        glossary: glossary.clone(),
        english_glossary: if (config.general.english_in_chinese || glossary.is_some())
            && config.dictionaries.is_glossary_enabled("glossary-zh")
        {
            glossary_file(&root, downloads.as_deref(), Language::Chinese)
        } else {
            None
        },
        english: if config.general.english_in_chinese || glossary.is_some() {
            generated(&root, "english.qj")
        } else {
            None
        },
        english_ipa: if config.general.show_english_pronunciation
            || config.shortcut.pronounce.is_some()
        {
            generated(&root, ENGLISH_PRONUNCIATIONS_FILE)
        } else {
            None
        },
        emoji: if config.general.emoji.get() > 0 {
            ["emoji-zh.tsv", "emoji-en.tsv"]
                .into_iter()
                .filter_map(|name| asset(&root, &format!("emoji/{name}")))
                .collect()
        } else {
            Vec::new()
        },
        language_model: if pure_shape_only {
            None
        } else {
            LanguageModelFiles::find(&root.join("data/generated")).or_else(|| {
                user.as_ref()
                    .and_then(|u| LanguageModelFiles::find(&u.models()))
            })
        },
        bundled_dicts_dir: bundled_dicts_dir.clone(),
        dictionaries: config.dictionaries.clone(),
        bundled_codes_dir: bundled_codes_dir.clone(),
        bundled_schemes_dir: dispatch::find_bundled_schemes(&root),
        aux_code: config.aux_code.clone(),
        user: user.clone(),
        input_log: config.general.input_log,
        stats_enabled: config.general.stats_enabled,
        octagram_dir: Some(config.model.octagram_dir.clone()),
        static_lm: Some(if config.general.sentence_input {
            config.model.normalized_static_lm().to_owned()
        } else {
            "off".to_owned()
        }),
        ..AssemblySpec::new(&sample)
    };
    let downloaded_base = user
        .as_ref()
        .map(|dirs| dirs.downloads().join("dicts").join("base.yi"))
        .filter(|path| path.is_file());
    let (mut engine, dict) = match startup_dictionary::load_with_fallback(
        &root.join("data/generated"),
        override_dict,
        downloaded_base,
        sample,
        |path, require_binary| {
            spec.dict = path.to_owned();
            spec.require_binary_dictionary = require_binary;
            assembly::assemble(&spec)
        },
        |path, error| {
            if matches!(error, ServerError::Dictionary(_)) {
                tracing::warn!(%error, dictionary = %path.display(), "dictionary unreadable; trying next");
                true
            } else {
                false
            }
        },
    ) {
        Ok(result) => result,
        Err(error) => {
            tracing::error!(%error, "could not assemble input engine");
            return ExitCode::FAILURE;
        }
    };
    // v 模式的 `cb` 读系统剪贴板；读不到文本时 `cb` 原样当普通参数
    engine.set_clipboard_source(std::sync::Arc::new(
        crate::dispatch::clipboard_source::SystemClipboard::system(),
    ));
    // A05: 冷启动与运行期统一使用 effective_for_active_scheme()，确保 page_size / 覆盖层 / 键图一致。
    let eff_config = config.effective_for_active_scheme();
    dispatch::apply_engine_settings(&mut engine, &eff_config);
    if let Some(user_dirs) = &user {
        let schemes_dir = user_dirs.root().join("schemes");
        let scope = eff_config.shortcode_scope();
        eff_config.apply_shortcodes(&mut engine, user_dirs.root());
        engine.apply_prepared_symbol_guide(yiime_core::PreparedSymbolGuide::load_for_scheme(
            &schemes_dir,
            &scope,
        ));
        engine.reload_semicolon_phrases_dir(&schemes_dir, &scope);
        // WAY.4: 冷启动同步加载 public/punctuation.yaml，避免首段输入缺失自定义标点映射。
        let mut punct_watcher = yiime_core::SharedPunctuationWatcher::default();
        if let Ok(Some(punct)) = punct_watcher.refresh(&schemes_dir) {
            engine.apply_rime_punctuation_file(punct);
        }
    }
    engine.log_session(env!("CARGO_PKG_VERSION"), "windows");
    let usage_path = user
        .as_ref()
        .map(|user| user.records().join(yiime_predict::API_USAGE_FILE));
    yiime_windows_server::clipboard_process::sync(eff_config.clipboard.enabled);
    dispatch::attach_cloud(&mut engine, &eff_config.predict, usage_path);
    let router_config = RouterConfig::from(&eff_config);
    let mut router = Router::new(engine, router_config.clone());
    if config.general.double_shift_input == yiime_platform::ThirdInputMethod::Vietnamese {
        let vietnamese_words = generated(&root, "vietnamese.qj").and_then(|path| {
            match yiime_dictionary::WordList::from_path(&path) {
                Ok(words) => Some(words),
                Err(error) => {
                    tracing::warn!(%error, path = %path.display(), "vietnamese word list unreadable");
                    None
                }
            }
        });
        router.set_vietnamese_words(vietnamese_words);
        let vietnamese_glossary = generated(&root, "vietnamese-chinese.qj").and_then(|path| {
            match yiime_translate::Glossary::from_path(Language::Chinese, &path) {
                Ok(bundled) => {
                    let personal = user.as_ref().map_or_else(
                        || yiime_translate::PersonalGlossary::in_memory(Language::Chinese),
                        |user| {
                            yiime_translate::PersonalGlossary::open(
                                Language::Chinese,
                                user.learning().join("user-glossary-input-vi-zh.tsv"),
                            )
                        },
                    );
                    Some(yiime_translate::LayeredTranslator::new(
                        bundled, personal,
                    ))
                }
                Err(error) => {
                    tracing::warn!(%error, path = %path.display(), "vietnamese-chinese glossary unreadable");
                    None
                }
            }
        });
        router.set_vietnamese_glossary(vietnamese_glossary);
    }
    router.set_bundled_reverse(dispatch::find_bundled_reverse(&root));
    router.configure_schemes(&eff_config, dispatch::find_bundled_schemes(&root));
    router.configure_local_model(
        dispatch::ModelDirs {
            user_models: user.as_ref().map(|u| u.root().join("models")),
            downloaded: user.as_ref().map(UserDirs::models),
            bundled_root: root.clone(),
        },
        &eff_config.model,
    );
    if let Some(path) = config_path() {
        router.watch_config(
            &config,
            path,
            root.clone(),
            dispatch::DataDirs {
                user: user.clone(),
                bundled_dicts: bundled_dicts_dir,
                bundled_codes: bundled_codes_dir,
                bundled_schemes: dispatch::find_bundled_schemes(&root),
            },
        );
        router.set_hot_asset_paths(
            Some(dict.clone()),
            spec.english.clone(),
            spec.english_ipa.clone(),
            spec.emoji.clone(),
        );
    }
    router.rebuild_compiled_keymap(&eff_config);
    if let Some(guard) = boot_guard.as_mut() {
        guard.commit();
    }
    panic_log::set_context(logs_dir, "running", &startup_primary.canonical_key(), 1);
    tracing::info!(
        dict = %dict.display(),
        glossary = glossary.as_ref().map(|(_, p)| p.display().to_string()).unwrap_or_default(),
        language = language.map_or("off", |l| l.code()),
        page_size = router_config.page_size,
        page_keys = %format!("{}{}", router_config.page_keys.0, router_config.page_keys.1),
        highlight_keys = router_config.highlight_keys.key(),
        layout = router_config.layout.key(),
        appearance = router_config.appearance.key(),
        scheme = %router.scheme_name(),
        fuzzy = config.fuzzy.any(),
        cloud = config.predict.enabled,
        model = config.model.name.key(),
        model_enabled = config.model.enabled,
        sessions = router.session_count(),
        "Yima Windows Server engine initialized"
    );

    #[cfg(windows)]
    if let Some(mb) = working_set_mb() {
        tracing::info!(mb, "process working set");
    }

    let hook_mode = raw_args.iter().any(|a| a == "--hook-mode");
    let code = serve(router, hook_mode);
    tracing::info!(pid = std::process::id(), ?code, "Server process stopped");
    code
}

/// 当前进程的工作集（MB），启动后记一条，方便对内存账。
#[cfg(windows)]
fn working_set_mb() -> Option<u64> {
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::GetCurrentProcess;
    let mut counters = PROCESS_MEMORY_COUNTERS {
        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    unsafe {
        K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb)
            .as_bool()
            .then_some((counters.WorkingSetSize / (1024 * 1024)) as u64)
    }
}

/// 日志目录 `%LOCALAPPDATA%\Yima\logs` 给 AppContainer 应用（任务栏搜索 / 设置）写权限：
/// 使用 `.acl-v1` 标记跳过重复的同步 `icacls.exe` 子进程阻塞（冷启动省 40–500ms，`WAZ.5`）。
#[cfg(windows)]
fn grant_appcontainer_log_access() {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let Some(dir) = yiime_platform::dirs::log_dir().filter(|d| d.is_dir()) else {
        return;
    };
    let marker = dir.join(".acl-v1");
    if marker.is_file() {
        return;
    }
    // S-1-15-2-1 = ALL APPLICATION PACKAGES，S-1-15-2-2 = ALL RESTRICTED APPLICATION PACKAGES。
    let status = std::process::Command::new("icacls")
        .arg(&dir)
        .args(["/grant", "*S-1-15-2-1:(OI)(CI)M"])
        .args(["/grant", "*S-1-15-2-2:(OI)(CI)M"])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    match status {
        Ok(status) if status.success() => {
            let _ = std::fs::write(&marker, b"ok\n");
        }
        Ok(status) => tracing::warn!(%status, "给 AppContainer 授权日志目录失败"),
        Err(error) => tracing::warn!(%error, "跑 icacls 失败"),
    }
}

#[cfg(windows)]
#[path = "../../lifecycle_events.rs"]
mod lifecycle_events;

/// 起 UI 线程作为候选窗口 / 状态条的输出端（失败退化为不画），再在命名管道上服务到进程结束。
#[cfg(windows)]
fn serve(mut router: Router, hook_mode: bool) -> ExitCode {
    use lifecycle_events::{ServiceId, Signal};
    use windows::Win32::System::Threading::GetCurrentProcess;
    use yiime_platform::pipe::{UserSid, pipe_name};
    use yiime_windows_server::ipc::{Work, pipe};
    use yiime_windows_server::ui::UiHandle;

    let signal = if hook_mode { Signal::Hook } else { Signal::Tsf };
    let lifecycle = ServiceId::read(std::process::id(), unsafe { GetCurrentProcess() })
        .and_then(|id| Ok((id.create(signal)?, id.create(Signal::Stop)?)));
    let (ready, stop) = match lifecycle {
        Ok(events) => events,
        Err(error) => {
            tracing::error!(%error, "Cannot create service lifecycle events");
            return ExitCode::FAILURE;
        }
    };
    if !hook_mode && yiime_platform::dirs::portable_root().is_none() {
        grant_appcontainer_log_access();
    }
    // 工人循环的活：各连接的消息 + 状态条、候选窗、符号面板上的操作（UI 线程投进来）。
    let (work_tx, work_rx) = std::sync::mpsc::channel::<Work>();
    let status_events = work_tx.clone();
    let on_status = std::sync::Arc::new(move |event| {
        let _ = status_events.send(Work::Status(event));
    });
    let clicks = work_tx.clone();
    let on_click = Box::new(move |mouse| {
        let _ = clicks.send(Work::Click(mouse));
    });
    let panel_events = work_tx.clone();
    let on_panel = Box::new(move |hit| {
        let _ = panel_events.send(Work::Panel(hit));
    });
    match UiHandle::spawn(on_status, on_click, on_panel) {
        Ok(ui) => {
            router.set_candidate_sink(Box::new(ui.clone()));
            router.set_status_sink(Box::new(ui));
        }
        Err(error) => {
            tracing::error!(%error, "UI thread failed to start, no candidate window or status bar")
        }
    }
    let hook_ready = if hook_mode {
        tracing::info!("Starting in no-admin temporary hook mode");
        router.set_hook_without_inline_host();
        let shortcuts = yiime_windows_server::hook::HookShortcuts::from_router(&router);
        match yiime_windows_server::hook::spawn(work_tx.clone(), shortcuts) {
            Ok(ready) => Some(ready),
            Err(error) => {
                tracing::error!(%error, "Cannot start Hook threads");
                return ExitCode::FAILURE;
            }
        }
    } else {
        None
    };
    let name = match UserSid::current().and_then(|me| pipe_name(&me)) {
        Ok(name) => name,
        Err(error) => {
            tracing::error!(%error, "Cannot derive the named pipe name from the user token");
            return ExitCode::FAILURE;
        }
    };
    // 不再常驻监听已淘汰的旧管道名，省去 1 条常驻 accept 线程与内核句柄。
    let legacy: Option<&str> = None;
    let stop_tx = work_tx.clone();
    let _stop_waiter = std::thread::Builder::new()
        .name("yiime-stop-wait".into())
        .stack_size(256 * 1024)
        .spawn(move || {
            stop.wait();
            if hook_mode {
                yiime_windows_server::hook::begin_shutdown();
            }
            let _ = stop_tx.send(Work::Stop);
        });
    let mut announced = false;
    let mut hook_installed = false;
    let lifecycle = || {
        if let Some(rx) = &hook_ready {
            match rx.try_recv() {
                Ok(()) => hook_installed = true,
                Err(std::sync::mpsc::TryRecvError::Empty) if !hook_installed => return Ok(false),
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    return Err(std::io::Error::other("keyboard Hook failed to install"));
                }
            }
        }
        if !announced {
            ready.signal()?;
            announced = true;
        }
        Ok(true)
    };
    if let Err(error) = pipe::serve_pipe(&name, legacy, &mut router, work_tx, work_rx, lifecycle) {
        tracing::error!(%error, "Named pipe service stopped");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

#[cfg(not(windows))]
fn serve(_router: Router, _hook_mode: bool) -> ExitCode {
    tracing::warn!("命名管道传输仅 Windows 提供；本平台只装配 Engine 供测试");
    ExitCode::SUCCESS
}
