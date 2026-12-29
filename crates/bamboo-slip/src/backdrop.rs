//! 窗口背后的系统材质：窗口里没盖满（半透明）的地方透出系统画的模糊底。由 [`crate::WindowOptions::backdrop`] 要，
//! 使用方先用 [`Backdrop::available`] 判断，拿不到时底色画成不透明的。
//!
//! 运行期四档热切换由 [`BackdropMode`] 与 [`crate::WindowCommand::SetBackdrop`] 提供：
//! - `acrylic`：Win11 `DWMSBT_TRANSIENTWINDOW(3)`，Win10 回退 `SetWindowCompositionAttribute`。
//! - `mica`：Win11 `DWMSBT_MAINWINDOW(2)`。
//! - `translucent`：`DwmExtendFrameIntoClientArea(-1)` + 纯 Alpha 透传（系统关闭透明效果时仍可用）。
//! - `solid`：不透明实心回退（RDP / 高对比度模式自动回退至此）。

/// 哪种材质。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backdrop {
    /// 主窗口的底：Windows 11 的 Mica，macOS 的侧栏毛玻璃（`NSVisualEffectView`）。
    Window,

    /// 临时浮起的面板：Windows 11 的亚克力（Win10 1803+ 经 `SetWindowCompositionAttribute` 回退）；macOS 不支持。
    Transient,
}

/// 四档设置窗背景材质，支持运行期免重启热切换。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BackdropMode {
    /// 亚克力毛玻璃（默认推荐）。
    #[default]
    Acrylic,
    /// 云母柔光。
    Mica,
    /// 纯透琉璃（纯 Alpha 透传，不依赖系统「透明效果」开关）。
    Translucent,
    /// 经典实心（RDP / 高对比度自动回退）。
    Solid,
}

impl BackdropMode {
    pub const ALL: [Self; 4] = [Self::Acrylic, Self::Mica, Self::Translucent, Self::Solid];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Acrylic => "acrylic",
            Self::Mica => "mica",
            Self::Translucent => "translucent",
            Self::Solid => "solid",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "mica" => Self::Mica,
            "translucent" => Self::Translucent,
            "solid" => Self::Solid,
            _ => Self::Acrylic,
        }
    }

    /// 转换为建窗时的初始 [`Backdrop`] 提示。
    pub const fn to_backdrop(self) -> Option<Backdrop> {
        match self {
            Self::Acrylic | Self::Translucent => Some(Backdrop::Transient),
            Self::Mica => Some(Backdrop::Window),
            Self::Solid => None,
        }
    }

    /// 纯函数环境判定：便于单测覆盖 Win11 / Win10 / 关透明 / RDP / 高对比度全部回退分支。
    pub const fn resolve_with(
        self,
        build: Option<u32>,
        transparency_enabled: bool,
        remote_session: bool,
        high_contrast: bool,
        has_wca: bool,
    ) -> Self {
        if remote_session || high_contrast {
            return Self::Solid;
        }
        match self {
            Self::Solid => Self::Solid,
            // 纯透琉璃不依赖系统「透明效果」开关，只要求 DWM 会话正常（非 RDP / 非高对比度）。
            Self::Translucent => match build {
                Some(_) => Self::Translucent,
                None => Self::Solid,
            },
            Self::Mica => match build {
                Some(b) if b >= 22621 && transparency_enabled => Self::Mica,
                _ => Self::Solid,
            },
            Self::Acrylic => match build {
                Some(b) if b >= 22621 && transparency_enabled => Self::Acrylic,
                Some(b) if b >= 17134 && transparency_enabled && has_wca => Self::Acrylic,
                _ => Self::Solid,
            },
        }
    }

    /// 结合当前运行环境解析真正生效的材质。
    pub fn resolve_effective(self) -> Self {
        #[cfg(target_os = "windows")]
        {
            self.resolve_with(
                crate::appearance::read_build(),
                crate::appearance::read_transparency() != Some(0),
                crate::appearance::read_remote_session(),
                crate::appearance::read_high_contrast(),
                wca_available(),
            )
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = self;
            Self::Solid
        }
    }

    /// 当前系统环境下请求该材质能否直接生效（`Solid` 始终可用）。
    pub fn available(self) -> bool {
        self == Self::Solid || self.resolve_effective() == self
    }
}

impl Backdrop {
    /// 系统支持这种材质，用户也没关「透明效果」（Windows）/「减少透明度」（macOS）。
    /// Windows 在 RDP 或高对比度模式下自动禁用系统模糊；亚克力优先支持 Win11 22H2+，
    /// Win10 1803+ 经 `SetWindowCompositionAttribute` 回退。
    pub fn available(self) -> bool {
        #[cfg(target_os = "windows")]
        {
            match self {
                Self::Transient => BackdropMode::Acrylic.available(),
                Self::Window => BackdropMode::Mica.available(),
            }
        }
        #[cfg(target_os = "macos")]
        {
            use objc2_app_kit::NSWorkspace;

            self == Self::Window
                && !NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceTransparency()
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            let _ = self;
            false
        }
    }
}

#[cfg(all(target_os = "windows", feature = "host"))]
mod wca {
    use std::ffi::c_void;
    use std::sync::OnceLock;

    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    use windows::core::{BOOL, s, w};

    const WCA_ACCENT_POLICY: u32 = 19;
    pub(super) const ACCENT_DISABLED: u32 = 0;
    pub(super) const ACCENT_ENABLE_ACRYLICBLURBEHIND: u32 = 4;

    #[repr(C)]
    struct AccentPolicy {
        accent_state: u32,
        accent_flags: u32,
        gradient_color: u32,
        animation_id: u32,
    }

    #[repr(C)]
    struct WindowCompositionAttribData {
        attrib: u32,
        pv_data: *mut c_void,
        cb_data: usize,
    }

    type SetWindowCompositionAttributeFn =
        unsafe extern "system" fn(HWND, *mut WindowCompositionAttribData) -> BOOL;

    fn entry() -> Option<SetWindowCompositionAttributeFn> {
        static ENTRY: OnceLock<Option<SetWindowCompositionAttributeFn>> = OnceLock::new();
        *ENTRY.get_or_init(|| {
            // SAFETY: user32 随进程常驻，签名按系统导出原型匹配。
            unsafe {
                let user32 = GetModuleHandleW(w!("user32.dll")).ok()?;
                let addr = GetProcAddress(user32, s!("SetWindowCompositionAttribute"))?;
                Some(std::mem::transmute::<
                    unsafe extern "system" fn() -> isize,
                    SetWindowCompositionAttributeFn,
                >(addr))
            }
        })
    }

    pub(super) fn available() -> bool {
        entry().is_some()
    }

    pub(super) fn set(hwnd: HWND, state: u32, flags: u32, color: u32) -> bool {
        let Some(func) = entry() else {
            return false;
        };
        let mut policy = AccentPolicy {
            accent_state: state,
            accent_flags: flags,
            gradient_color: color,
            animation_id: 0,
        };
        let mut data = WindowCompositionAttribData {
            attrib: WCA_ACCENT_POLICY,
            pv_data: (&raw mut policy).cast(),
            cb_data: size_of::<AccentPolicy>(),
        };
        // SAFETY: data 指向栈上 policy，调用期间有效。
        unsafe { func(hwnd, &mut data) }.as_bool()
    }
}

#[cfg(target_os = "windows")]
fn wca_available() -> bool {
    #[cfg(feature = "host")]
    {
        wca::available()
    }
    #[cfg(not(feature = "host"))]
    {
        false
    }
}

/// 在 Windows 窗口句柄上运行期热切换四档背景材质，返回实际生效的档位。
#[cfg(all(target_os = "windows", feature = "host"))]
pub(crate) fn apply_win32(
    window: &winit::window::Window,
    requested: BackdropMode,
    opacity_pct: u8,
    dark: bool,
    has_custom_titlebar: bool,
) -> BackdropMode {
    use std::ffi::c_void;

    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DWM_SYSTEMBACKDROP_TYPE, DWMSBT_MAINWINDOW, DWMSBT_NONE, DWMSBT_TRANSIENTWINDOW,
        DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmExtendFrameIntoClientArea,
        DwmSetWindowAttribute,
    };
    use windows::Win32::UI::Controls::MARGINS;
    use windows::core::BOOL;
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let Ok(handle) = window.window_handle() else {
        return BackdropMode::Solid;
    };
    let hwnd = match handle.as_raw() {
        RawWindowHandle::Win32(raw) => HWND(raw.hwnd.get() as *mut c_void),
        _ => return BackdropMode::Solid,
    };

    let build = crate::appearance::read_build();
    let on_win11 = build >= Some(22621);
    let mut effective = requested.resolve_effective();

    // 同步深浅色标题栏/材质偏好
    let use_dark = BOOL::from(dark);
    // SAFETY: use_dark 位于栈上且大小与 BOOL 一致。
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const use_dark).cast(),
            size_of::<BOOL>() as u32,
        )
    };

    // 非 Win10 Acrylic 路径先撤掉可能残留的 WCA 效果
    let use_win10_acrylic = effective == BackdropMode::Acrylic && !on_win11;
    if !use_win10_acrylic && wca::available() {
        let _ = wca::set(hwnd, wca::ACCENT_DISABLED, 0, 0);
    }

    if use_win10_acrylic {
        let alpha = (u32::from(opacity_pct.clamp(35, 100)) * 255 + 50) / 100;
        let rgb = if dark { 0x001B_1E1A } else { 0x00F1_F6F2 };
        let tint = (alpha << 24) | rgb;
        if !wca::set(hwnd, wca::ACCENT_ENABLE_ACRYLICBLURBEHIND, 2, tint) {
            tracing::warn!("SetWindowCompositionAttribute acrylic failed, falling back to solid");
            effective = BackdropMode::Solid;
        }
    }

    if on_win11 {
        let backdrop_type: DWM_SYSTEMBACKDROP_TYPE = match effective {
            BackdropMode::Acrylic => DWMSBT_TRANSIENTWINDOW,
            BackdropMode::Mica => DWMSBT_MAINWINDOW,
            BackdropMode::Translucent | BackdropMode::Solid => DWMSBT_NONE,
        };
        // SAFETY: backdrop_type 位于栈上且类型与 DWMWA_SYSTEMBACKDROP_TYPE 一致。
        let res = unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE,
                (&raw const backdrop_type).cast(),
                size_of::<DWM_SYSTEMBACKDROP_TYPE>() as u32,
            )
        };
        if res.is_err() && matches!(effective, BackdropMode::Acrylic | BackdropMode::Mica) {
            tracing::warn!(?effective, error = ?res, "DwmSetWindowAttribute backdrop failed");
            effective = BackdropMode::Solid;
        }
    }

    let margins = match effective {
        BackdropMode::Acrylic | BackdropMode::Mica | BackdropMode::Translucent => MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        },
        BackdropMode::Solid if has_custom_titlebar => MARGINS {
            cxLeftWidth: 0,
            cxRightWidth: 0,
            cyTopHeight: 1,
            cyBottomHeight: 0,
        },
        BackdropMode::Solid => MARGINS {
            cxLeftWidth: 0,
            cxRightWidth: 0,
            cyTopHeight: 0,
            cyBottomHeight: 0,
        },
    };
    // SAFETY: margins 位于栈上且有效。
    let _ = unsafe { DwmExtendFrameIntoClientArea(hwnd, &margins) };
    effective
}

#[cfg(test)]
mod tests {
    use super::{Backdrop, BackdropMode};

    #[test]
    fn backdrop_mode_roundtrip_and_parse_defaults() {
        for mode in BackdropMode::ALL {
            assert_eq!(BackdropMode::parse(mode.as_str()), mode);
        }
        assert_eq!(BackdropMode::parse("  MICA "), BackdropMode::Mica);
        assert_eq!(BackdropMode::parse("unknown"), BackdropMode::Acrylic);
        assert_eq!(
            BackdropMode::Acrylic.to_backdrop(),
            Some(Backdrop::Transient)
        );
        assert_eq!(BackdropMode::Mica.to_backdrop(), Some(Backdrop::Window));
        assert_eq!(
            BackdropMode::Translucent.to_backdrop(),
            Some(Backdrop::Transient)
        );
        assert_eq!(BackdropMode::Solid.to_backdrop(), None);
    }

    #[test]
    fn resolve_with_handles_win11_win10_rdp_hc_and_transparency_off() {
        // Win11 22H2 正常环境：四档全部原样生效
        for mode in BackdropMode::ALL {
            assert_eq!(
                mode.resolve_with(Some(22621), true, false, false, true),
                mode
            );
        }
        // RDP 或高对比度：一律强制回退 Solid
        for mode in BackdropMode::ALL {
            assert_eq!(
                mode.resolve_with(Some(22621), true, true, false, true),
                BackdropMode::Solid
            );
            assert_eq!(
                mode.resolve_with(Some(22621), true, false, true, true),
                BackdropMode::Solid
            );
        }
        // 系统关闭透明效果：Acrylic/Mica 回退 Solid，Translucent 仍保持纯透琉璃
        assert_eq!(
            BackdropMode::Acrylic.resolve_with(Some(22621), false, false, false, true),
            BackdropMode::Solid
        );
        assert_eq!(
            BackdropMode::Mica.resolve_with(Some(22621), false, false, false, true),
            BackdropMode::Solid
        );
        assert_eq!(
            BackdropMode::Translucent.resolve_with(Some(22621), false, false, false, true),
            BackdropMode::Translucent
        );
        // Win10 1803+：Acrylic 有 WCA 时可用、无 WCA 回退 Solid；Mica 回退 Solid
        assert_eq!(
            BackdropMode::Acrylic.resolve_with(Some(19045), true, false, false, true),
            BackdropMode::Acrylic
        );
        assert_eq!(
            BackdropMode::Acrylic.resolve_with(Some(19045), true, false, false, false),
            BackdropMode::Solid
        );
        assert_eq!(
            BackdropMode::Mica.resolve_with(Some(19045), true, false, false, true),
            BackdropMode::Solid
        );
        assert_eq!(
            BackdropMode::Translucent.resolve_with(Some(19045), false, false, false, false),
            BackdropMode::Translucent
        );
    }
}
