//! Takes large pictures of the widget and the windows for the promo sheet `promo/sheet.html`.
//!   cargo run --release --example promo -- <folder> [language]

use budsbar::forecast::Forecast;
use budsbar::gfx::{Canvas, Color, Gfx};
use budsbar::lang::Lang;
use budsbar::models::recognize;
use budsbar::settings::{SecondLine, Settings, parse_curve};
use budsbar::status::{Placement, Status, Unit};
use budsbar::theme::Theme;
use budsbar::ui::{self, Bar, Fit, Pointer, Press};
use budsbar::view::{self, Looks, View, Waiting};

/// Twice as large as the pictures on the sheet, which itself is captured at double size.
const WINDOW: f32 = 5.3;
const CHART: f32 = 4.0;
const WIDGET: f32 = 6.4;
/// Background of the sheet and of the taskbar drawn on it. `sheet.html` has the same colors, only its `FIELD`
/// is one step darker: Direct2D rounds down.
const GROUND: u32 = 0x141414;
const TASKBAR: u32 = 0x202020;
const FIELD: u32 = 0xE4E4EA;
const CLOCK: f32 = 21.0 * 60.0 + 40.0;

fn main() -> windows::core::Result<()> {
    let dir = std::env::args().nth(1).unwrap_or(".".into());
    let lang = std::env::args().nth(2).map_or(Lang::ENGLISH, |tag| Lang::find(&tag).expect("a language from src/lang"));
    let gfx = Gfx::new(lang)?;
    let unit = |percent, placement| Unit { percent, placement, charging: placement == Placement::InCase };
    let pair = |l, r, placement| Status::pair(unit(l, placement), unit(r, placement), None);
    // A battery about three years old: holds evenly and falls off a cliff at the end.
    let left = "40/0.6 40/1.1 38/2 28/2 27/2 27/2 26/2 26/2 29/2 31/2";
    let right = "40/0.5 40/0.9 36/2 30/2 30/2 29/2 27/2 27/2 31/2 33/2";
    let show = |name: &str, status: Status, second_line: SecondLine| -> View {
        let model = recognize(name, 0, None).unwrap();
        let forecast = Forecast::new(model.hours, [left, right, ""].map(parse_curve));
        view::build(&view::Input {
            lang,
            looks: Looks { form: model.form, case: model.case },
            waiting: Waiting::Away,
            status: Some(&status),
            estimate: forecast.estimate(&status, 0.0),
            case: Some(64),
            last_seen: None,
            forecast: &forecast,
            settings: &Settings { second_line, ..Default::default() },
            now: 0.0,
            clock: CLOCK,
            tell: |minutes| format!("{:02}:{:02}", minutes / 60, minutes % 60),
        })
    };
    const MINE: &str = "Galaxy Buds2 Pro";
    let (dark, light) = (Theme::new(true, None), Theme::new(false, None));
    let worn = Placement::Worn;

    let window = |scale: f32| {
        Canvas::new(&gfx, (ui::FLYOUT.0 * scale).round() as i32, (ui::FLYOUT.1 * scale).round() as i32, scale)
    };
    let hero = show(MINE, pair(29, 32, worn), SecondLine::Matches);
    let mut c = window(WINDOW)?;
    c.paint(Color::hex(0x2B2B2B, 1.0), |c| drop(ui::main_page(c, &hero, &dark, MINE, Pointer::default())));
    save(&c, &dir, "window");
    let mut c = window(CHART)?;
    let usage = hero.usage.as_ref().unwrap();
    c.paint(Color::hex(0xF7F7F7, 1.0), |c| drop(ui::usage_page(c, usage, &light, Pointer::default(), 1.0)));
    save(&c, &dir, "usage");

    let widget = |name: &str, v: &View, t: &Theme, ground: u32, fit: Fit, scale: f32| -> windows::core::Result<()> {
        let bar = Bar { thickness: 48.0, vertical: false };
        let size = |v: f32| (v * scale).ceil() as i32;
        let mut c = Canvas::new(&gfx, size(ui::widget_length(&gfx, v, bar, fit)), size(48.0), scale)?;
        c.paint(Color::hex(ground, 1.0), |c| ui::widget(c, v, t, bar, fit, Press::default()));
        save(&c, &dir, name);
        Ok(())
    };
    widget("taskbar", &hero, &dark, TASKBAR, Fit::Full, WINDOW)?;
    let states = [
        ("full", pair(97, 98, worn), SecondLine::Matches),
        ("time", pair(64, 66, worn), SecondLine::Time),
        ("last", pair(29, 32, worn), SecondLine::Matches),
        ("low", pair(12, 14, worn), SecondLine::Matches),
        ("charging", pair(38, 41, Placement::InCase), SecondLine::Matches),
    ];
    for (name, status, line) in states {
        widget(name, &show(MINE, status, line), &dark, GROUND, Fit::Full, WIDGET)?;
    }
    for (name, model) in [("bean", MINE), ("stem", "AirPods Pro"), ("over", "WH-1000XM5")] {
        let status = if name == "over" { Status::whole(100) } else { pair(100, 100, worn) };
        widget(name, &show(model, status, SecondLine::Matches), &light, FIELD, Fit::Icon, 6.0)?;
    }
    Ok(())
}

/// A 32-bit BMP: a header and raw pixels, no codec needed.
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
    std::fs::write(std::path::Path::new(dir).join(format!("{name}.bmp")), out).unwrap();
}
