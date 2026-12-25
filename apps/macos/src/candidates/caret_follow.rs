//! 候选窗口可见期间的 30 Hz 光标轮询定时器与动画收尾后的画布回收定时器。
//!
//! 两个定时器都挂在 `NSRunLoopCommonModes`，在宿主滚动或拖动窗口期间也不会停顿；窗口隐藏后立即停止。

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_foundation::{NSObject, NSObjectProtocol, NSRunLoop, NSRunLoopCommonModes, NSTimer};

/// 轮询周期（30 Hz，与 Hime macOS 候选窗一致），低开销跨进程采样再交 120 Hz 弹簧平滑滑行。
const POLL_INTERVAL_SECS: f64 = 1.0 / 30.0;

/// 定时器节能容差（8 ms），减少主线程唤醒抖动。
const POLL_TOLERANCE_SECS: f64 = 0.008;

/// 动画全部收敛后回收透明扩容画布的延时（秒），避免连续击键期间反复缩扩。
const SHRINK_DELAY_SECS: f64 = 0.35;

#[derive(Default)]
pub struct CaretFollowTimer {
    timer: Option<Retained<NSTimer>>,
}

impl CaretFollowTimer {
    pub fn start(&mut self, mtm: MainThreadMarker) {
        if self.timer.is_some() {
            return;
        }
        let target = CaretFollowTicker::new(mtm);
        // SAFETY: 选择子 `tick:` 由 CaretFollowTicker 实现。
        let timer = unsafe {
            let timer = NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(
                POLL_INTERVAL_SECS,
                &target,
                sel!(tick:),
                None,
                true,
            );
            timer.setTolerance(POLL_TOLERANCE_SECS);
            NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
            timer
        };
        self.timer = Some(timer);
    }

    pub fn stop(&mut self) {
        if let Some(timer) = self.timer.take() {
            timer.invalidate();
        }
    }
}

/// 一次性延时回收定时器：所有动画静止 350 ms 后把透明扩容画布收紧到当前卡片尺寸。
#[derive(Default)]
pub struct CanvasShrinkTimer {
    timer: Option<Retained<NSTimer>>,
}

impl CanvasShrinkTimer {
    pub fn schedule(&mut self, mtm: MainThreadMarker) {
        if self.timer.is_some() {
            return;
        }
        let target = CanvasShrinkTicker::new(mtm);
        // SAFETY: 选择子 `fire:` 由 CanvasShrinkTicker 实现。
        let timer = unsafe {
            let timer = NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(
                SHRINK_DELAY_SECS,
                &target,
                sel!(fire:),
                None,
                false,
            );
            NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
            timer
        };
        self.timer = Some(timer);
    }

    pub fn cancel(&mut self) {
        if let Some(timer) = self.timer.take() {
            timer.invalidate();
        }
    }
}

define_class!(
    // SAFETY: NSObject 允许子类化；没有实现 Drop。
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ()]
    struct CaretFollowTicker;

    impl CaretFollowTicker {
        #[unsafe(method(tick:))]
        fn tick(&self, _timer: Option<&AnyObject>) {
            let _ = crate::imk::catch_panic("caret_follow", || {
                crate::imk::poll_caret();
            });
        }
    }

    unsafe impl NSObjectProtocol for CaretFollowTicker {}
);

impl CaretFollowTicker {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = mtm.alloc::<Self>().set_ivars(());
        // SAFETY: NSObject 的指定初始化方法。
        unsafe { msg_send![super(this), init] }
    }
}

define_class!(
    // SAFETY: NSObject 允许子类化；没有实现 Drop。
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ()]
    struct CanvasShrinkTicker;

    impl CanvasShrinkTicker {
        #[unsafe(method(fire:))]
        fn fire(&self, _timer: Option<&AnyObject>) {
            let _ = crate::imk::catch_panic("canvas_shrink", || {
                crate::host::collapse_window_canvas();
            });
        }
    }

    unsafe impl NSObjectProtocol for CanvasShrinkTicker {}
);

impl CanvasShrinkTicker {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = mtm.alloc::<Self>().set_ivars(());
        // SAFETY: NSObject 的指定初始化方法。
        unsafe { msg_send![super(this), init] }
    }
}
