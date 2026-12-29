//! What Windows says about how a member wants things to look, and the title bar it draws.

use anyhow::Result;
use raw_window_handle::HasWindowHandle;

/// Whether the member turned animations off for the computer. `None` where this program
/// does not know how to ask.
pub fn less_motion() -> Option<bool> {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::{
            SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
        };
        let mut animated = windows::core::BOOL(1);
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&raw mut animated as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .ok()?;
        Some(!animated.as_bool())
    }
    #[cfg(not(windows))]
    None
}

/// The colours of the bar and edge Windows draws around a window, as `0xRRGGBB`.
#[derive(Clone, Copy)]
pub struct TitleBar {
    pub dark: bool,
    pub fill: u32,
    pub text: u32,
    pub border: u32,
}

/// Does nothing outside Windows. High contrast keeps the colours the member chose there.
pub fn dress_title_bar(window: &impl HasWindowHandle, bar: TitleBar) -> Result<()> {
    #[cfg(windows)]
    unsafe {
        use raw_window_handle::RawWindowHandle;
        use windows::Win32::{
            Foundation::HWND,
            Graphics::Dwm::{
                DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR,
                DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute,
            },
        };
        let Ok(RawWindowHandle::Win32(handle)) = window.window_handle().map(|it| it.as_raw())
        else {
            anyhow::bail!("not a window of Windows");
        };
        let handle = HWND(handle.hwnd.get() as *mut _);
        let plain = high_contrast()?;
        let colour = |colour| if plain { u32::MAX } else { colorref(colour) };
        for (attribute, value) in [
            (DWMWA_USE_IMMERSIVE_DARK_MODE, u32::from(bar.dark && !plain)),
            (DWMWA_CAPTION_COLOR, colour(bar.fill)),
            (DWMWA_TEXT_COLOR, colour(bar.text)),
            (DWMWA_BORDER_COLOR, colour(bar.border)),
        ] {
            DwmSetWindowAttribute(handle, attribute, &raw const value as *const _, 4)?;
        }
    }
    #[cfg(not(windows))]
    let _ = (window, bar);
    Ok(())
}

#[cfg(windows)]
fn high_contrast() -> Result<bool> {
    use windows::Win32::UI::{
        Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
        WindowsAndMessaging::{
            SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
        },
    };
    let mut contrast = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            contrast.cbSize,
            Some(&raw mut contrast as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )?;
    }
    Ok(contrast.dwFlags.contains(HCF_HIGHCONTRASTON))
}

/// Windows keeps red in the lowest byte.
#[cfg(any(windows, test))]
fn colorref(rgb: u32) -> u32 {
    rgb.swap_bytes() >> 8
}

#[cfg(test)]
mod tests {
    #[test]
    fn windows_reads_colours_from_the_other_end() {
        assert_eq!(super::colorref(0x12_34_56), 0x56_34_12);
    }
}
