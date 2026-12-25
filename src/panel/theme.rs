//! The colors of the panel, light or dark like the rest of Windows.

use windows::Win32::System::Registry::*;
use windows::core::w;

/// `0xAARRGGBB`
pub type Color = u32;

pub struct Theme {
    pub is_dark: bool,
    pub background: Color,
    /// An empty tile, and buttons under the mouse.
    pub surface: Color,
    pub surface_hot: Color,
    pub text: Color,
    pub quiet_text: Color,
    /// Whatever is switched on.
    pub accent: Color,
    pub on_accent: Color,
    pub danger: Color,
}

/// The color of the program. On light backgrounds a darker one is used.
pub const GREEN: Color = 0xFF00FF88;

static DARK: Theme = Theme {
    is_dark: true,
    background: 0xFF16181C,
    surface: 0xFF23262C,
    surface_hot: 0xFF2E323A,
    text: 0xFFE8EAED,
    quiet_text: 0xFF858B96,
    accent: GREEN,
    on_accent: 0xFF0B2016,
    danger: 0xFFE5484D,
};

static LIGHT: Theme = Theme {
    is_dark: false,
    background: 0xFFF7F8FA,
    surface: 0xFFE7EAEE,
    surface_hot: 0xFFDADEE4,
    text: 0xFF1B1E23,
    quiet_text: 0xFF6B717C,
    accent: 0xFF00A35C,
    on_accent: 0xFFFFFFFF,
    danger: 0xFFD6373C,
};

/// What the user has chosen in the settings of Windows.
pub fn current() -> &'static Theme {
    let mut is_light = 1u32;
    let mut size = size_of_val(&is_light) as u32;
    // Windows versions without this setting are light, like the default here.
    let _ = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut is_light as *mut _ as *mut _),
            Some(&mut size),
        )
    };
    if is_light == 0 { &DARK } else { &LIGHT }
}
