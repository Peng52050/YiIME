//! 交给 UI 线程执行的命令。

use yiime_platform::protocol::{Frame, ScreenRect};
use yiime_render::Mode;

use crate::dispatch::{
    CandidateMenu, KeyHintView, PanelFrame, RenderSettings, StatusView, TransientPopupView,
};

/// `UiCommand::Show` 携带的整帧数据（装箱避免枚举过胖）。
type ShowFrame = (
    std::sync::Arc<Frame>,
    Mode,
    ScreenRect,
    Option<KeyHintView>,
    u64,
);

/// 交给 UI 线程执行的命令。`Frame` 较大，装箱免得枚举过胖。
pub(super) enum UiCommand {
    /// 把候选窗口摆到组句矩形下方并按帧重绘；带着键位提示就在旁边贴上键盘。
    Show(Box<ShowFrame>),

    /// 收起候选窗口。
    Hide,

    /// 显示 / 更新符号面板；没有光标矩形时摆在鼠标旁。
    PanelShow(Box<(PanelFrame, Option<ScreenRect>)>),

    /// 收起符号面板。
    PanelHide,

    /// 显示 / 更新悬浮状态条。
    StatusShow(Box<StatusView>),

    /// 收起悬浮状态条。
    StatusHide,

    /// 独立更新系统托盘「逸」主控图标（不依赖悬浮状态条开关）。
    TraySync {
        enabled: bool,
        badge: String,
        tooltip: String,
    },

    /// `WBY.4`: 独立瞬态提示弹窗通道（脱离 `StatusShow`，豁免托盘点击 `ime_active = false`）。
    TransientPopup(Box<TransientPopupView>),

    /// 换画法（渲染器 / 字体）。
    Configure(RenderSettings),

    /// 在候选窗口上弹右键菜单。
    Menu(CandidateMenu),

    /// 弹出候选文本编辑框。
    TranslationEditor { offset: usize, current: String },

    /// 收起右键菜单。
    MenuClose,

    /// 空闲内存裁剪（清字形位图与整形缓存）。
    TrimIdle,
}
