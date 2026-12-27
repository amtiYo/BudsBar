//! Takes large pictures of the widget and the windows for the promo sheets in `promo`.
//!   cargo run --release --example promo -- <folder> [language]

mod shared;

use budsbar::forecast::Forecast;
use budsbar::gfx::{Canvas, Color, Gfx};
use budsbar::icons::{self, Fill};
use budsbar::lang::Lang;
use budsbar::models::{Form, recognize};
use budsbar::settings::{Percents, Settings, parse_curve};
use budsbar::status::{Placement, Status, Unit};
use budsbar::theme::Theme;
use budsbar::ui::{self, Bar, Fit, Motion, Pointer, Press, Sheet};
use budsbar::view::{self, Looks, View, Waiting};
use shared::save;

/// Twice as large as the pictures on the sheet, which itself is captured at double size.
const WINDOW: f32 = 5.3;
const CHART: f32 = 4.0;
const WIDGET: f32 = 6.4;
const KIND: f32 = 34.0;
/// Background of the sheets and of the taskbar drawn on them, the same as in the pages.
const GROUND: u32 = 0x141414;
const TASKBAR: u32 = 0x202020;
const CLOCK: f32 = 21.0 * 60.0 + 40.0;

fn main() -> windows::core::Result<()> {
    let dir = std::env::args().nth(1).unwrap_or(".".into());
    let lang = std::env::args().nth(2).map_or(Lang::ENGLISH, |tag| Lang::find(&tag).expect("a language from src/lang"));
    let gfx = Gfx::new(lang.tag)?;
    let unit = |percent, placement| Unit { percent, placement, charging: placement == Placement::InCase };
    let pair = |l, r, placement| Status::pair(unit(l, placement), unit(r, placement), None);
    // A battery about three years old: holds evenly and falls off a cliff at the end.
    let left = "40/0.6 40/1.1 38/2 28/2 27/2 27/2 26/2 26/2 29/2 31/2";
    let right = "40/0.5 40/0.9 36/2 30/2 30/2 29/2 27/2 27/2 31/2 33/2";
    let show = |name: &str, status: Status, settings: &Settings| -> View {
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
            refilled: None,
            wear: None,
            forecast: &forecast,
            settings,
            now: 0.0,
            clock: CLOCK,
            tell: |minutes| format!("{:02}:{:02}", minutes / 60, minutes % 60),
        })
    };
    const MINE: &str = "Galaxy Buds2 Pro";
    let (dark, light) = (Theme::new(true, None), Theme::new(false, None));
    let worn = Placement::Worn;

    let time = Settings::default();
    let window = |scale: f32, height: f32| {
        Canvas::new(&gfx, (ui::WIDTH * scale).round() as i32, (height * scale).round() as i32, scale)
    };
    let home = show(MINE, pair(80, 78, worn), &time);
    let height = ui::main_height(&home);
    let mut c = window(WINDOW, height)?;
    let sheet = Sheet { theme: &dark, pointer: Pointer::default(), height, motion: Motion::default() };
    c.paint(Color::hex(0x2B2B2B, 1.0), |c| drop(ui::main_page(c, sheet, &home, MINE)));
    save(&c, &dir, "home");
    let usage = home.usage.as_ref().unwrap();
    let height = ui::usage_height(usage);
    let mut c = window(CHART, height)?;
    let sheet = Sheet { theme: &light, pointer: Pointer::default(), height, motion: Motion::default() };
    c.paint(Color::hex(0xF7F7F7, 1.0), |c| drop(ui::usage_page(c, sheet, usage, 1.0)));
    save(&c, &dir, "usage");

    let widget = |name: &str, v: &View, t: &Theme, ground: u32, fit: Fit, scale: f32| -> windows::core::Result<()> {
        let bar = Bar { thickness: 48.0, vertical: false };
        let size = |v: f32| (v * scale).ceil() as i32;
        let mut c = Canvas::new(&gfx, size(ui::widget_length(&gfx, v, bar, fit)), size(48.0), scale)?;
        c.paint(Color::hex(ground, 1.0), |c| ui::widget(c, v, t, bar, fit, Press::default()));
        save(&c, &dir, name);
        Ok(())
    };
    widget("home-bar", &home, &dark, TASKBAR, Fit::Full, WINDOW)?;
    let both = Settings { percents: Percents::Both, ..Default::default() };
    let games = Settings { in_time: false, ..Default::default() };
    let states = [
        ("full", pair(98, 97, worn), &time),
        ("both", pair(66, 64, worn), &both),
        ("games", pair(66, 64, worn), &games),
        ("low", pair(14, 12, worn), &time),
        ("charging", pair(41, 38, Placement::InCase), &time),
    ];
    for (name, status, settings) in states {
        widget(name, &show(MINE, status, settings), &dark, GROUND, Fit::Full, WIDGET)?;
    }
    let ink = Color::hex(0x1B1B1B, 1.0);
    for (name, form) in [("bean", Form::Bean), ("stem", Form::Stem), ("over", Form::OverEar)] {
        let (w, h) = (icons::whole_width(form) + 1.0, icons::HEIGHT + 1.0);
        let mut c = Canvas::new(&gfx, (w * KIND).ceil() as i32, (h * KIND).ceil() as i32, KIND)?;
        c.paint(Color(0.0, 0.0, 0.0, 0.0), |c| {
            icons::whole(c, form, (0.5, 0.5), 1.0, [Fill { level: 1.0, color: ink, empty: ink }; 2]);
        });
        save(&c, &dir, name);
    }
    Ok(())
}
