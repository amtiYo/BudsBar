//! Takes the pictures for the README: the real interface drawn into files, no screenshots needed.
//!   cargo run --release --example pictures

mod shared;

use budsbar::forecast::Forecast;
use budsbar::gfx::{Align, Canvas, Color, Font, Gfx, Rect};
use budsbar::lang::Lang;
use budsbar::models::recognize;
use budsbar::settings::{SecondLine, Settings, parse_curve};
use budsbar::status::{Placement, Status, Unit};
use budsbar::theme::Theme;
use budsbar::ui::{self, Bar, Fit, Notes, Pointer, Press, Toggles};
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
    for tag in ["en", "ru", "uk"] {
        for dark in [true, false] {
            let (field, taskbar, window) =
                if dark { (0x111317, 0x202020, 0x2B2B2B) } else { (0xDDE1E9, 0xF3F3F3, 0xF7F7F7) };
            let set = Set {
                gfx: Gfx::new(Lang::find(tag).unwrap())?,
                theme: Theme::new(dark, None),
                field: Color::hex(field, 1.0),
                taskbar: Color::hex(taskbar, 1.0),
                window: Color::hex(window, 1.0),
            };
            let path = |name: &str| -> PathBuf {
                format!("docs/images/{tag}/{name}-{}.png", if dark { "dark" } else { "light" }).into()
            };
            set.corner()?.save(&path("hero"))?;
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
    fn view(&self, name: &str, status: Status, second_line: SecondLine) -> View {
        let model = recognize(name, 0, None).unwrap();
        let forecast = Forecast::new(model.hours, [LEFT, RIGHT, ""].map(parse_curve));
        view::build(&view::Input {
            lang: self.gfx.lang,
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
    }

    /// A window with rounded corners and a thin outline, like Windows draws them.
    fn window(&self, scale: f32, draw: impl FnOnce(&mut Canvas)) -> Result<Picture> {
        let size = |v: f32| (v * scale).round() as i32;
        let (w, h) = (size(ui::FLYOUT.0), size(ui::FLYOUT.1));
        let whole = Rect::new(0.0, 0.0, ui::FLYOUT.0, ui::FLYOUT.1);
        let mut c = Canvas::new(&self.gfx, w, h, scale)?;
        c.paint(self.window, |c| {
            draw(c);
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

    /// The corner of the screen: the taskbar with the widget and the window above it.
    fn corner(&self) -> Result<Picture> {
        const S: f32 = 2.5;
        const SIZE: (f32, f32) = (440.0, 380.0);
        let size = |v: f32| (v * S).round() as i32;
        let bar = Rect::new(0.0, SIZE.1 - 48.0, SIZE.0, 48.0);
        let mut c = Canvas::new(&self.gfx, size(SIZE.0), size(SIZE.1), S)?;
        c.paint(self.field, |c| {
            c.fill(bar, 0.0, self.taskbar);
            c.fill(Rect::new(0.0, bar.y, SIZE.0, 1.0), 0.0, self.theme.text.fade(0.08));
            for (text, y) in [("21:40", 16.0), ("24.12.2026", 32.0)] {
                c.text(text, Font::small(12.0), SIZE.0 - 16.0, bar.y + y, Align::Right, self.theme.text);
            }
        });
        let mut picture = Picture::from(&c);
        let view = self.view(MINE, pair(78, 80, Placement::Worn), SecondLine::Matches);
        let widget = self.widget(&view, S)?;
        let right = picture.width - size(92.0) as usize;
        picture.place(&widget, right - widget.width, size(bar.y) as usize);
        let window = self.window(S, |c| drop(ui::main_page(c, &view, &self.theme, MINE, Pointer::default())))?;
        let left = picture.width - window.width - size(12.0) as usize;
        picture.place(&window, left, size(bar.y - 12.0) as usize - window.height);
        c.paint(NOTHING, |c| c.fill(Rect::new(0.0, 0.0, SIZE.0, SIZE.1), 10.0, Color(1.0, 1.0, 1.0, 1.0)));
        picture.cut_out(&c);
        Ok(picture)
    }

    /// The chart, the last game and the settings side by side.
    fn windows(&self) -> Result<Picture> {
        const S: f32 = 1.7;
        const GAP: usize = 34;
        let (t, none) = (&self.theme, Pointer::default());
        let last = self.view(MINE, pair(27, 30, Placement::Worn), SecondLine::Matches);
        let on = Toggles { signal: 1.0, autostart: 1.0, update: Some(1.0), hide: 0.0 };
        let all = [
            self.window(S, |c| drop(ui::usage_page(c, last.usage.as_ref().unwrap(), t, none, 1.0)))?,
            self.window(S, |c| drop(ui::main_page(c, &last, t, MINE, none)))?,
            self.window(S, |c| drop(ui::settings_page(c, &Settings::default(), on, Notes::default(), t, none)))?,
        ];
        Ok(row(&all, GAP))
    }

    /// What the widget looks like in different cases.
    fn states(&self) -> Result<Picture> {
        const S: f32 = 2.5;
        use SecondLine::{Matches, Time};
        let states = [
            self.view(MINE, pair(97, 98, Placement::Worn), Matches),
            self.view("AirPods Pro", pair(60, 60, Placement::Worn), Time),
            self.view("WH-1000XM5", Status::whole(70), Matches),
            self.view(MINE, pair(27, 30, Placement::Worn), Matches),
            self.view(MINE, pair(12, 14, Placement::Worn), Matches),
            self.view(MINE, pair(38, 41, Placement::InCase), Matches),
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
    let height = all[0].height;
    let mut whole = Picture { width, height, pixels: vec![[0; 4]; width * height] };
    let mut left = 0;
    for p in all {
        whole.place(p, left, 0);
        left += p.width + gap;
    }
    whole
}
