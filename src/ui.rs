//! What everything looks like. Draws on a canvas and returns clickable areas, knows nothing about windows.

use crate::forecast::BANDS;
use crate::gfx::{Align, Canvas, Color, Font, Gfx, Rect};
use crate::icons::{self, Fill};
use crate::lang::{Lang, Speaks, fill};
use crate::models::Form;
use crate::neighbors::Moves;
use crate::settings::{Activity, Percents, QUIETEST, SecondLine, Settings, audible};
use crate::theme::Theme;
use crate::update;
use crate::view::{Gauge, Kind, Level, Part, Usage, View};

/// The color of the charge. `calm` is used while everything is fine.
fn level_color(t: &Theme, level: Level, calm: Color) -> Color {
    match level {
        Level::Good | Level::Resting => calm,
        Level::Away => t.muted,
        Level::Charging => t.good,
        Level::LastMatch => t.caution,
        Level::Low => t.critical,
    }
}

fn level_fill(t: &Theme, level: Level, calm: Color) -> Color {
    match level {
        Level::LastMatch => t.caution_fill,
        Level::Charging => t.good_fill,
        _ => level_color(t, level, calm),
    }
}

/// The whole picture of the headphones: a pair or over-ear ones.
fn headset(c: &mut Canvas, v: &View, t: &Theme, color: Color, at: (f32, f32), k: f32) {
    let fills =
        v.buds.map(|(level, active)| Fill { level, color: if active { color } else { t.faint }, empty: t.faint });
    icons::whole(c, v.form, at, k, fills);
}

// ---------------------------------------------------------------- the widget on the taskbar

const PERCENT: Font = Font::text(14.0).bold();
const SECOND: Font = Font::small(11.0);
const PAD: f32 = 9.0;
const GAP: f32 = 8.0;
/// Earbuds without stems are wider than the rest, so on the taskbar they are a bit smaller.
fn icon_scale(form: Form) -> f32 {
    if form == Form::Bean { 0.9 } else { 1.0 }
}

fn icon_size(form: Form) -> (f32, f32) {
    let k = icon_scale(form);
    ((icons::whole_width(form) * k).ceil(), icons::HEIGHT * k)
}

/// Two lines don't fit below this: the taskbar can be made thin in Windows 11.
const TWO_LINES: f32 = 42.0;

/// How much room the widget has. From the full look to the narrowest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    Full,
    Percent,
    Icon,
}

/// The taskbar under the widget: thickness and direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    pub thickness: f32,
    pub vertical: bool,
}

/// The lines next to the icon that fit into this look.
fn lines(gfx: &Gfx, v: &View, bar: Bar, fit: Fit) -> (Option<String>, Option<String>) {
    if fit == Fit::Icon {
        return (None, None);
    }
    // On a vertical taskbar a line can't be wider than the taskbar itself.
    let fits = |s: &String, font| !bar.vertical || gfx.width(s, font) <= bar.thickness - 4.0;
    let Some(first) = &v.first else {
        // The only line takes the place of the percentage.
        return (v.second.clone().filter(|s| fits(s, PERCENT)), None);
    };
    let about = if v.level == Level::Away { "~" } else { "" };
    let one = || v.percent.map(|p| format!("{about}{}", gfx.lang().percent(p)));
    let first = Some(first.clone()).filter(|s| fits(s, PERCENT)).or_else(one);
    (first, v.second.clone().filter(|s| fit == Fit::Full && fits(s, SECOND)))
}

/// Length of the widget along the taskbar.
pub fn widget_length(gfx: &Gfx, v: &View, bar: Bar, fit: Fit) -> f32 {
    let (percent, second) = lines(gfx, v, bar, fit);
    if bar.vertical {
        let text = percent.map_or(0.0, |_| 4.0 + 17.0) + second.map_or(0.0, |_| 14.0);
        return 2.0 * PAD + icons::HEIGHT + text;
    }
    let icon = 2.0 * PAD + icon_size(v.form).0;
    let Some(percent) = percent else { return icon };
    // Room for two wide digits, so that the widget doesn't twitch on every percent.
    let first = gfx.width(&percent, PERCENT).max(gfx.width(&gfx.lang().percent(88), PERCENT));
    let second = second.map_or(0.0, |s| gfx.width(&s, SECOND));
    let text = match bar.thickness >= TWO_LINES {
        true => first.max(second),
        false if second > 0.0 => first + 6.0 + second,
        false => first,
    };
    icon + GAP + text.ceil()
}

/// What the button looks like under the mouse now.
#[derive(Clone, Copy, Default)]
pub struct Press {
    pub hover: f32,
    pub down: bool,
}

pub fn widget(c: &mut Canvas, v: &View, t: &Theme, bar: Bar, fit: Fit, press: Press) {
    let (percent, second) = lines(c.gfx(), v, bar, fit);
    let length = widget_length(c.gfx(), v, bar, fit);
    let (w, h) = if bar.vertical { (bar.thickness, length) } else { (length, bar.thickness) };

    // An almost transparent base: fully transparent pixels let clicks through.
    c.fill(Rect::new(0.0, 0.0, w, h), 0.0, Color(0.0, 0.0, 0.0, 0.005));
    let inset = if bar.thickness >= TWO_LINES { 4.0 } else { 2.0 };
    let button = match bar.vertical {
        true => Rect::new(inset, 0.0, w - 2.0 * inset, h),
        false => Rect::new(0.0, inset, w, h - 2.0 * inset),
    };
    c.fill(button, 4.0, if press.down { t.pressed } else { t.hover }.fade(press.hover));
    c.stroke(button, 4.0, 1.0, t.line.fade(press.hover * 0.8));

    // Those that are away have a color only while they charge in the case.
    let fill = if v.level == Level::Away { t.good_fill } else { level_fill(t, v.level, t.text) };
    let calm = matches!(v.level, Level::Good | Level::Charging | Level::Resting);
    let quiet = if calm { t.muted } else { level_color(t, v.level, t.text) };

    let (icon, k) = (icon_size(v.form), icon_scale(v.form));
    if bar.vertical {
        let mid = w / 2.0;
        headset(c, v, t, fill, (c.snap(mid - icon.0 / 2.0), c.snap(PAD + (icons::HEIGHT - icon.1) / 2.0)), k);
        let mut y = PAD + icons::HEIGHT + 4.0 + 8.5;
        if let Some(percent) = percent {
            c.text(&percent, PERCENT, mid, y, Align::Center, t.text);
            y += 15.0;
        }
        if let Some(second) = second {
            c.text(&second, SECOND, mid, y, Align::Center, quiet);
        }
        return;
    }

    headset(c, v, t, fill, (PAD, c.snap((h - icon.1) / 2.0)), k);
    let x = PAD + icon.0 + GAP;
    let mid = h / 2.0;
    match (percent, second) {
        (Some(percent), Some(second)) if h >= TWO_LINES => {
            c.text(&percent, PERCENT, x, mid - 7.5, Align::Left, t.text);
            c.text(&second, SECOND, x, mid + 8.5, Align::Left, quiet);
        }
        (Some(percent), second) => {
            let first = c.text(&percent, PERCENT, x, mid, Align::Left, t.text);
            if let Some(second) = second {
                c.text(&second, SECOND, x + first + 6.0, mid + 0.5, Align::Left, quiet);
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------- the flyout

pub const WIDTH: f32 = 340.0;
const MARGIN: f32 = 22.0;
const RIGHT: f32 = WIDTH - MARGIN;
const MID: f32 = WIDTH / 2.0;
/// The bar with buttons at the bottom, like in the quick settings of Windows 11.
const FOOTER: f32 = 48.0;
/// Rows of the settings: the middle of the first one and the distance between them.
const FIRST: f32 = 70.0;
const STEP: f32 = 38.0;
/// From a setting to what belongs to it.
const SUBSTEP: f32 = 31.0;

const fn rows(count: usize) -> f32 {
    FIRST + STEP * (count - 1) as f32 + 28.0
}

// Every page is as tall as what is on it.
pub const LANGUAGES_HEIGHT: f32 = 296.0;
/// No page is taller than this.
pub const TALLEST: f32 = settings_height(true);

/// The row with arrows is there only when there is somebody to change places with.
pub fn widget_height(moves: Option<Moves>) -> f32 {
    rows(4 + moves.is_some() as usize)
}

pub fn usage_height(usage: &Usage) -> f32 {
    if usage.wear.is_some() { 322.0 } else { 296.0 }
}

pub fn main_height(v: &View) -> f32 {
    if v.gauge.is_some() { 296.0 } else { 252.0 }
}

pub const fn settings_height(updates: bool) -> f32 {
    rows(if updates { 6 } else { 5 }) + SUBSTEP + FOOTER
}

const TITLE: Font = Font::display(26.0);
const BODY: Font = Font::text(14.0);
const CAPTION: Font = Font::small(12.0);
const GLYPH: Font = Font::icon(16.0);

mod glyph {
    pub const SETTINGS: &str = "\u{E713}";
    pub const BACK: &str = "\u{E72B}";
    pub const NEXT: &str = "\u{E76C}";
    pub const DOWN: &str = "\u{E70D}";
    pub const MINUS: &str = "\u{E738}";
    pub const PLUS: &str = "\u{E710}";
    pub const VOLUME: &str = "\u{E767}";
    pub const CHART: &str = "\u{E9D2}";
    pub const LANGUAGE: &str = "\u{E774}";
    pub const TO_RIGHT: &str = "\u{E72A}";
    pub const TO_TOP: &str = "\u{E74A}";
    pub const TO_BOTTOM: &str = "\u{E74B}";
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    OpenSettings,
    OpenUsage,
    OpenLanguages,
    OpenWidget,
    Back,
    /// A bar of the chart: shows its own numbers under the mouse.
    Band(usize),
    /// Count in time or in games.
    InTime(bool),
    /// Opens and closes the list of activities.
    List(bool),
    /// Games or something else to count in.
    Activity(Activity),
    Percents(Percents),
    SecondLine(SecondLine),
    /// The widget at the far end of the taskbar or by the clock.
    Corner(bool),
    /// Changes places with the widget of another program: with the one on the right or below, or with the opposite one.
    Move(bool),
    Shorter,
    Longer,
    Signal,
    /// The slider. It is dragged, and once it is let go the signal plays.
    Volume,
    PlaySignal,
    Autostart,
    AutoUpdate,
    HideWhenAway,
    OpenReleases,
    /// None follows Windows.
    Language(Option<Lang>),
    CopyReport,
    Quit,
}

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub rect: Rect,
    pub action: Action,
}

/// What is under the mouse and under the keyboard now.
#[derive(Clone, Copy, Default)]
pub struct Pointer {
    pub hover: Option<Action>,
    pub pressed: bool,
    pub focus: Option<Action>,
}

/// The window under a page.
#[derive(Clone, Copy)]
pub struct Sheet<'a> {
    pub theme: &'a Theme,
    pub pointer: Pointer,
    /// While the window goes from one page to another, it is not as tall as the page wants.
    pub height: f32,
}

/// A frame of the window: draws and collects the areas for clicks along the way.
struct Page<'a> {
    c: &'a mut Canvas,
    t: &'a Theme,
    pointer: Pointer,
    height: f32,
    hits: Vec<Hit>,
}

impl<'a> Page<'a> {
    fn new(c: &'a mut Canvas, sheet: Sheet<'a>) -> Self {
        Self { c, t: sheet.theme, pointer: sheet.pointer, height: sheet.height, hits: Vec::new() }
    }

    fn button(&mut self, rect: Rect, action: Action) {
        self.hits.push(Hit { rect, action });
        if self.pointer.hover == Some(action) {
            let color = if self.pointer.pressed { self.t.pressed } else { self.t.hover };
            self.c.fill(rect, 4.0, color);
            self.c.stroke(rect, 4.0, 1.0, self.t.line.fade(0.6));
        }
        if self.pointer.focus == Some(action) {
            self.c.stroke(rect.inflate(1.0), 5.0, 2.0, self.t.text);
        }
    }

    fn icon_button(&mut self, icon: &str, center: (f32, f32), action: Action) {
        self.icon_button_in(icon, center, action, self.t.text);
    }

    fn icon_button_in(&mut self, icon: &str, (x, y): (f32, f32), action: Action, color: Color) {
        self.button(Rect::new(x - 18.0, y - 16.0, 36.0, 32.0), action);
        self.c.text(icon, GLYPH, x, y, Align::Center, color);
    }

    fn label(&mut self, text: &str, y: f32) {
        self.c.text(text, BODY, MARGIN, y, Align::Left, self.t.text);
    }

    fn toggle(&mut self, y: f32, on: f32, action: Action) {
        let t = *self.t;
        let track = Rect::new(RIGHT - 40.0, y - 10.0, 40.0, 20.0);
        // The whole row can be clicked, not only the switch.
        self.hits.push(Hit { rect: Rect::new(MARGIN, y - 17.0, RIGHT - MARGIN, 34.0), action });
        self.c.fill(track, 10.0, t.accent.fade(on));
        self.c.stroke(track, 10.0, 1.0, t.muted.fade(1.0 - on));
        let r = if self.pointer.hover == Some(action) { 7.0 } else { 6.0 };
        let x = track.x + 10.0 + 20.0 * on;
        self.c.fill(Rect::new(x - r, y - r, 2.0 * r, 2.0 * r), r, t.muted.mix(t.on_accent, on));
        if self.pointer.focus == Some(action) {
            self.c.stroke(track.inflate(3.0), 13.0, 2.0, t.text);
        }
    }

    /// The slider of the volume, like the ones of Windows 11. One that is not `active` can't be moved.
    fn slider(&mut self, y: f32, volume: f32, active: bool) {
        let t = *self.t;
        let share = (volume - QUIETEST) / (100.0 - QUIETEST);
        let x = SLIDER + THUMB + share * SLIDER_WAY;
        // The thumb is translucent while the row is dimmed, so the track doesn't go under it.
        let (from, to) = (x - THUMB, x + THUMB);
        self.c.fill(Rect::new(SLIDER, y - 2.0, from - SLIDER, 4.0), 2.0, t.accent);
        self.c.fill(Rect::new(to, y - 2.0, RIGHT - to, 4.0), 2.0, t.muted.fade(0.6));
        let dot = |r: f32| Rect::new(x - r, y - r, 2.0 * r, 2.0 * r);
        self.c.fill(dot(THUMB), THUMB, t.popup());
        self.c.stroke(dot(THUMB), THUMB, 1.0, t.line);
        let r = match self.pointer.hover == Some(Action::Volume) {
            true if self.pointer.pressed => 4.5,
            true => 6.5,
            false => 5.5,
        };
        self.c.fill(dot(r), r, t.accent);
        let rect = Rect::new(SLIDER, y - 16.0, RIGHT - SLIDER, 32.0);
        if active {
            self.hits.push(Hit { rect, action: Action::Volume });
        }
        if self.pointer.focus == Some(Action::Volume) {
            self.c.stroke(Rect::new(SLIDER - 3.0, y - 13.0, rect.w + 6.0, 26.0), 13.0, 2.0, t.text);
        }
    }

    fn segments(&mut self, y: f32, options: &[(&str, Action, bool)]) {
        let t = *self.t;
        let widths: Vec<f32> = options.iter().map(|o| self.c.measure(o.0, BODY).ceil() + 22.0).collect();
        let total: f32 = widths.iter().sum();
        let mut x = RIGHT - total - 2.0;
        self.c.fill(Rect::new(x - 2.0, y - 16.0, total + 4.0, 32.0), 6.0, t.faint.fade(0.35));
        for (&(name, action, selected), w) in options.iter().zip(widths) {
            let rect = Rect::new(x, y - 14.0, w, 28.0);
            if selected {
                self.c.fill(rect, 4.0, if t.dark { t.text.fade(0.16) } else { t.on_accent.fade(0.95) });
                self.c.stroke(rect, 4.0, 1.0, t.line);
                self.hits.push(Hit { rect, action });
                if self.pointer.focus == Some(action) {
                    self.c.stroke(rect.inflate(1.0), 5.0, 2.0, t.text);
                }
            } else {
                self.button(rect, action);
            }
            self.c.text(name, BODY, x + w / 2.0, y, Align::Center, if selected { t.text } else { t.muted });
            x += w;
        }
    }

    /// Returns where the title ends.
    fn header(&mut self, title: &str) -> f32 {
        self.icon_button(glyph::BACK, (MARGIN + 8.0, 28.0), Action::Back);
        self.c.text(title, Font::text(15.0).bold(), MARGIN + 34.0, 28.0, Align::Left, self.t.text) + MARGIN + 34.0
    }

    fn footer(&mut self) {
        // Wider and taller than the window: no edges show up while the pages slide and the window grows.
        let bar = Rect::new(-WIDTH, self.height - FOOTER, 3.0 * WIDTH, TALLEST);
        self.c.fill(bar, 0.0, self.t.footer);
        self.c.fill(Rect { h: 1.0, ..bar }, 0.0, self.t.line);
    }

    fn footer_mid(&self) -> f32 {
        self.height - FOOTER / 2.0
    }

    /// The name of a setting that opens a list.
    fn choice(&mut self, text: &str, y: f32, action: Action) {
        let width = self.c.measure(text, BODY).ceil();
        self.button(Rect::new(MARGIN - 10.0, y - 16.0, width + 34.0, 32.0), action);
        self.label(text, y);
        self.c.text(glyph::DOWN, Font::icon(10.0), MARGIN + width + 12.0, y + 1.0, Align::Center, self.t.muted);
    }

    /// A list over the page. It slides out of the row at `y`, and the chosen line stands right on that row,
    /// as in the lists of Windows. While it is open, nothing else on the page can be pressed.
    fn list(&mut self, y: f32, names: &[(&str, Action)], chosen: usize, (open, shown): (bool, f32)) {
        const LINE: f32 = 30.0;
        const PAD: f32 = 4.0;
        const EDGE: f32 = 8.0;
        let t = *self.t;
        let width = names.iter().map(|n| self.c.measure(n.0, BODY)).fold(0.0, f32::max).ceil() + 44.0;
        let height = names.len() as f32 * LINE + 2.0 * PAD;
        let top = (y - PAD - LINE * (chosen as f32 + 0.5)).min(self.height - EDGE - height).max(EDGE);
        let start = y - LINE / 2.0;
        let (from, to) = (start + (top - start) * shown, start + LINE + (top + height - start - LINE) * shown);
        let sheet = Rect::new(MARGIN - 14.0, from, width, to - from);
        if open {
            self.hits.clear();
            self.hits.push(Hit { rect: Rect::new(0.0, 0.0, WIDTH, self.height), action: Action::List(false) });
        }
        let opacity = self.c.opacity;
        self.c.opacity = opacity * (shown * 3.0).min(1.0);
        for (grow, shade) in [(6.0, 0.03), (4.0, 0.04), (2.0, 0.06)] {
            let shadow = sheet.inflate(grow);
            self.c.fill(Rect { y: shadow.y + 3.0, ..shadow }, 8.0 + grow, Color::hex(0, shade));
        }
        self.c.fill(sheet, 8.0, t.popup());
        self.c.stroke(sheet, 8.0, 1.0, t.line);
        for (i, &(name, action)) in names.iter().enumerate() {
            let line = Rect::new(sheet.x + PAD, top + PAD + i as f32 * LINE, width - 2.0 * PAD, LINE);
            // Text can't be cut, so a line shows up only when the list has almost reached its end.
            let reached = (to - line.y - LINE).min(line.y - from) / 6.0 + 1.0;
            self.c.opacity = opacity * reached.clamp(0.0, 1.0).min(shown * 3.0);
            let rect = Rect { y: line.y + 1.0, h: LINE - 2.0, ..line };
            if i == chosen {
                self.c.fill(rect, 4.0, if t.dark { t.hover } else { t.text.fade(0.05) });
                self.c.fill(Rect::new(rect.x, line.y + 8.0, 3.0, LINE - 16.0), 1.5, t.accent);
            }
            if open {
                self.button(rect, action);
            }
            self.c.text(name, BODY, rect.x + 12.0, line.y + LINE / 2.0, Align::Left, t.text);
        }
        self.c.opacity = opacity;
    }

    /// A row that leads to another page.
    fn link(&mut self, text: &str, y: f32, action: Action) {
        self.button(Rect::new(MARGIN - 10.0, y - 17.0, RIGHT - MARGIN + 20.0, 34.0), action);
        self.label(text, y);
        self.c.text(glyph::NEXT, Font::icon(12.0), RIGHT - 6.0, y, Align::Center, self.t.muted);
    }
}

/// Where the slider of the volume begins, the radius of its thumb and how far the thumb goes.
const SLIDER: f32 = MARGIN + 34.0;
const THUMB: f32 = 9.0;
const SLIDER_WAY: f32 = RIGHT - SLIDER - 2.0 * THUMB;

/// The volume under the mouse.
pub fn volume_at(x: f32) -> f32 {
    let share = ((x - SLIDER - THUMB) / SLIDER_WAY).clamp(0.0, 1.0);
    audible(QUIETEST + share * (100.0 - QUIETEST))
}

/// Some languages need a long sentence for a workout: it is set a bit smaller, to stand in one line.
fn fitted(gfx: &Gfx, text: &str, font: Font) -> Font {
    let room = RIGHT - MARGIN;
    let width = gfx.width(text, font);
    if width > room { font.scaled(room / width) } else { font }
}

pub fn main_page(c: &mut Canvas, sheet: Sheet, v: &View, name: &str) -> Vec<Hit> {
    let t = sheet.theme;
    let mut p = Page::new(c, sheet);
    p.footer();
    p.c.text(&v.footer, CAPTION, MARGIN, p.footer_mid(), Align::Left, t.muted);
    if v.usage.is_some() {
        p.icon_button(glyph::CHART, (RIGHT - 49.0, p.footer_mid()), Action::OpenUsage);
    }
    p.icon_button(glyph::SETTINGS, (RIGHT - 9.0, p.footer_mid()), Action::OpenSettings);

    let Some(pieces) = v.gauge else {
        headset(p.c, v, t, t.good_fill, (MID - icons::whole_width(v.form) * 1.25, 66.0), 2.5);
        p.c.text(&v.title, Font::display(20.0), MID, 148.0, Align::Center, t.text);
        p.c.text(&v.detail, BODY, MID, 176.0, Align::Center, t.muted);
        return p.hits;
    };

    p.c.text(name, CAPTION, MARGIN, 25.0, Align::Left, t.muted);
    let gfx = p.c.gfx();
    let (title, detail) = (fitted(gfx, &v.title, TITLE), fitted(gfx, &v.detail, BODY));
    p.c.text(&v.title, title, MARGIN, 53.0, Align::Left, t.text);
    p.c.text(&v.detail, detail, MARGIN, 83.0, Align::Left, t.muted);
    // Not the accent color: for some it is orange or red and would look like a warning.
    let color = level_fill(t, v.level, t.good_fill);
    gauge(p.c, t, Rect::new(MARGIN, 107.0, RIGHT - MARGIN, 8.0), pieces, color);

    let column = (RIGHT - MARGIN) / v.parts.len().max(1) as f32;
    for (i, part) in v.parts.iter().enumerate() {
        // An earbud that is out is gray, as on the taskbar. Unless both are out with a low charge: then the color calls to charge.
        let color =
            if part.idle && (v.worn || v.level == Level::Resting) { t.faint } else { level_fill(t, v.level, t.text) };
        item(p.c, t, v.form, part, color, MARGIN + column * (i as f32 + 0.5));
    }
    p.hits
}

fn item(c: &mut Canvas, t: &Theme, form: Form, part: &Part, headset_color: Color, x: f32) {
    let color = match part.kind {
        _ if part.charging => t.good_fill,
        // The case is here for reference, the headphones are what matters.
        Kind::Case(_) => t.muted,
        _ => headset_color,
    };
    let fill = Fill { level: part.percent.map_or(0.0, |p| p as f32 / 100.0), color, empty: t.faint };
    const TOP: f32 = 135.0;
    const K: f32 = 2.4;
    match part.kind {
        Kind::Case(shape) => icons::case(c, shape, x, TOP, K, fill),
        Kind::Whole => icons::whole(c, form, (x - icons::whole_width(form) * K / 2.0, TOP), K, [fill; 2]),
        side => icons::bud(c, form, side == Kind::Right, (x - icons::width(form) * K / 2.0, TOP), K, fill),
    }
    let percent = part.percent.map_or("–".into(), |p| c.lang().percent(p));
    c.text(&percent, Font::text(15.0).bold(), x, TOP + 63.0, Align::Center, t.text);
    c.text(part.caption, CAPTION, x, TOP + 83.0, Align::Center, t.muted);
}

/// The bar cut into games or hours: it is enough for as many as there are filled whole pieces.
/// The tail that is not enough for a whole one is paler. If there is nothing but the tail, it is bright.
fn gauge(c: &mut Canvas, t: &Theme, r: Rect, gauge: Gauge, color: Color) {
    const CUT: f32 = 3.0;
    // Over-ear headphones can last for forty games: such small pieces can't be counted.
    let (cells, left) = match gauge.cells {
        n @ 0..=13 => (n.max(1), gauge.left),
        n => (1, gauge.left / n as f32),
    };
    let width = (r.w - CUT * (cells - 1) as f32) / cells as f32;
    for i in 0..cells {
        let cell = Rect::new(r.x + i as f32 * (width + CUT), r.y, width, r.h);
        let radius = 4.0f32.min(width / 2.0);
        c.fill(cell, radius, t.faint.fade(0.6));
        let part = (left - i as f32).clamp(0.0, 1.0);
        if part * width > 1.5 {
            let bright = part > 0.999 || left < 1.0;
            let clip = Rect::new(cell.x, cell.y, part * width, cell.h);
            c.clipped(clip, |c| c.fill(cell, radius, color.fade(if bright { 1.0 } else { 0.45 })));
        }
    }
}

/// The drain chart. Across goes the charge from full to empty, up goes the time each ten percent takes.
/// Time and not percent an hour: this way the area of the bars is the battery life, and a cliff at the end stands out.
/// `grow` from 0 to 1: the bars grow from left to right.
pub fn usage_page(c: &mut Canvas, sheet: Sheet, usage: &Usage, grow: f32) -> Vec<Hit> {
    let (lang, t, pointer) = (c.lang(), sheet.theme, sheet.pointer);
    let mut p = Page::new(c, sheet);
    p.header(lang.usage_title);
    let chosen = [pointer.hover, pointer.focus].into_iter().flatten().find_map(|a| match a {
        Action::Band(band) => Some(band),
        _ => None,
    });
    p.footer();
    p.c.text(&usage.note(chosen, lang), CAPTION, MARGIN, p.footer_mid(), Align::Left, t.muted);

    // The legend and the details in one: the numbers change in place, no tooltips needed.
    p.c.text(&Usage::range(chosen, lang), CAPTION, MARGIN, 61.0, Align::Left, t.muted);
    let inks = [t.text, t.text.fade(0.5)];
    let several = usage.batteries.len() > 1;
    for (i, (battery, ink)) in usage.batteries.iter().zip(inks).enumerate() {
        let mut x = MARGIN + i as f32 * (RIGHT - MARGIN) / 2.0;
        if several {
            p.c.fill(Rect::new(x, 79.0, 8.0, 8.0), 2.0, ink);
            x += 14.0;
        }
        x += p.c.text(battery.name, CAPTION, x, 83.0, Align::Left, t.muted) + 7.0;
        let time = lang.duration(battery.minutes(chosen));
        p.c.text(&time, BODY.bold(), x, 82.5, Align::Left, t.text);
    }

    const TOP: f32 = 108.0;
    const BASE: f32 = 214.0;
    let plot = RIGHT - MARGIN - 46.0;
    let longest = usage.batteries.iter().flat_map(|b| b.stretches).map(|s| s.minutes).fold(1.0, f32::max);
    let height = |minutes: f32| (BASE - TOP) * minutes / longest;

    let column = plot / BANDS as f32;
    let width = if several { 9.0 } else { 14.0 };
    let group = width * usage.batteries.len() as f32 + if several { 2.0 } else { 0.0 };
    let mut bars = Vec::new();
    for place in 0..BANDS {
        let band = BANDS - 1 - place;
        let left = MARGIN + column * place as f32;
        let rect = Rect::new(left, TOP - 6.0, column, BASE - TOP + 6.0);
        p.hits.push(Hit { rect, action: Action::Band(band) });
        if chosen == Some(band) {
            p.c.fill(rect, 4.0, t.hover);
        }
        if pointer.focus == Some(Action::Band(band)) {
            p.c.stroke(rect.inflate(1.0), 5.0, 2.0, t.text);
        }
        let risen = ((grow - place as f32 * 0.05) / 0.55).clamp(0.0, 1.0);
        for (i, (battery, ink)) in usage.batteries.iter().zip(inks).enumerate() {
            let stretch = battery.stretches[band];
            let x = p.c.snap(left + (column - group) / 2.0 + i as f32 * (width + 2.0));
            bars.push((x, height(stretch.minutes) * risen, stretch.measured, ink));
        }
    }

    let step = [5.0, 10.0, 20.0, 30.0, 60.0, 120.0, 180.0, 300.0, 600.0].into_iter().find(|s| longest / s < 3.0);
    for minutes in step.iter().flat_map(|s| [*s, 2.0 * s]).filter(|m| *m <= longest) {
        let y = p.c.snap(BASE - height(minutes));
        p.c.text(&lang.duration(minutes), CAPTION, RIGHT, y, Align::Right, t.muted);
        // The bars are translucent, and a line under them would show through: draw it only in the gaps.
        let mut from = MARGIN;
        for &(x, ..) in bars.iter().filter(|(_, h, measured, _)| *measured && BASE - h < y + 1.0) {
            p.c.fill(Rect::new(from, y, x - from, 1.0), 0.0, t.line);
            from = x + width;
        }
        p.c.fill(Rect::new(from, y, MARGIN + plot - from, 1.0), 0.0, t.line);
    }
    for (x, h, measured, ink) in bars {
        // Only the top is rounded: the bottom stands on the axis, the rest is cut off.
        let bar = Rect::new(x, BASE - h, width, h + 4.0);
        p.c.clipped(Rect::new(x, BASE - h, width, h), |c| match measured {
            true => c.fill(bar, 3.0, ink),
            false => c.stroke(bar, 3.0, 1.0, ink),
        });
    }
    p.c.fill(Rect::new(MARGIN, BASE, plot, 1.0), 0.0, t.faint);
    for (percent, x, align) in
        [(100, MARGIN, Align::Left), (50, MARGIN + plot / 2.0, Align::Center), (0, MARGIN + plot, Align::Right)]
    {
        p.c.text(&lang.percent(percent), CAPTION, x, BASE + 14.0, align, t.muted);
    }
    if let Some(wear) = &usage.wear {
        p.c.text(wear, CAPTION, MARGIN, BASE + 41.0, Align::Left, t.text);
    }
    p.hits
}

/// Positions of the switches from 0 to 1: the window animates them.
#[derive(Clone, Copy, Default)]
pub struct Toggles {
    pub signal: f32,
    pub autostart: f32,
    /// None when somebody else brings the updates.
    pub update: Option<f32>,
    pub hide: f32,
}

/// What else the settings have to tell.
#[derive(Clone, Copy, Default)]
pub struct Notes<'a> {
    /// The report has just got to the clipboard.
    pub copied: bool,
    /// A newer version that could not be installed by itself.
    pub newer: Option<&'a str>,
    /// The list of activities is open, and how far it has slid out.
    pub list: (bool, f32),
}

pub fn settings_page(c: &mut Canvas, sheet: Sheet, s: &Settings, on: Toggles, notes: Notes) -> Vec<Hit> {
    let (lang, t) = (c.lang(), sheet.theme);
    let mut p = Page::new(c, sheet);
    let title = p.header(lang.settings);
    let (version, ink) = match notes.newer {
        Some(newer) => (format!("{} → {newer}", update::VERSION), t.accent),
        None => (update::VERSION.into(), t.muted),
    };
    let width = p.c.measure(&version, CAPTION).ceil();
    let x = title + 10.0;
    p.button(Rect::new(x - 6.0, 17.0, width + 12.0, 24.0), Action::OpenReleases);
    p.c.text(&version, CAPTION, x, 29.0, Align::Left, ink);
    p.icon_button(glyph::LANGUAGE, (RIGHT - 9.0, 28.0), Action::OpenLanguages);

    let words = lang.words(s.activity);
    let mut y = FIRST;
    p.link(lang.widget, y, Action::OpenWidget);

    y += STEP;
    p.label(lang.count_in, y);
    p.segments(
        y,
        &[(lang.show_time, Action::InTime(true), s.in_time), (words.many, Action::InTime(false), !s.in_time)],
    );

    y += STEP;
    let row = y;
    if s.in_time {
        p.label(lang.warn_at, y)
    } else {
        p.choice(words.length, y, Action::List(true))
    };
    p.icon_button(glyph::MINUS, (RIGHT - 114.0, y), Action::Shorter);
    let minutes = fill(lang.minutes, [("m", &s.enough_minutes().to_string())]);
    p.c.text(&minutes, BODY, RIGHT - 65.0, y, Align::Center, t.text);
    p.icon_button(glyph::PLUS, (RIGHT - 16.0, y), Action::Longer);

    y += STEP;
    p.label(lang.low_sound, y);
    p.toggle(y, on.signal, Action::Signal);

    // The volume belongs to the signal: it has no name of its own, stands closer and goes dim together with it.
    // It doesn't go away: the window stands on the taskbar, and the switch would move from under the mouse.
    y += SUBSTEP;
    let opacity = p.c.opacity;
    p.c.opacity = opacity * (0.4 + 0.6 * on.signal);
    let speaker = (MARGIN + 8.0, y);
    if s.signal {
        p.icon_button(glyph::VOLUME, speaker, Action::PlaySignal);
    } else {
        p.c.text(glyph::VOLUME, GLYPH, speaker.0, speaker.1, Align::Center, t.text);
    }
    p.slider(y, s.volume, s.signal);
    p.c.opacity = opacity;

    y += STEP;
    p.label(lang.autostart, y);
    p.toggle(y, on.autostart, Action::Autostart);

    if let Some(on) = on.update {
        y += STEP;
        p.label(lang.auto_update, y);
        p.toggle(y, on, Action::AutoUpdate);
    }

    p.footer();
    let [quit_width, report_width] = [lang.quit, lang.copy_report].map(|s| p.c.measure(s, CAPTION).ceil());
    let y = p.footer_mid();
    let mut link = |text: &str, x: f32, width: f32, action| {
        p.button(Rect::new(x - 10.0, y - 16.0, width + 20.0, 32.0), action);
        p.c.text(text, CAPTION, x + width / 2.0, y, Align::Center, t.text);
    };
    link(lang.quit, MARGIN, quit_width, Action::Quit);
    // The width doesn't depend on the label: the button doesn't jump when it changes.
    link(
        if notes.copied { lang.copied } else { lang.copy_report },
        RIGHT - report_width,
        report_width,
        Action::CopyReport,
    );
    if notes.list.1 > 0.0 {
        let names = Activity::ALL.map(|a| (lang.words(a).many, Action::Activity(a)));
        p.list(row, &names, s.activity as usize, notes.list);
    }
    p.hits
}

/// What the widget shows and where it stands. It changes on the taskbar right away, so there is no preview here.
pub fn widget_page(c: &mut Canvas, sheet: Sheet, s: &Settings, on: Toggles, moves: Option<Moves>) -> Vec<Hit> {
    let (lang, t) = (c.lang(), sheet.theme);
    let mut p = Page::new(c, sheet);
    p.header(lang.widget);

    let mut y = FIRST;
    p.label(lang.percents, y);
    let option = |name, percents| (name, Action::Percents(percents), s.percents == percents);
    p.segments(
        y,
        &[
            option(lang.show_one, Percents::One),
            option(lang.show_both, Percents::Both),
            option(lang.show_nothing, Percents::Nothing),
        ],
    );

    y += STEP;
    p.label(lang.second_line, y);
    let option = |name, line| (name, Action::SecondLine(line), s.second() == line);
    let options = [
        option(lang.words(s.activity).many, SecondLine::Matches),
        option(lang.show_time, SecondLine::Time),
        option(lang.show_nothing, SecondLine::Nothing),
    ];
    // Whoever counts in time has no games to show.
    p.segments(y, if s.in_time { &options[1..] } else { &options });

    y += STEP;
    p.label(lang.position, y);
    p.segments(
        y,
        &[(lang.on_the_left, Action::Corner(true), s.corner), (lang.by_the_clock, Action::Corner(false), !s.corner)],
    );

    if let Some(Moves { sides, vertical }) = moves {
        y += STEP;
        p.label(lang.order, y);
        let arrows = if vertical { [glyph::TO_TOP, glyph::TO_BOTTOM] } else { [glyph::BACK, glyph::TO_RIGHT] };
        for (i, x) in [RIGHT - 56.0, RIGHT - 16.0].into_iter().enumerate() {
            p.icon_button_in(arrows[i], (x, y), Action::Move(i == 1), if sides[i] { t.text } else { t.faint });
        }
    }

    y += STEP;
    p.label(lang.hide_when_away, y);
    p.toggle(y, on.hide, Action::HideWhenAway);
    p.hits
}

/// The list of languages, each in its own words: whoever opened it by accident will find the way back.
pub fn language_page(c: &mut Canvas, sheet: Sheet, s: &Settings) -> Vec<Hit> {
    const ROWS: usize = 7;
    const HEIGHT: f32 = 31.0;
    let (lang, t) = (c.lang(), sheet.theme);
    let mut p = Page::new(c, sheet);
    p.header(lang.language);
    let width = (RIGHT - MARGIN + 20.0 - 4.0) / 2.0;
    let options = [None].into_iter().chain(Lang::all().map(Some));
    for (i, option) in options.enumerate() {
        let x = MARGIN - 10.0 + (i / ROWS) as f32 * (width + 4.0);
        let rect = Rect::new(x, 57.0 + (i % ROWS) as f32 * (HEIGHT + 1.0), width, HEIGHT);
        if s.language == option {
            p.c.fill(rect, 4.0, t.hover);
            p.c.fill(Rect::new(x, rect.y + 8.0, 3.0, HEIGHT - 16.0), 1.5, t.accent);
        }
        p.button(rect, Action::Language(option));
        let name = option.map_or(lang.same_as_windows, |l| l.name);
        p.c.text(name, BODY, x + 12.0, rect.y + HEIGHT / 2.0, Align::Left, t.text);
    }
    p.hits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slider_reaches_both_ends() {
        assert_eq!([-50.0, SLIDER, RIGHT, WIDTH + 50.0].map(volume_at), [QUIETEST, QUIETEST, 100.0, 100.0]);
        assert_eq!(volume_at(SLIDER + THUMB + SLIDER_WAY / 2.0), 55.0);
        // Even on a display with the scale of 300% every pixel is a place of its own.
        assert!(volume_at(200.0) < volume_at(200.0 + 1.0 / 3.0));
    }

    /// Room for a text next to what stands in the same row.
    #[test]
    fn every_language_fits() {
        let mut gfx = Gfx::new(Lang::ENGLISH.tag).unwrap();
        // Without the Windows 11 fonts the widths mean nothing: the test server runs Windows Server.
        if !gfx.has_font(BODY) {
            return;
        }
        let whole = RIGHT - MARGIN;
        let mut wide = Vec::new();
        for lang in Lang::all() {
            gfx.tag = lang.tag;
            let mut check = |text: &str, font: Font, room: f32| {
                let width = gfx.width(text, font);
                if width > room {
                    wide.push(format!("{} {width:.0} > {room:.0}: {text}", lang.tag));
                }
            };
            // What `fitted` may still do with them.
            let (long_title, long) = (whole * 26.0 / 20.0, whole * 14.0 / 12.5);
            let time = lang.duration(9.0 * 60.0 + 59.0);
            let about = fill(lang.about, [("n", &time)]);
            let rate = fill(lang.about, [("n", &lang.percent(format!("8{}8", lang.decimal)))]);
            for text in [lang.charging, lang.taken_off, lang.in_case] {
                check(text, TITLE, whole);
            }
            check(&fill(lang.time_left, [("time", &time)]), TITLE, whole);
            for text in [lang.connecting, lang.unknown, lang.away] {
                check(text, Font::display(20.0), whole);
            }
            let both = [88, 100].map(|p| format!("~{}", lang.percent(p)));
            let both = fill(lang.two_rates, [("left", &both[0]), ("right", &both[1])]);
            check(&both, Font::display(20.0), whole);
            let detail = [
                fill(lang.left_until, [("time", &about), ("clock", "10:08 PM")]),
                fill(lang.charge_soon, [("time", &lang.duration(59.0))]),
                fill(lang.last_seen, [("percent", &lang.percent(88)), ("ago", &lang.ago(59.0 * 60.0))]),
                fill(lang.full_at, [("clock", "10:08 PM")]),
                lang.in_case.into(),
                fill(lang.already_time, [("time", &about)]),
                fill(lang.full_charge, [("time", &about)]),
                fill(lang.until, [("clock", "10:08 PM")]),
                fill(lang.until_about, [("clock", "10:08 PM")]),
                fill(lang.charge_by, [("clock", "10:08 PM")]),
            ];
            detail.iter().for_each(|text| check(text, BODY, whole));
            check(lang.connecting_hint, BODY, whole);
            [lang.unknown_hint, lang.away_hint].iter().for_each(|text| check(text, BODY, whole));

            // Two buttons stand to the right of the drain.
            for text in [lang.drain, lang.usual_drain] {
                check(&fill(text, [("rate", &rate)]), CAPTION, whole - 72.0);
            }
            check(&fill(lang.full_at, [("clock", "10:08 PM")]), CAPTION, whole - 72.0);
            check(&fill(lang.case_was, [("percent", &lang.percent(88))]), CAPTION, whole - 72.0);
            let both = fill(lang.two_rates, [("left", &lang.percent(28)), ("right", &lang.percent(28))]);
            let wear = fill(lang.two_rates, [("left", &lang.percent("−28")), ("right", &lang.percent("−28"))]);
            check(&fill(lang.wear, [("n", "36"), ("change", &wear)]), CAPTION, whole);
            let notes = [&*fill(lang.drain, [("rate", &both)]), lang.little_data, lang.empty_bar, lang.from_specs];
            notes.iter().for_each(|text| check(text, CAPTION, whole));
            for text in [lang.left_bud, lang.right_bud, lang.case, lang.bud_charging, lang.bud_out, lang.bud_in_case] {
                check(text, CAPTION, whole / 3.0 - 6.0);
            }
            check(lang.bud_offline, CAPTION, whole / 3.0 - 6.0);
            for (name, time) in [(lang.left_bud, &time), (lang.right_bud, &time)] {
                let name = gfx.width(name, CAPTION) + 21.0;
                check(time, BODY.bold(), whole / 2.0 - name - 3.0);
            }
            check(&lang.duration(20.0), CAPTION, 42.0);

            let header = Font::text(15.0).bold();
            check(lang.usage_title, header, whole - 34.0);
            [lang.settings, lang.language].iter().for_each(|text| check(text, header, whole - 70.0));
            for (label, options) in [
                (lang.percents, &[lang.show_one, lang.show_both, lang.show_nothing][..]),
                (lang.position, &[lang.on_the_left, lang.by_the_clock]),
            ] {
                let segments: f32 = options.iter().map(|o| gfx.width(o, BODY).ceil() + 22.0).sum();
                check(label, BODY, whole - segments - 12.0);
            }
            for activity in Activity::ALL {
                let words = lang.words(activity);
                for (text, count) in [(lang.enough, 1), (lang.enough, 8), (lang.not_enough, 0)] {
                    check(&lang.pieces(text, activity, count), TITLE, long_title);
                }
                let detail = [(lang.charge_while_off, 0), (lang.not_yet, 0), (lang.already, 1), (lang.already, 28)];
                detail.iter().for_each(|(text, count)| check(&lang.pieces(text, activity, *count), BODY, long));
                let enough = lang.pieces(lang.enough, activity, 8);
                check(&fill(lang.enough_with_time, [("enough", &enough), ("time", &about)]), BODY, long);
                check(words.length, BODY, whole - 158.0);
                for (label, options) in [
                    (lang.count_in, &[lang.show_time, words.many][..]),
                    (lang.second_line, &[words.many, lang.show_time, lang.show_nothing]),
                ] {
                    let segments: f32 = options.iter().map(|o| gfx.width(o, BODY).ceil() + 22.0).sum();
                    check(label, BODY, whole - segments - 12.0);
                }
            }
            check(lang.widget, header, whole - 34.0);
            check(lang.order, BODY, whole - 84.0);
            check(lang.warn_at, BODY, whole - 140.0);
            check(&fill(lang.minutes, [("m", "180")]), BODY, 62.0);
            [lang.low_sound, lang.autostart, lang.auto_update, lang.hide_when_away]
                .iter()
                .for_each(|text| check(text, BODY, whole - 52.0));
            check(lang.copied, CAPTION, gfx.width(lang.copy_report, CAPTION).ceil());
            check(lang.quit, CAPTION, whole - 28.0 - gfx.width(lang.copy_report, CAPTION));
            let column = (whole + 16.0) / 2.0 - 20.0;
            [lang.name, lang.same_as_windows].iter().for_each(|text| check(text, BODY, column));
        }
        assert!(wide.is_empty(), "\n{}", wide.join("\n"));
    }
}
