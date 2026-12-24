//! Цвета. Значения взяты из палитры WinUI, чтобы виджет не отличался от соседей на панели.

use crate::gfx::Color;
use crate::shell;
use crate::view::Level;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::{PCWSTR, w};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub dark: bool,
    pub text: Color,
    pub muted: Color,
    pub faint: Color,
    /// Заряд наушника, который сейчас не в ухе: тусклее рабочего, но светлее пустого места.
    pub idle: Color,
    pub hover: Color,
    pub pressed: Color,
    pub line: Color,
    pub accent: Color,
    pub on_accent: Color,
    /// Подложка окна поверх размытого фона и полоса внизу, как в панелях Windows 11.
    pub sheet: Color,
    pub footer: Color,
    pub good: Color,
    pub good_fill: Color,
    pub caution: Color,
    /// Янтарный для заливок: тёмный, которым пишут текст на светлом, в пятне выглядит коричневым.
    pub caution_fill: Color,
    pub critical: Color,
}

impl Theme {
    /// Тема панели задач: она может отличаться от темы приложений.
    pub fn current() -> Self {
        let light = read_dword(
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("SystemUsesLightTheme"),
        );
        match contrast_theme() {
            Some(theme) => theme,
            None => Self::new(light == Some(0) || light.is_none(), accent_palette()),
        }
    }

    pub fn contrast(back: Color, text: Color, strong: Color, on_strong: Color, link: Color) -> Self {
        Self {
            dark: back.0 + back.1 + back.2 < 1.5,
            text,
            muted: text,
            faint: text.fade(0.35),
            idle: text.fade(0.65),
            hover: strong.fade(0.45),
            pressed: strong.fade(0.7),
            line: text,
            accent: strong,
            on_accent: on_strong,
            sheet: back,
            footer: back,
            good: text,
            good_fill: strong,
            caution: text,
            caution_fill: strong,
            critical: link,
        }
    }

    /// Включены ли в Windows эффекты прозрачности.
    pub fn transparency() -> bool {
        let path = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
        read_dword(path, w!("EnableTransparency")) != Some(0)
    }

    /// Когда Windows не умеет или не хочет размывать фон, подложка должна быть глухой.
    pub fn solid(self) -> Self {
        let sheet = if self.sheet.3 == 1.0 {
            self.sheet
        } else {
            Color::hex(if self.dark { 0x2C2C2C } else { 0xF6F6F6 }, 1.0)
        };
        Self { sheet, ..self }
    }

    pub fn new(dark: bool, accent: Option<[u8; 32]>) -> Self {
        // В палитре Windows восемь оттенков, от светлого к тёмному, по 4 байта.
        let shade = |i: usize, fallback: u32| {
            accent.map_or(Color::hex(fallback, 1.0), |p| {
                Color::hex((p[i * 4] as u32) << 16 | (p[i * 4 + 1] as u32) << 8 | p[i * 4 + 2] as u32, 1.0)
            })
        };
        if dark {
            Self {
                dark,
                text: Color::hex(0xFFFFFF, 1.0),
                muted: Color::hex(0xFFFFFF, 0.77),
                faint: Color::hex(0xFFFFFF, 0.22),
                idle: Color::hex(0xFFFFFF, 0.48),
                hover: Color::hex(0xFFFFFF, 0.08),
                pressed: Color::hex(0xFFFFFF, 0.05),
                line: Color::hex(0xFFFFFF, 0.09),
                accent: shade(1, 0x60CDFF),
                on_accent: Color::hex(0x000000, 1.0),
                sheet: Color::hex(0x2B2B2B, 0.55),
                footer: Color::hex(0x000000, 0.16),
                good: Color::hex(0x6CCB5F, 1.0),
                good_fill: Color::hex(0x6CCB5F, 1.0),
                caution: Color::hex(0xFCE100, 1.0),
                caution_fill: Color::hex(0xFCE100, 1.0),
                critical: Color::hex(0xFF7A85, 1.0),
            }
        } else {
            Self {
                dark,
                text: Color::hex(0x000000, 0.89),
                muted: Color::hex(0x000000, 0.62),
                faint: Color::hex(0x000000, 0.20),
                idle: Color::hex(0x000000, 0.42),
                hover: Color::hex(0xFFFFFF, 0.60),
                pressed: Color::hex(0xFFFFFF, 0.35),
                line: Color::hex(0x000000, 0.08),
                accent: shade(4, 0x005FB8),
                on_accent: Color::hex(0xFFFFFF, 1.0),
                sheet: Color::hex(0xFFFFFF, 0.72),
                footer: Color::hex(0x000000, 0.035),
                good: Color::hex(0x0F7B0F, 1.0),
                good_fill: Color::hex(0x2F9E50, 1.0),
                caution: Color::hex(0x9D5D00, 1.0),
                caution_fill: Color::hex(0xE88C00, 1.0),
                critical: Color::hex(0xC42B1C, 1.0),
            }
        }
    }

    /// Цвет заряда. `calm` подставляется, пока всё в порядке.
    pub fn level(&self, level: Level, calm: Color) -> Color {
        match level {
            Level::Good => calm,
            Level::Away | Level::Resting => self.muted,
            Level::Charging => self.good,
            Level::LastMatch => self.caution,
            Level::Low => self.critical,
        }
    }

    pub fn level_fill(&self, level: Level, calm: Color) -> Color {
        match level {
            Level::LastMatch => self.caution_fill,
            Level::Resting => self.idle,
            Level::Charging => self.good_fill,
            _ => self.level(level, calm),
        }
    }
}

/// Контрастная тема: цвета выбирает человек, свои сюда добавлять нельзя.
fn contrast_theme() -> Option<Theme> {
    let mut info = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST, info.cbSize, Some(&raw mut info as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    if read.is_err() || !info.dwFlags.contains(HCF_HIGHCONTRASTON) {
        return None;
    }
    let system = |index| {
        let bgr = unsafe { GetSysColor(index) };
        Color::hex((bgr & 0xFF) << 16 | bgr & 0xFF00 | bgr >> 16 & 0xFF, 1.0)
    };
    Some(Theme::contrast(
        system(COLOR_WINDOW), system(COLOR_WINDOWTEXT), system(COLOR_HIGHLIGHT), system(COLOR_HIGHLIGHTTEXT),
        system(COLOR_HOTLIGHT),
    ))
}

fn read_dword(key: PCWSTR, value: PCWSTR) -> Option<u32> {
    shell::registry_number(HKEY_CURRENT_USER, key, value)
}

fn accent_palette() -> Option<[u8; 32]> {
    let (mut data, mut size) = ([0u8; 32], 32u32);
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent"),
            w!("AccentPalette"),
            RRF_RT_REG_BINARY,
            None,
            Some(data.as_mut_ptr() as _),
            Some(&mut size),
        )
    };
    (read == ERROR_SUCCESS && size == 32).then_some(data)
}
