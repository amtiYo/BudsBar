//! Рисует все состояния интерфейса в файлы, чтобы проверять дизайн без живых окон.
//!   cargo run --example snapshot -- <папка>

use budsbar::forecast::Forecast;
use budsbar::gfx::{Canvas, Color, Gfx};
use budsbar::protocol::{Bud, Placement, Status};
use budsbar::settings::{SecondLine, Seen, Settings};
use budsbar::theme::Theme;
use budsbar::ui::{Bar, Fit, Press};
use budsbar::{ui, view};
use std::path::Path;

fn main() -> windows::core::Result<()> {
    let dir = std::env::args().nth(1).unwrap_or(".".into());
    let gfx = Gfx::new()?;
    let worn = |percent| Bud { percent, placement: Placement::Worn, charging: false };
    let in_case = |percent| Bud { percent, placement: Placement::InCase, charging: true };
    let states = [
        ("good", Some((worn(97), worn(99)))),
        ("two", Some((worn(52), worn(47)))),
        ("last", Some((worn(27), worn(33)))),
        ("low", Some((worn(9), worn(14)))),
        ("one", Some((in_case(80), worn(64)))),
        ("charging", Some((in_case(41), in_case(38)))),
        ("away", None),
    ];

    for dark in [false, true] {
        let theme = Theme::new(dark, None);
        // Цвет, который получается на экране, когда подложка ложится на размытый фон.
        let (panel, blur) = if dark { (0x1C1C1C, 0x2C2C2C) } else { (0xE6E6F0, 0xE0E0E0) };
        let sheet = Color::hex(blur, 1.0).mix(Color(theme.sheet.0, theme.sheet.1, theme.sheet.2, 1.0), theme.sheet.3);
        let suffix = if dark { "dark" } else { "light" };
        for (name, buds) in &states {
            for (kind, line) in [("", SecondLine::Matches), ("-time", SecondLine::Time)] {
                let settings = Settings { second_line: line, ..Default::default() };
                let status = buds.map(|(left, right)| Status { left, right, case: None });
                let forecast = Forecast::default();
                let v = view::build(&view::Input {
                    connected: status.is_some(),
                    status: status.as_ref(),
                    estimate: status.as_ref().and_then(|s| forecast.estimate(s, 900.0)),
                    case: Some(64),
                    last_seen: Some(Seen { percent: 42, at: 0.0 }),
                    forecast: &forecast,
                    settings: &settings,
                    now: 900.0,
                    clock: 16.0 * 60.0 + 20.0,
                });
                let bars = [("", 48.0, false), ("-thin", 32.0, false), ("-side", 56.0, true)];
                for (shape, thickness, vertical) in bars {
                    let bar = Bar { thickness, vertical };
                    for (fit_name, fit) in [("full", Fit::Full), ("percent", Fit::Percent), ("icon", Fit::Icon)] {
                        for scale in [1.0, 1.25, 1.5, 2.0] {
                            let length = ui::widget_length(&gfx, &v, bar, fit);
                            let (w, h) = if vertical { (thickness, length) } else { (length, thickness) };
                            let mut c = Canvas::new(&gfx, (w * scale).ceil() as i32, (h * scale).ceil() as i32, scale)?;
                            c.paint(Color::hex(panel, 1.0), |c| ui::widget(c, &v, &theme, bar, fit, Press::default()));
                            save(&c, &dir, &format!("widget-{name}{kind}{shape}-{fit_name}-{suffix}-{scale}"));
                        }
                    }
                }
                if kind.is_empty() {
                    let mut c = flyout(&gfx)?;
                    c.paint(sheet, |c| {
                        ui::main_page(c, &v, &theme, "Galaxy Buds2 Pro", ui::Pointer::default());
                    });
                    save(&c, &dir, &format!("flyout-{name}-{suffix}"));
                }
            }
        }
        let mut c = flyout(&gfx)?;
        let on = ui::Toggles { signal: 1.0, autostart: 1.0, hide: 0.0 };
        let pointer = ui::Pointer { hover: Some(ui::Action::Longer), focus: Some(ui::Action::Autostart), pressed: false };
        c.paint(sheet, |c| {
            ui::settings_page(c, &Settings::default(), on, &theme, pointer);
        });
        save(&c, &dir, &format!("flyout-settings-{suffix}"));
    }
    // Контрастная тема «Ночное небо» из Windows 11.
    let hex = |rgb| Color::hex(rgb, 1.0);
    let theme = Theme::contrast(hex(0x000000), hex(0xFFFFFF), hex(0xD6B4FD), hex(0x2B2B2B), hex(0x8080FF));
    let bud = |percent| Bud { percent, placement: Placement::Worn, charging: false };
    let status = Status { left: bud(80), right: bud(64), case: None };
    let forecast = Forecast::default();
    let settings = Settings::default();
    let v = view::build(&view::Input {
        connected: true, status: Some(&status), estimate: forecast.estimate(&status, 0.0), case: Some(64),
        last_seen: None, forecast: &forecast, settings: &settings, now: 0.0, clock: 980.0,
    });
    let mut c = flyout(&gfx)?;
    c.paint(theme.sheet, |c| drop(ui::main_page(c, &v, &theme, "Galaxy Buds2 Pro", ui::Pointer::default())));
    save(&c, &dir, "flyout-main-contrast");
    let mut c = flyout(&gfx)?;
    let on = ui::Toggles { signal: 1.0, ..Default::default() };
    let pointer = ui::Pointer { hover: Some(ui::Action::Longer), ..Default::default() };
    c.paint(theme.sheet, |c| drop(ui::settings_page(c, &settings, on, &theme, pointer)));
    save(&c, &dir, "flyout-settings-contrast");
    Ok(())
}

fn flyout(gfx: &Gfx) -> windows::core::Result<Canvas> {
    let scale = 1.5;
    Canvas::new(gfx, (ui::FLYOUT.0 * scale) as i32, (ui::FLYOUT.1 * scale) as i32, scale)
}

/// BMP с 32 битами: заголовок и сырые пиксели, кодек не нужен.
fn save(c: &Canvas, dir: &str, name: &str) {
    let pixels = c.pixels();
    let mut out = Vec::from(*b"BM");
    out.extend((54 + pixels.len() as u32).to_le_bytes());
    out.extend([0u8; 4]);
    out.extend(54u32.to_le_bytes());
    out.extend(40u32.to_le_bytes());
    out.extend(c.width.to_le_bytes());
    out.extend((-c.height).to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(32u16.to_le_bytes());
    out.extend([0u8; 24]);
    out.extend(pixels);
    std::fs::write(Path::new(dir).join(format!("{name}.bmp")), out).unwrap();
}
