//! 换页与前后翻：侧栏点一页、工具栏的前后箭头（按看过的页走，跟系统设置一样）。

use super::Settings;
use crate::library::Library;
use crate::message::FieldId;
use crate::page_id::PageId;
use crate::stats::Stats;

impl Settings {
    /// 换到 `page`：按需补存脏输入框、关掉临时状态，仅在脏标记或首次进入时读取磁盘数据（切页零冗余扫盘）。
    pub(super) fn open_page(&mut self, page: PageId) {
        // 仅提交实际发生过编辑的输入框，避免切页空转遍历全量 FieldId::ALL
        let dirty: Vec<FieldId> = self.dirty_fields.drain().collect();
        for id in dirty {
            self.commit(id);
        }
        self.page = page;
        self.recording = None;
        self.close_phrase();
        if matches!(page, PageId::Dictionaries | PageId::Candidates) && self.library_dirty {
            self.start_library_scan_async();
        }
        if page == PageId::Appearance && self.themes_dirty {
            self.start_themes_load_async();
        }
        if page == PageId::Model && self.octagram_dirty {
            self.refresh_octagram_status();
            self.octagram_dirty = false;
        }
        if page == PageId::Advanced && self.advanced_dirty {
            self.refresh_backup_snapshots();
            self.refresh_webdav_password_status();
            self.advanced_dirty = false;
        }
        if page == PageId::Input {
            if self.schemes_dirty {
                self.library.rescan_schemes_for(&self.config);
                self.refresh_scheme_dict_plan();
                self.schemes_dirty = false;
            } else if self.scheme_dict_plan.is_none() {
                self.refresh_scheme_dict_plan();
            }
        }
        if page == PageId::Stats && self.stats.is_none() {
            self.stats = Some(Stats::load(&self.config.general));
        }
        if page == PageId::Vocabulary && self.vocabulary.is_none() {
            self.open_vocabulary();
        }
    }

    /// 配置还原 / WebDAV 拉取 / 切换外部目录后统一置脏全部懒加载缓存与动态状态。
    pub(super) fn invalidate_all_caches(&mut self) {
        self.library_dirty = true;
        self.schemes_dirty = true;
        self.themes_dirty = true;
        self.octagram_dirty = true;
        self.advanced_dirty = true;
        self.search.index = None;
        self.dirty_deploy_rx = None;
        self.refresh_symbol_statuses();
        self.refresh_scheme_dict_plan();
    }

    /// 在后台线程异步扫描词库清单，避免切页时 UI 主线程出现「未响应」。
    pub(super) fn start_library_scan_async(&mut self) {
        if self.library_rx.is_some() {
            return;
        }
        let config = self.config.clone();
        let waker = self.waker.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        self.library_rx = Some(rx);
        std::thread::spawn(move || {
            let scanned = Library::scan_for(&config);
            let _ = tx.send(scanned);
            if let Some(waker) = waker {
                waker.wake();
            }
        });
    }

    /// 在后台线程异步加载 148+ 套外部主题，避免首次打开外观页时卡顿或「未响应」。
    pub(super) fn start_themes_load_async(&mut self) {
        if self.themes_rx.is_some() {
            return;
        }
        let themes_dir = crate::system::paths::themes_dir();
        let waker = self.waker.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        self.themes_rx = Some(rx);
        std::thread::spawn(move || {
            let loaded = yiime_render::ThemeLibrary::load(themes_dir.as_deref());
            let _ = tx.send(loaded);
            if let Some(waker) = waker {
                waker.wake();
            }
        });
    }

    /// 首次激活搜索框时按需预热未加载的动态元数据，避免冷启直搜漏掉外观/词库/模型/备份等条目。
    pub(super) fn ensure_loaded_for_search(&mut self) {
        if self.library_dirty {
            self.start_library_scan_async();
        }
        if self.schemes_dirty {
            self.library.rescan_schemes_for(&self.config);
            self.refresh_scheme_dict_plan();
            self.schemes_dirty = false;
        }
        if self.themes_dirty {
            self.start_themes_load_async();
        }
        if self.octagram_dirty {
            self.refresh_octagram_status();
            self.octagram_dirty = false;
        }
        if self.advanced_dirty {
            self.refresh_backup_snapshots();
            self.refresh_webdav_password_status();
            self.advanced_dirty = false;
        }
    }
}
