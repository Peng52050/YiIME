//! 候选窗底层非激活 NSPanel：覆写 `constrainFrameRect:toScreen:` 允许透明投影留边贴近屏幕边缘，
//! 并配置全屏 Space 共存与弹窗层级。

use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSPanel, NSScreen, NSView, NSWindowCollectionBehavior,
    NSWindowLevel, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};

/// `kCGPopUpMenuWindowLevel`：浮在普通窗口和浮动面板之上，与系统输入法候选框同级。
pub(crate) const POPUP_MENU_LEVEL: NSWindowLevel = 101;

pub(super) struct CandidatePanelIvars;

define_class!(
    // SAFETY: NSPanel 允许子类化；没有实现 Drop。
    #[unsafe(super(NSPanel))]
    #[thread_kind = MainThreadOnly]
    #[ivars = CandidatePanelIvars]
    pub(super) struct CandidatePanel;

    impl CandidatePanel {
        /// 保留透明投影留边，即使可见卡片紧贴菜单栏、Dock 或屏幕边缘也不被系统强行推离光标；
        /// 可见卡片矩形已由 `place_in_screen` 严格约束在屏幕可见区内。
        #[unsafe(method(constrainFrameRect:toScreen:))]
        fn constrain_frame_rect_to_screen(
            &self,
            frame_rect: NSRect,
            _screen: Option<&NSScreen>,
        ) -> NSRect {
            frame_rect
        }

        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key_window(&self) -> bool {
            false
        }

        #[unsafe(method(canBecomeMainWindow))]
        fn can_become_main_window(&self) -> bool {
            false
        }
    }
);

/// 建一块自定义非激活面板并装入透明画布视图。
pub(super) fn build_panel(mtm: MainThreadMarker, view: &NSView) -> Retained<CandidatePanel> {
    let this = mtm.alloc::<CandidatePanel>().set_ivars(CandidatePanelIvars);
    let rect = NSRect::new(NSPoint::ZERO, NSSize::new(200.0, 100.0));
    let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
    // SAFETY: 调用父类 NSPanel 的指定初始化方法。
    let panel: Retained<CandidatePanel> = unsafe {
        msg_send![
            super(this),
            initWithContentRect: rect,
            styleMask: style,
            backing: NSBackingStoreType::Buffered,
            defer: false,
        ]
    };
    panel.setOpaque(false);
    panel.setBackgroundColor(Some(&NSColor::clearColor()));
    panel.setHasShadow(false);
    panel.setBecomesKeyOnlyIfNeeded(true);
    panel.setIgnoresMouseEvents(false);
    panel.setHidesOnDeactivate(false);
    panel.setMovable(false);
    panel.setCollectionBehavior(collection_behavior());
    // 不要 setFloatingPanel(true)：它会把层级降回 NSFloatingWindowLevel（3），全屏 Space 里会看不见；层级最后设。
    panel.setLevel(POPUP_MENU_LEVEL);
    panel.setContentView(Some(view));
    panel
}

/// 面板的 Space 归属：出现在所有 Space 上、能与全屏应用同处一个 Space、Mission Control 里不动。
pub(crate) fn collection_behavior() -> NSWindowCollectionBehavior {
    NSWindowCollectionBehavior::CanJoinAllSpaces
        | NSWindowCollectionBehavior::FullScreenAuxiliary
        | NSWindowCollectionBehavior::Stationary
}
