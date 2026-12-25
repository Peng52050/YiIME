//! 候选窗定位与屏幕边界约束：贴光标下方/上方、防出屏、光标缺失兜底与竖排倒排判断。

use objc2::MainThreadMarker;
use objc2_app_kit::{NSEvent, NSScreen};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use yiime_platform::LayoutMode;

use super::CandidateWindow;

/// 候选窗口与光标行之间的间隙。
const CARET_GAP: f64 = 4.0;

/// 应用给不出光标位置时，拿鼠标位置当光标，按这个高度算一行。
const FALLBACK_LINE_HEIGHT: f64 = 16.0;

impl CandidateWindow {
    /// 内容区左下角坐标与是否落在了光标上方：贴在光标行下方；下方放不下放上方；不出光标所在的那块屏幕。
    pub(super) fn place(&self, size: NSSize, anchor: NSRect) -> (NSPoint, bool) {
        let (anchor, screen) = self.caret(anchor);
        place_in_screen(size, anchor, screen)
    }

    /// 应用给得出光标就用它并记下；给不出时沿用这一段记下的，一段里第一次就给不出才用鼠标位置，同样记下。
    pub(super) fn steady_anchor(&mut self, anchor: NSRect) -> NSRect {
        let known = !(anchor.size.height == 0.0 && anchor.origin == NSPoint::ZERO)
            && screen_containing(self.mtm, anchor.origin).is_some();
        let anchor = match (known, self.last_anchor) {
            (true, _) => anchor,
            (false, Some(last)) => last,
            (false, None) => NSRect::new(
                NSEvent::mouseLocation(),
                NSSize::new(0.0, FALLBACK_LINE_HEIGHT),
            ),
        };
        self.last_anchor = Some(anchor);
        anchor
    }

    /// 光标行与它所在屏幕的可见区域。光标矩形是零或落在所有屏幕之外时以鼠标位置为准。
    pub(super) fn caret(&self, anchor: NSRect) -> (NSRect, NSRect) {
        match screen_containing(self.mtm, anchor.origin) {
            Some(screen) if !(anchor.size.height == 0.0 && anchor.origin == NSPoint::ZERO) => {
                (anchor, screen)
            }
            _ => {
                let mouse = NSEvent::mouseLocation();
                let anchor = NSRect::new(mouse, NSSize::new(0.0, FALLBACK_LINE_HEIGHT));
                (
                    anchor,
                    screen_containing(self.mtm, mouse)
                        .unwrap_or_else(|| main_screen_or_anywhere(self.mtm)),
                )
            }
        }
    }
}

/// 包含 `point` 的那块屏幕的可见区域；哪块都不包含返回 `None`。
pub(super) fn screen_containing(mtm: MainThreadMarker, point: NSPoint) -> Option<NSRect> {
    let screens = NSScreen::screens(mtm);
    let hit = screens.iter().find(|screen| {
        let frame = screen.frame();
        point.x >= frame.origin.x
            && point.x < frame.origin.x + frame.size.width
            && point.y >= frame.origin.y
            && point.y < frame.origin.y + frame.size.height
    });
    hit.map(|screen| screen.visibleFrame())
}

/// 主屏的可见区域；连主屏都没有时不限制。
fn main_screen_or_anywhere(mtm: MainThreadMarker) -> NSRect {
    NSScreen::mainScreen(mtm)
        .map(|s| s.visibleFrame())
        .unwrap_or_else(|| {
            NSRect::new(
                NSPoint::new(f64::MIN / 2.0, f64::MIN / 2.0),
                NSSize::new(f64::MAX, f64::MAX),
            )
        })
}

/// 在给定屏幕可见区域内放置内容区，返回左下角坐标及窗口是否位于光标上方。
fn place_in_screen(size: NSSize, anchor: NSRect, screen: NSRect) -> (NSPoint, bool) {
    let min_x = screen.origin.x;
    let max_x = (screen.origin.x + screen.size.width - size.width).max(min_x);
    let x = anchor.origin.x.clamp(min_x, max_x);
    let below = anchor.origin.y - CARET_GAP - size.height;
    let above = anchor.origin.y + anchor.size.height + CARET_GAP;
    let top = screen.origin.y + screen.size.height;
    let y = if below >= screen.origin.y {
        below
    } else if above + size.height <= top {
        above
    } else {
        // 上下都放不下（屏幕很矮或窗口很高）：贴屏幕底边，宁可盖住光标也别出屏
        screen.origin.y
    };
    let max_y = (top - size.height).max(screen.origin.y);
    let y = y.clamp(screen.origin.y, max_y);
    let placed_above = y >= anchor.origin.y + anchor.size.height;
    (NSPoint::new(x, y), placed_above)
}

/// 只有在开关启用、竖排、不是符号面板、且窗口放到了光标上方时，候选才倒着排（#293）。
pub(super) fn should_reverse_above(
    enabled: bool,
    layout: LayoutMode,
    is_panel: bool,
    placed_above: bool,
) -> bool {
    enabled && layout == LayoutMode::Vertical && !is_panel && placed_above
}

#[cfg(test)]
mod tests {
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    use yiime_platform::LayoutMode;

    use super::{CARET_GAP, place_in_screen, should_reverse_above};

    #[test]
    fn places_below_when_space_allows_and_above_near_bottom() {
        let screen = NSRect::new(NSPoint::new(0.0, 40.0), NSSize::new(1440.0, 860.0));
        let size = NSSize::new(220.0, 200.0);

        let high_anchor = NSRect::new(NSPoint::new(300.0, 500.0), NSSize::new(2.0, 20.0));
        let (below_pos, below_above) = place_in_screen(size, high_anchor, screen);
        assert!(!below_above);
        assert_eq!(below_pos.y, 500.0 - CARET_GAP - 200.0);

        let low_anchor = NSRect::new(NSPoint::new(300.0, 100.0), NSSize::new(2.0, 20.0));
        let (above_pos, is_above) = place_in_screen(size, low_anchor, screen);
        assert!(is_above);
        assert_eq!(above_pos.y, 100.0 + 20.0 + CARET_GAP);
    }

    #[test]
    fn tight_screen_fallback_is_not_treated_as_above_cursor() {
        let screen = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(800.0, 260.0));
        let size = NSSize::new(220.0, 200.0);
        let anchor = NSRect::new(NSPoint::new(100.0, 120.0), NSSize::new(2.0, 20.0));
        let (pos, is_above) = place_in_screen(size, anchor, screen);
        assert_eq!(pos.y, 0.0);
        assert!(!is_above);
    }

    #[test]
    fn reverse_above_requires_enabled_vertical_candidate_list_above_cursor() {
        assert!(should_reverse_above(
            true,
            LayoutMode::Vertical,
            false,
            true
        ));
        assert!(!should_reverse_above(
            false,
            LayoutMode::Vertical,
            false,
            true
        ));
        assert!(!should_reverse_above(
            true,
            LayoutMode::Horizontal,
            false,
            true
        ));
        assert!(!should_reverse_above(
            true,
            LayoutMode::Vertical,
            true,
            true
        ));
        assert!(!should_reverse_above(
            true,
            LayoutMode::Vertical,
            false,
            false
        ));
    }
}
