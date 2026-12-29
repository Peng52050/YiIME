use super::{IndicatorMenu, StatusView, TransientPopupView};

/// 状态条输出端。Router 在工人线程上调，窗口在 UI 线程上，故要 `Send`。
pub trait StatusSink: Send {
    fn show_status(&self, view: StatusView);

    fn hide_status(&self);

    /// 同步独立系统托盘通知区「逸」字主控图标（与悬浮状态条显隐解耦）。
    fn sync_tray(&self, _enabled: bool, _badge: String, _tooltip: String) {}

    /// `WBY.4`: 独立瞬态提示弹窗（脱离 `StatusShow`，豁免 `ime_active = false` 与状态条开关）。
    fn show_transient_popup(&self, _view: TransientPopupView) {}

    /// 记录一次来自前台逸码 DLL 的活跃信号（单调递增序号）；UI 线程据此判断切窗后新前台是否仍在用逸码。
    fn note_ime_activity(&self, _seq: u64) {}

    /// 弹出任务栏「中 / 英」图标右键菜单（在 Server 进程的独立线程里跑，不阻塞工人线程与主 UI 线程）。
    fn show_indicator_menu(&self, _menu: IndicatorMenu) {}

    /// 起设置程序（任务栏图标右键菜单用；悬浮条上的齿轮在 UI 线程直接起）。
    fn open_settings(&self) {}

    /// 起旧版设置程序（右键菜单的「旧版设置」）。
    fn open_legacy_settings(&self) {}

    /// 用浏览器打开下载页（右键菜单的「有新版本」）。
    fn open_download(&self) {}
}

/// 不画状态条的空实现。
pub struct NoopStatusSink;

impl StatusSink for NoopStatusSink {
    fn show_status(&self, _view: StatusView) {}

    fn hide_status(&self) {}
}
