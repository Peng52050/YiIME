//! 按需 120 Hz ProMotion VSync 帧驱动器。
//!
//! macOS 14+ 绑定窗口的 `CADisplayLink`（`CAFrameRateRange` 请求 80–120 Hz）加入 `NSRunLoopCommonModes`；
//! macOS 13 回退到加入 `NSRunLoopCommonModes` 的高刷 `NSTimer`。无动画时立即暂停，让 ProMotion 降频且空闲零 CPU。

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSScreen, NSWindow};
use objc2_foundation::{NSObject, NSObjectProtocol, NSRunLoop, NSRunLoopCommonModes, NSTimer};
use objc2_quartz_core::{CACurrentMediaTime, CADisplayLink, CAFrameRateRange};

#[derive(Default)]
pub struct DisplayLinkDriver {
    link: Option<Retained<CADisplayLink>>,
    fallback_timer: Option<Retained<NSTimer>>,
    target: Option<Retained<DisplayLinkTarget>>,
    active: bool,
}

impl DisplayLinkDriver {
    /// 窗口是否正挂在屏幕上，可由显示器 VSync 驱动。
    pub fn can_drive(&self, window: &NSWindow) -> bool {
        window.screen().is_some()
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    /// 当前单调时钟（秒），与 `CADisplayLink.targetTimestamp` 同源。
    pub fn now() -> f64 {
        CACurrentMediaTime()
    }

    /// 开启或恢复帧驱动；首次在 macOS 14+ 绑定到 `window` 的 `CADisplayLink`。
    pub fn start(&mut self, mtm: MainThreadMarker, window: &NSWindow) {
        self.active = true;
        if supports_window_display_link(window) {
            if self.link.is_none() {
                self.attach_display_link(mtm, window);
            }
            if let Some(link) = &self.link {
                update_frame_rate(link, window, mtm);
                link.setPaused(false);
            }
            return;
        }
        if self.fallback_timer.is_some() {
            return;
        }
        let target = self
            .target
            .get_or_insert_with(|| DisplayLinkTarget::new(mtm))
            .clone();
        let fps = max_refresh_rate(window, mtm);
        // SAFETY: `onTimer:` 由 DisplayLinkTarget 实现并加入主 RunLoop 通用模式。
        let timer = unsafe {
            let timer = NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(
                1.0 / fps,
                &target,
                sel!(onTimer:),
                None,
                true,
            );
            NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
            timer
        };
        self.fallback_timer = Some(timer);
    }

    /// 暂停驱动（保留 `CADisplayLink` 复用，避免每次按键重建链路）。
    pub fn pause(&mut self) {
        self.active = false;
        if let Some(link) = &self.link {
            link.setPaused(true);
        }
        if let Some(timer) = self.fallback_timer.take() {
            timer.invalidate();
        }
    }

    /// 彻底销毁链路（面板隐藏完成或换新面板前调用）。
    pub fn invalidate(&mut self) {
        self.active = false;
        if let Some(link) = self.link.take() {
            link.invalidate();
        }
        if let Some(timer) = self.fallback_timer.take() {
            timer.invalidate();
        }
    }

    /// 换新面板或切屏后重绑 `CADisplayLink` 并刷新目标帧率。
    pub fn rebind(&mut self, mtm: MainThreadMarker, window: &NSWindow) {
        let was_active = self.active;
        self.invalidate();
        if was_active {
            self.start(mtm, window);
        }
    }

    fn attach_display_link(&mut self, mtm: MainThreadMarker, window: &NSWindow) {
        let target = self
            .target
            .get_or_insert_with(|| DisplayLinkTarget::new(mtm))
            .clone();
        // SAFETY: 运行时已通过 respondsToSelector 确认窗口支持 displayLinkWithTarget:selector:。
        let link = unsafe {
            let link = window.displayLinkWithTarget_selector(&target, sel!(onDisplayLink:));
            link.addToRunLoop_forMode(&NSRunLoop::mainRunLoop(), NSRunLoopCommonModes);
            link
        };
        link.setPaused(true);
        self.link = Some(link);
    }
}

impl Drop for DisplayLinkDriver {
    fn drop(&mut self) {
        self.invalidate();
    }
}

fn supports_window_display_link(window: &NSWindow) -> bool {
    window.respondsToSelector(sel!(displayLinkWithTarget:selector:))
}

fn max_refresh_rate(window: &NSWindow, mtm: MainThreadMarker) -> f64 {
    let fps = window
        .screen()
        .or_else(|| NSScreen::mainScreen(mtm))
        .map_or(120, |screen| screen.maximumFramesPerSecond());
    (fps.max(60) as f64).min(240.0)
}

fn update_frame_rate(link: &CADisplayLink, window: &NSWindow, mtm: MainThreadMarker) {
    let max_fps = max_refresh_rate(window, mtm) as f32;
    let min_fps = 80.0_f32.min(max_fps);
    link.setPreferredFrameRateRange(CAFrameRateRange::new(min_fps, max_fps, max_fps));
}

define_class!(
    // SAFETY: NSObject 允许子类化；没有实现 Drop。
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ()]
    struct DisplayLinkTarget;

    impl DisplayLinkTarget {
        #[unsafe(method(onDisplayLink:))]
        fn on_display_link(&self, link: &CADisplayLink) {
            let timestamp = link.targetTimestamp();
            let _ = crate::imk::catch_panic("display_link", || {
                crate::host::step_window_animation(timestamp);
            });
        }

        #[unsafe(method(onTimer:))]
        fn on_timer(&self, _timer: Option<&AnyObject>) {
            let timestamp = CACurrentMediaTime();
            let _ = crate::imk::catch_panic("display_link_timer", || {
                crate::host::step_window_animation(timestamp);
            });
        }
    }

    unsafe impl NSObjectProtocol for DisplayLinkTarget {}
);

impl DisplayLinkTarget {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = mtm.alloc::<Self>().set_ivars(());
        // SAFETY: NSObject 的 init。
        unsafe { msg_send![super(this), init] }
    }
}
