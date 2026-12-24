//! 候选窗的系统材质：按每帧的 [`MaterialBacking`] 给窗口开 / 关亚克力与 DWM 圆角。

use std::cell::Cell;
use std::sync::atomic::{AtomicU8, Ordering};

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{
    DWM_WINDOW_CORNER_PREFERENCE, DWMWA_BORDER_COLOR, DWMWA_COLOR_DEFAULT, DWMWA_COLOR_NONE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DEFAULT, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows::core::Result;
use yiime_render::MaterialBacking;

use super::accent::{self, ACCENT_BLURBEHIND, ACCENT_DISABLED};
use super::transparency_enabled;

/// 浅色毛玻璃着色（`0xAABBGGRR`）：70% 白（WCAG AA 最坏背景验算下限）。
const LIGHT_TINT: u32 = 0xB3F6_F6F8;

/// 深色毛玻璃着色（`0xAABBGGRR`）：75% 深灰（WCAG AA 最坏背景验算下限）。
const DARK_TINT: u32 = 0xBF24_2428;

/// 缓存 `environment_allows_glass()` 结果（0 = 未探测, 1 = 禁, 2 = 允），
/// 避免每次击键调用 `SystemParametersInfoW` + `GetSystemPowerStatus`；由 `WM_SETTINGCHANGE` / `WM_POWERBROADCAST` 失效。
static GLASS_ENV_CACHE: AtomicU8 = AtomicU8::new(0);

pub(in crate::ui) fn invalidate_glass_env_cache() {
    GLASS_ENV_CACHE.store(0, Ordering::Relaxed);
}

/// 探测系统当前是否适合启用毛玻璃（排除透明关闭、高对比度、远程桌面、省电模式）。
fn environment_allows_glass() -> bool {
    match GLASS_ENV_CACHE.load(Ordering::Relaxed) {
        1 => return false,
        2 => return true,
        _ => {}
    }
    let allowed = probe_environment_allows_glass();
    GLASS_ENV_CACHE.store(if allowed { 2 } else { 1 }, Ordering::Relaxed);
    allowed
}

fn probe_environment_allows_glass() -> bool {
    if !transparency_enabled() {
        return false;
    }
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, SM_REMOTESESSION, SPI_GETHIGHCONTRAST, SystemParametersInfoW,
    };
    unsafe {
        // 远程桌面默认不绘制实时模糊
        if GetSystemMetrics(SM_REMOTESESSION) != 0 {
            return false;
        }
        // 高对比度模式必须退回实底色
        let mut hc = HIGHCONTRASTW {
            cbSize: size_of::<HIGHCONTRASTW>() as u32,
            ..Default::default()
        };
        if SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cbSize,
            Some((&raw mut hc).cast()),
            Default::default(),
        )
        .is_ok()
            && (hc.dwFlags & HCF_HIGHCONTRASTON).0 != 0
        {
            return false;
        }
        // 节电模式退回实底色降耗
        let mut power = SYSTEM_POWER_STATUS::default();
        if GetSystemPowerStatus(&mut power).is_ok() && power.SystemStatusFlag == 1 {
            return false;
        }
    }
    true
}

pub(in crate::ui) struct Backdrop {
    hwnd: HWND,

    /// 系统垫得了：DWM 认窗口圆角（Windows 11 起）且有亚克力；垫失败过一次就当垫不了。
    capable: Cell<bool>,

    /// 正垫着的亚克力状态（是不是深色、不透明度百分比）；`None` 没垫。
    applied: Cell<Option<(bool, u8)>>,
}

impl Backdrop {
    /// 探测系统当前是否适合垫圆角模糊：Win11（DWM 支持原生圆角）+ `SetWindowCompositionAttribute` 可用；
    /// Win10 无原生圆角时禁用系统模糊，防止直角模糊溢出圆角卡片（`WBA.2`）。
    pub(in crate::ui) fn new(hwnd: HWND) -> Self {
        let corner = set_corner(hwnd, DWMWCP_DEFAULT);
        let capable = corner.is_ok() && accent::available();
        tracing::info!(
            capable,
            dwm_round = corner.is_ok(),
            "candidate window material backdrop probed"
        );
        Self {
            hwnd,
            capable: Cell::new(capable),
            applied: Cell::new(None),
        }
    }

    /// 这一帧能不能垫：系统支持且满足全部 6 项视觉/功耗条件（未关透明、非高对比度、非远程桌面、非省电）。
    pub(in crate::ui) fn supported(&self) -> bool {
        self.capable.get() && environment_allows_glass()
    }

    /// 按这一帧垫或撤材质。`dark` 是候选窗这一帧用的外观；主题锁定了外观时听主题的。
    /// `opacity_pct` 是 20–95 的玻璃不透明度百分比。
    pub(in crate::ui) fn update(
        &self,
        material: Option<MaterialBacking>,
        dark: bool,
        opacity_pct: u8,
    ) {
        let opacity_pct = opacity_pct.clamp(20, 95);
        let wanted = material.map(|backing| (backing.locked_dark.unwrap_or(dark), opacity_pct));
        if wanted == self.applied.get() {
            return;
        }
        self.applied.set(wanted);
        let result = match wanted {
            Some((dark, pct)) => self.apply(dark, pct),
            None => self.remove(),
        };
        if let Err(error) = result {
            tracing::warn!(%error, ?wanted, "failed to update candidate window backdrop");
            // 这一帧已按有材质画成透明底：撤干净，之后都画不透明底
            if wanted.is_some() {
                self.capable.set(false);
                self.applied.set(None);
                let _ = self.remove();
            }
        }
    }

    fn apply(&self, dark: bool, opacity_pct: u8) -> Result<()> {
        let _ = set_corner(self.hwnd, DWMWCP_ROUND);
        // 边框交给主题的描边，DWM 自己的那道灰边与之重叠会显得发虚
        let _ = set_border(self.hwnd, DWMWA_COLOR_NONE);
        let default_tint = if dark { DARK_TINT } else { LIGHT_TINT };
        let alpha = (u32::from(opacity_pct) * 255 / 100).clamp(0x59, 0xF5);
        let tint = if opacity_pct == 0 {
            default_tint
        } else {
            (alpha << 24) | (default_tint & 0x00FF_FFFF)
        };
        if !accent::set(self.hwnd, ACCENT_BLURBEHIND, tint) {
            return Err(windows::core::Error::from_thread());
        }
        Ok(())
    }

    fn remove(&self) -> Result<()> {
        accent::set(self.hwnd, ACCENT_DISABLED, 0);
        let _ = set_border(self.hwnd, DWMWA_COLOR_DEFAULT);
        let _ = set_corner(self.hwnd, DWMWCP_DEFAULT);
        Ok(())
    }
}

fn set_corner(hwnd: HWND, preference: DWM_WINDOW_CORNER_PREFERENCE) -> Result<()> {
    // SAFETY: 传进去的是栈上 4 字节的枚举值
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const preference).cast(),
            size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        )
    }
}

fn set_border(hwnd: HWND, color: u32) -> Result<()> {
    // SAFETY: 同上，4 字节 COLORREF
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            (&raw const color).cast(),
            size_of::<u32>() as u32,
        )
    }
}
