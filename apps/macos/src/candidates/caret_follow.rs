//! 候选窗口可见期间的 30Hz 光标轮询定时器：宿主滚动或拖动窗口时让面板平滑跟过去，隐藏后立即停止不占 CPU。

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_foundation::{NSObject, NSObjectProtocol, NSTimer};

/// 轮询周期（30Hz，与 Hime macOS 候选窗的 `caretPollInterval = 1/30` 一致）。
const POLL_INTERVAL_SECS: f64 = 1.0 / 30.0;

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
            NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
                POLL_INTERVAL_SECS,
                &target,
                sel!(tick:),
                None,
                true,
            )
        };
        self.timer = Some(timer);
    }

    pub fn stop(&mut self) {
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
            crate::imk::poll_caret();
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
