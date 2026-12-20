//! 「立即检查」更新：在自己的线程里查（下载索引、验签、写 `update.json`），查完叫醒窗口。
//! 自动检查由输入法每天做，结果也在 `update.json`，这里打开时读一次。

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use bamboo_slip::Waker;
use yiime_platform::UpdateConfig;
use yiime_update::{
    Available, Checker, UpdateError, UpdateState, UpstreamRelease, UpstreamState,
    ZHIYI_BASELINE_VERSION, fetch_zhiyi_latest,
};

use crate::i18n::{tr, tr_args};

/// 本程序与输入法同一个版本号，按它判断有没有新版。
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// 关于页与诊断信息里写的版本：开发版接上打包脚本编译时塞进来的构建标识（`YIMA_BUILD`，git 短哈希与日期），
/// 与安装包文件名一样是 `0.3.6-dev-1a2b3c4`，看得出装的是哪个提交；正式版只写版本号。
pub fn version_label() -> String {
    match option_env!("YIMA_BUILD") {
        Some(build) if VERSION.ends_with("-dev") => format!("{VERSION}-{build}"),
        _ => VERSION.to_owned(),
    }
}

/// `None` 是本地开发版，不查。
type Outcome = Option<Result<UpdateState, UpdateError>>;

pub struct UpdateCheck {
    path: Option<PathBuf>,

    /// 上次（输入法或这里）查到的结果。
    pub state: UpdateState,

    result: Arc<Mutex<Option<Outcome>>>,

    running: bool,

    zhiyi_path: Option<PathBuf>,
    pub zhiyi: UpstreamState,
    zhiyi_result: Arc<Mutex<Option<Result<UpstreamState, UpdateError>>>>,
    zhiyi_running: bool,
}

impl UpdateCheck {
    pub fn load() -> Self {
        let cache = crate::system::paths::user_dirs().map(|dirs| dirs.cache());
        let path = cache.as_ref().map(|dir| dir.join("update.json"));
        let state = path.as_deref().map(UpdateState::load).unwrap_or_default();
        let zhiyi_path = cache.as_ref().map(|dir| dir.join("zhiyi_update.json"));
        let zhiyi = zhiyi_path
            .as_deref()
            .map(UpstreamState::load)
            .unwrap_or_default();
        Self {
            path,
            state,
            result: Arc::default(),
            running: false,
            zhiyi_path,
            zhiyi,
            zhiyi_result: Arc::default(),
            zhiyi_running: false,
        }
    }

    pub fn running(&self) -> bool {
        self.running
    }

    pub fn zhiyi_running(&self) -> bool {
        self.zhiyi_running
    }

    /// 知意输入法上游是否有高于当前分析基线（`1.9.0`）且未被忽略的新版本。
    pub fn zhiyi_available(&self) -> Option<&UpstreamRelease> {
        self.zhiyi.available(ZHIYI_BASELINE_VERSION)
    }

    /// 忽略当前知意上游最新版本提示（出现更高版本后自动恢复）。
    pub fn dismiss_zhiyi(&mut self) {
        if let Some(path) = &self.zhiyi_path {
            self.zhiyi.dismiss_latest(path);
        }
    }

    pub fn start_zhiyi(&mut self, waker: Option<Waker>) -> Result<(), String> {
        if self.zhiyi_running {
            return Ok(());
        }
        let path = self.zhiyi_path.clone().ok_or(tr("common.no_data_dir"))?;
        self.zhiyi_running = true;
        let prev = self.zhiyi.clone();
        let result = Arc::clone(&self.zhiyi_result);
        std::thread::spawn(move || {
            let outcome = fetch_zhiyi_latest(VERSION, &path, &prev);
            if let Ok(mut slot) = result.lock() {
                *slot = Some(outcome);
            }
            if let Some(waker) = waker {
                waker.wake();
            }
        });
        Ok(())
    }

    pub fn finish_zhiyi(&mut self) -> Option<String> {
        let outcome = self.zhiyi_result.lock().ok()?.take()?;
        self.zhiyi_running = false;
        Some(match outcome {
            Err(error) => {
                tracing::warn!(%error, "检查知意上游更新失败");
                tr_args("about.zhiyi_check_failed", &[("error", &error)])
            }
            Ok(state) => {
                self.zhiyi = state;
                match self.zhiyi_available() {
                    Some(rel) => tr_args("about.zhiyi_new_version", &[("version", &rel.version)]),
                    None => match &self.zhiyi.latest {
                        Some(rel) => tr_args(
                            "about.zhiyi_up_to_date",
                            &[("version", &rel.version)],
                        ),
                        None => tr("about.zhiyi_no_release").to_owned(),
                    },
                }
            }
        })
    }

    /// 要提示的新版本。
    pub fn available(&self, config: &UpdateConfig) -> Option<Available> {
        Checker::available_in(&self.state, VERSION, config)
    }

    pub fn start(&mut self, config: &UpdateConfig, waker: Option<Waker>) -> Result<(), String> {
        if Checker::is_dev_version(VERSION) {
            return Err(tr("update.dev").to_owned());
        }
        let path = self.path.clone().ok_or(tr("common.no_data_dir"))?;
        self.running = true;
        let config = config.clone();
        let result = Arc::clone(&self.result);
        std::thread::spawn(move || {
            let outcome = Checker::check_blocking(&path, VERSION, &config);
            if let Ok(mut slot) = result.lock() {
                *slot = Some(outcome);
            }
            if let Some(waker) = waker {
                waker.wake();
            }
        });
        Ok(())
    }

    /// 结果到了就收下，说成一句话。
    pub fn finish(&mut self, config: &UpdateConfig) -> Option<String> {
        let outcome = self.result.lock().ok()?.take()?;
        self.running = false;
        Some(match outcome {
            None => tr("update.dev").to_owned(),
            Some(Err(error)) => {
                tracing::warn!(%error, "检查更新失败");
                tr_args("update.failed", &[("error", &error)])
            }
            Some(Ok(state)) => {
                self.state = state;
                match self.available(config) {
                    Some(found) => tr_args("update.available", &[("version", &found.version)]),
                    None => tr("update.latest").to_owned(),
                }
            }
        })
    }
}
