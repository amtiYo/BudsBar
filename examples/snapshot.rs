//! Draws every state of the interface into files, to check the design without live windows.
//!   cargo run --example snapshot -- <folder> [language]

use budsbar::forecast::Forecast;
use budsbar::gfx::{Canvas, Color, Gfx};
use budsbar::lang::Lang;
use budsbar::models::recognize;
use budsbar::settings::{SecondLine, Seen, Settings};
use budsbar::status::{Placement, Status, Unit};
use budsbar::theme::Theme;
use budsbar::ui::{Bar, Fit, Press};
use budsbar::view::{Looks, Waiting};
use budsbar::{shell, ui, view};
use std::path::Path;

fn main() -> windows::core::Result<()> {
    let dir = std::env::args().nth(1).unwrap_or(".".into());
    let lang = std::env::args().nth(2).map_or(Lang::ENGLISH, |tag| Lang::find(&tag).expect("a language from src/lang"));
    let gfx = Gfx::new(lang)?;
    let worn = |percent| Unit { percent, placement: Placement::Worn, charging: false };
    let in_case = |percent| Unit { percent, placement: Placement::InCase, charging: true };
    let out = |percent| Unit { percent, placement: Placement::Out, charging: false };
    let full = Unit { percent: 100, placement: Placement::InCase, charging: false };
    let pair = |left, right| Some(Status::pair(left, right, None));
    const MINE: &str = "Galaxy Buds2 Pro";
    let states = [
        ("good", MINE, Waiting::Away, pair(worn(97), worn(99))),
        ("two", MINE, Waiting::Away, pair(worn(52), worn(47))),
        ("last", MINE, Waiting::Away, pair(worn(27), worn(33))),
        ("low", MINE, Waiting::Away, pair(worn(9), worn(14))),
        ("one", MINE, Waiting::Away, pair(in_case(80), worn(64))),
        ("charging", MINE, Waiting::Away, pair(in_case(41), in_case(38))),
        ("off", MINE, Waiting::Away, pair(out(61), out(59))),
        ("off-last", MINE, Waiting::Away, pair(out(27), out(24))),
        ("off-low", MINE, Waiting::Away, pair(out(9), out(14))),
        ("one-out", MINE, Waiting::Away, pair(worn(61), out(80))),
        ("off-one", MINE, Waiting::Away, pair(out(61), in_case(80))),
        ("in-case", MINE, Waiting::Away, pair(full, full)),
        ("away", MINE, Waiting::Away, None),
        ("stem", "AirPods Pro", Waiting::Away, pair(worn(60), worn(70))),
        ("stem-whole", "Redmi Buds 5 Pro", Waiting::Away, Some(Status::whole(70))),
        ("over", "WH-1000XM5", Waiting::Away, Some(Status::whole(80))),
        ("over-low", "WH-1000XM5", Waiting::Away, Some(Status::whole(2))),
        ("over-away", "WH-1000XM5", Waiting::Away, None),
        ("over-silent", "WH-1000XM5", Waiting::Silent, None),
    ];

    for dark in [false, true] {
        let theme = Theme::new(dark, None);
        // The color on the screen once the sheet lies on the blurred background.
        let (panel, blur) = if dark { (0x1C1C1C, 0x2C2C2C) } else { (0xE6E6F0, 0xE0E0E0) };
        let sheet = Color::hex(blur, 1.0).mix(Color(theme.sheet.0, theme.sheet.1, theme.sheet.2, 1.0), theme.sheet.3);
        let suffix = if dark { "dark" } else { "light" };
        for (name, model_name, waiting, status) in &states {
            let model = recognize(model_name, 0, None).unwrap();
            for (kind, line) in [("", SecondLine::Matches), ("-time", SecondLine::Time)] {
                let settings = Settings { second_line: line, ..Default::default() };
                let forecast = Forecast::new(model.hours, Default::default());
                let v = view::build(&view::Input {
                    lang,
                    looks: Looks { form: model.form, case: model.case },
                    waiting: *waiting,
                    status: status.as_ref(),
                    estimate: status.as_ref().and_then(|s| forecast.estimate(s, 900.0)),
                    case: Some(64),
                    last_seen: Some(Seen { percent: 42, at: 0.0 }),
                    forecast: &forecast,
                    settings: &settings,
                    now: 900.0,
                    clock: 16.0 * 60.0 + 20.0,
                    tell: shell::time_of_day,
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
                        ui::main_page(c, &v, &theme, model_name, ui::Pointer::default());
                    });
                    save(&c, &dir, &format!("flyout-{name}-{suffix}"));
                }
            }
        }
        // The chart: partly learned, complete, specs only, one battery, and the middle of the animation.
        let real = "0/0 6/0.178 20/1.192 10/0.8 14/1.075 23/1.711 26.5/2 24.9/2 32.4/2 21/1.394";
        let other = "7/0.094 0/0 8/0.608 10/0.703 15/1.089 29.8/2 26/2 26.4/2 31/1.906 22/1.322";
        let full = "40/0.6 40/1.1 38/2 28/2 27/2 27/2 26/2 26/2 29/2 31/2";
        let worse = "40/0.5 40/0.9 36/2 30/2 30/2 29/2 27/2 27/2 31/2 33/2";
        let sony = "12/2.1 20/5 20/6 20/6 20/6.1 20/6 20/6 20/6 20/5.8 20/5.5";
        let charts = [
            ("some", MINE, [real, other, ""], None, 1.0),
            ("some-hover", MINE, [real, other, ""], Some(5), 1.0),
            ("some-pale", MINE, [real, other, ""], Some(1), 1.0),
            ("full", MINE, [full, worse, ""], None, 1.0),
            ("full-hover", MINE, [full, worse, ""], Some(0), 1.0),
            ("new", MINE, ["", "", ""], None, 1.0),
            ("grow", MINE, [full, worse, ""], None, 0.45),
            ("whole", "WH-1000XM5", ["", "", sony], None, 1.0),
        ];
        for (name, model_name, curves, band, grow) in charts {
            let model = recognize(model_name, 0, None).unwrap();
            let forecast = Forecast::new(model.hours, curves.map(budsbar::settings::parse_curve));
            let status = if model_name == MINE { Status::pair(worn(82), worn(81), None) } else { Status::whole(70) };
            let v = view::build(&view::Input {
                lang,
                looks: Looks { form: model.form, case: model.case },
                waiting: Waiting::Away,
                status: Some(&status),
                estimate: forecast.estimate(&status, 0.0),
                case: Some(64),
                last_seen: None,
                forecast: &forecast,
                settings: &Settings::default(),
                now: 0.0,
                clock: 980.0,
                tell: shell::time_of_day,
            });
            let pointer = ui::Pointer { hover: band.map(ui::Action::Band), ..Default::default() };
            let mut c = flyout(&gfx)?;
            c.paint(sheet, |c| drop(ui::usage_page(c, v.usage.as_ref().unwrap(), &theme, pointer, grow)));
            save(&c, &dir, &format!("flyout-usage-{name}-{suffix}"));
        }
        let mut c = flyout(&gfx)?;
        let on = ui::Toggles { signal: 1.0, autostart: 1.0, update: Some(1.0), hide: 0.0 };
        let pointer =
            ui::Pointer { hover: Some(ui::Action::Longer), focus: Some(ui::Action::Autostart), pressed: false };
        c.paint(sheet, |c| {
            ui::settings_page(c, &Settings::default(), on, ui::Notes::default(), &theme, pointer);
        });
        save(&c, &dir, &format!("flyout-settings-{suffix}"));
        let mut c = flyout(&gfx)?;
        let pointer = ui::Pointer { hover: Some(ui::Action::Language(Lang::find("ja"))), ..Default::default() };
        c.paint(sheet, |c| drop(ui::language_page(c, &Settings::default(), &theme, pointer)));
        save(&c, &dir, &format!("flyout-languages-{suffix}"));
    }
    // The "Night sky" contrast theme from Windows 11.
    let hex = |rgb| Color::hex(rgb, 1.0);
    let theme = Theme::contrast(hex(0x000000), hex(0xFFFFFF), hex(0xD6B4FD), hex(0x2B2B2B), hex(0x8080FF));
    let status = Status::pair(worn(80), worn(64), None);
    let model = recognize(MINE, 0, None).unwrap();
    let forecast = Forecast::default();
    let settings = Settings::default();
    let v = view::build(&view::Input {
        lang,
        looks: Looks { form: model.form, case: model.case },
        waiting: Waiting::Away,
        status: Some(&status),
        estimate: forecast.estimate(&status, 0.0),
        case: Some(64),
        last_seen: None,
        forecast: &forecast,
        settings: &settings,
        now: 0.0,
        clock: 980.0,
        tell: shell::time_of_day,
    });
    let mut c = flyout(&gfx)?;
    c.paint(theme.sheet, |c| drop(ui::main_page(c, &v, &theme, MINE, ui::Pointer::default())));
    save(&c, &dir, "flyout-main-contrast");
    let mut c = flyout(&gfx)?;
    let on = ui::Toggles { signal: 1.0, ..Default::default() };
    let pointer = ui::Pointer { hover: Some(ui::Action::Longer), ..Default::default() };
    c.paint(theme.sheet, |c| {
        drop(ui::settings_page(c, &settings, on, ui::Notes { copied: false, newer: Some("0.5.0") }, &theme, pointer))
    });
    save(&c, &dir, "flyout-settings-contrast");
    Ok(())
}

fn flyout(gfx: &Gfx) -> windows::core::Result<Canvas> {
    let scale = 1.5;
    Canvas::new(gfx, (ui::FLYOUT.0 * scale) as i32, (ui::FLYOUT.1 * scale) as i32, scale)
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
    std::fs::write(Path::new(dir).join(format!("{name}.bmp")), out).unwrap();
}
