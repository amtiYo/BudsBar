//! Takes the pictures for the README: the real interface drawn into files, no screenshots needed.
//!   cargo run --release --example pictures
//!   cargo run --release --example pictures -- <language> <folder>    one more language, for a post somewhere

mod shared;

use budsbar::forecast::Forecast;
use budsbar::gfx::{Canvas, Color, Gfx, Rect};
use budsbar::lang::{Lang, Speaks};
use budsbar::models::recognize;
use budsbar::settings::{Activity, Percents, Settings, parse_curve};
use budsbar::status::{Placement, Status, Unit};
use budsbar::theme::Theme;
use budsbar::ui::{self, Bar, Fit, Motion, Notes, Pointer, Press, Sheet, Toggles};
use budsbar::view::{self, Looks, View, Waiting};
use shared::Picture;
use std::path::PathBuf;
use windows::core::Result;

const MINE: &str = "Galaxy Buds2 Pro";
const CLOCK: f32 = 21.0 * 60.0 + 40.0;
const NOTHING: Color = Color(0.0, 0.0, 0.0, 0.0);

/// A battery about three years old: holds evenly and falls off a cliff at the end.
const LEFT: &str = "40/0.6 40/1.1 38/2 28/2 27/2 27/2 26/2 26/2 29/2 31/2";
const RIGHT: &str = "40/0.5 40/0.9 36/2 30/2 30/2 29/2 27/2 27/2 31/2 33/2";

struct Set {
    gfx: Gfx,
    theme: Theme,
    /// Colors behind the windows, of the taskbar and of a window.
    field: Color,
    taskbar: Color,
    window: Color,
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let sets = match (args.next(), args.next()) {
        (Some(tag), Some(folder)) => vec![(tag, folder)],
        _ => ["en", "ru", "uk"].map(|tag| (tag.into(), format!("docs/images/{tag}"))).into(),
    };
    for (tag, folder) in &sets {
        for dark in [true, false] {
            let (field, taskbar, window) =
                if dark { (0x111317, 0x202020, 0x2B2B2B) } else { (0xDDE1E9, 0xF3F3F3, 0xF7F7F7) };
            let set = Set {
                gfx: Gfx::new(Lang::find(tag).expect("a language from src/lang").tag)?,
                theme: Theme::new(dark, None),
                field: Color::hex(field, 1.0),
                taskbar: Color::hex(taskbar, 1.0),
                window: Color::hex(window, 1.0),
            };
            let path = |name: &str| -> PathBuf {
                format!("{folder}/{name}-{}.png", if dark { "dark" } else { "light" }).into()
            };
            set.hero()?.save(&path("hero"))?;
            set.windows()?.save(&path("windows"))?;
            set.states()?.save(&path("states"))?;
        }
    }
    Ok(())
}

fn pair(left: u8, right: u8, placement: Placement) -> Status {
    let unit = |percent| Unit { percent, placement, charging: placement == Placement::InCase };
    Status::pair(unit(left), unit(right), Some(64))
}

impl Set {
    fn view(&self, name: &str, status: Status, settings: &Settings) -> View {
        let model = recognize(name, 0, None).unwrap();
        let forecast = Forecast::new(model.hours, [LEFT, RIGHT, ""].map(parse_curve));
        view::build(&view::Input {
            lang: self.gfx.lang(),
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
    }

    /// A window with rounded corners and a thin outline, like Windows draws them.
    fn window(&self, scale: f32, height: f32, draw: impl FnOnce(&mut Canvas, Sheet)) -> Result<Picture> {
        let size = |v: f32| (v * scale).round() as i32;
        let (w, h) = (size(ui::WIDTH), size(height));
        let whole = Rect::new(0.0, 0.0, ui::WIDTH, height);
        let mut c = Canvas::new(&self.gfx, w, h, scale)?;
        c.paint(self.window, |c| {
            draw(c, Sheet { theme: &self.theme, pointer: Pointer::default(), height, motion: Motion::default() });
            c.stroke(whole, 8.0, 1.0, self.theme.text.fade(0.14));
        });
        let mut picture = Picture::from(&c);
        c.paint(NOTHING, |c| c.fill(whole, 8.0, Color(1.0, 1.0, 1.0, 1.0)));
        picture.cut_out(&c);
        Ok(picture)
    }

    fn widget(&self, view: &View, scale: f32) -> Result<Picture> {
        let bar = Bar { thickness: 48.0, vertical: false };
        let size = |v: f32| (v * scale).ceil() as i32;
        let mut c =
            Canvas::new(&self.gfx, size(ui::widget_length(&self.gfx, view, bar, Fit::Full)), size(48.0), scale)?;
        c.paint(NOTHING, |c| ui::widget(c, view, &self.theme, bar, Fit::Full, Press::default()));
        Ok(Picture::from(&c))
    }

    /// The widget on a piece of the taskbar and its window, one above the other.
    fn hero(&self) -> Result<Picture> {
        const S: f32 = 2.5;
        const MARGIN: f32 = 28.0;
        let view = self.view(MINE, pair(80, 78, Placement::Worn), &Settings::default());
        let height = ui::main_height(&view);
        let (w, h) = (ui::WIDTH + 2.0 * MARGIN, MARGIN + height + 12.0 + 48.0);
        let size = |v: f32| (v * S).round() as i32;
        let bar = Rect::new(0.0, h - 48.0, w, 48.0);
        let mut c = Canvas::new(&self.gfx, size(w), size(h), S)?;
        c.paint(self.field, |c| {
            c.fill(bar, 0.0, self.taskbar);
            c.fill(Rect::new(0.0, bar.y, w, 1.0), 0.0, self.theme.text.fade(0.08));
        });
        let mut picture = Picture::from(&c);
        let middle = |picture: &Picture, part: &Picture| (picture.width - part.width) / 2;
        let widget = self.widget(&view, S)?;
        picture.place(&widget, middle(&picture, &widget), size(bar.y) as usize);
        let window = self.window(S, height, |c, sheet| drop(ui::main_page(c, sheet, &view, MINE)))?;
        picture.place(&window, middle(&picture, &window), size(MARGIN) as usize);
        c.paint(NOTHING, |c| c.fill(Rect::new(0.0, 0.0, w, h), 10.0, Color(1.0, 1.0, 1.0, 1.0)));
        picture.cut_out(&c);
        Ok(picture)
    }

    /// The chart, the settings and the window that counts episodes.
    fn windows(&self) -> Result<Picture> {
        const S: f32 = 1.7;
        const GAP: usize = 34;
        let settings = Settings { in_time: false, activity: Activity::Episode, ..Default::default() };
        let view = self.view(MINE, pair(80, 78, Placement::Worn), &settings);
        let on = Toggles { signal: 1.0, autostart: 1.0, update: Some(1.0), hide: 0.0 };
        let usage = view.usage.as_ref().unwrap();
        let all = [
            self.window(S, ui::usage_height(usage), |c, sheet| drop(ui::usage_page(c, sheet, usage, 1.0)))?,
            self.window(S, ui::TALLEST, |c, sheet| {
                drop(ui::settings_page(c, sheet, &settings, on, Notes::default()));
            })?,
            self.window(S, ui::main_height(&view), |c, sheet| drop(ui::main_page(c, sheet, &view, MINE)))?,
        ];
        Ok(row(&all, GAP))
    }

    /// What the widget looks like in different cases.
    fn states(&self) -> Result<Picture> {
        const S: f32 = 2.5;
        let time = Settings::default();
        let both = Settings { percents: Percents::Both, ..Default::default() };
        let games = Settings { in_time: false, ..Default::default() };
        let states = [
            self.view(MINE, pair(98, 97, Placement::Worn), &time),
            self.view("AirPods Pro", pair(60, 70, Placement::Worn), &both),
            self.view("WH-1000XM5", Status::whole(70), &time),
            self.view(MINE, pair(66, 64, Placement::Worn), &games),
            self.view(MINE, pair(14, 12, Placement::Worn), &time),
            self.view(MINE, pair(41, 38, Placement::InCase), &time),
        ];
        let widgets = states.iter().map(|v| self.widget(v, S)).collect::<Result<Vec<_>>>()?;
        let strip = row(&widgets, 40);
        let (w, h) = (strip.width as i32 + 80, strip.height as i32);
        let whole = Rect::new(0.0, 0.0, w as f32 / S, h as f32 / S);
        let mut c = Canvas::new(&self.gfx, w, h, S)?;
        c.paint(NOTHING, |c| c.fill(whole, 8.0, self.taskbar));
        let mut picture = Picture::from(&c);
        picture.place(&strip, 40, 0);
        Ok(picture)
    }
}

fn row(all: &[Picture], gap: usize) -> Picture {
    let width = all.iter().map(|p| p.width).sum::<usize>() + gap * (all.len() - 1);
    let height = all.iter().map(|p| p.height).max().unwrap();
    let mut whole = Picture { width, height, pixels: vec![[0; 4]; width * height] };
    let mut left = 0;
    for p in all {
        whole.place(p, left, (height - p.height) / 2);
        left += p.width + gap;
    }
    whole
}
