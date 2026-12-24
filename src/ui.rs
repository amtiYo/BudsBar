//! Как всё выглядит. Рисует на холсте и возвращает кликабельные области, окон не знает.

use crate::forecast::BANDS;
use crate::gfx::{Align, Canvas, Color, Font, Gfx, Rect};
use crate::icons::{self, Fill};
use crate::models::Form;
use crate::settings::{SecondLine, Settings};
use crate::theme::Theme;
use crate::view::{self, Gauge, Kind, Level, Part, Usage, View};

/// Рисунок наушников целиком: пара или полноразмерные.
fn headset(c: &mut Canvas, v: &View, t: &Theme, color: Color, at: (f32, f32), k: f32) {
    let fills = v.buds.map(|(level, active)| Fill { level, color: if active { color } else { t.faint }, empty: t.faint });
    icons::whole(c, v.form, at, k, fills);
}

// ---------------------------------------------------------------- виджет на панели

const PERCENT: Font = Font::text(14.0).bold();
const SECOND: Font = Font::small(11.0);
const PAD: f32 = 9.0;
const GAP: f32 = 8.0;
/// Капельки шире остальных, поэтому на панели они чуть меньше.
fn icon_scale(form: Form) -> f32 {
    if form == Form::Bean { 0.9 } else { 1.0 }
}

fn icon_size(form: Form) -> (f32, f32) {
    let k = icon_scale(form);
    ((icons::whole_width(form) * k).ceil(), icons::HEIGHT * k)
}

/// Ниже этого две строки не помещаются: в Windows 11 панель можно сделать тонкой.
const TWO_LINES: f32 = 42.0;

/// Сколько места есть у виджета. От полного вида к самому узкому.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    Full,
    Percent,
    Icon,
}

/// Панель задач, на которой стоит виджет: толщина и направление.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    pub thickness: f32,
    pub vertical: bool,
}

/// Строки рядом с иконкой, которые помещаются в этот вид.
fn lines<'a>(gfx: &Gfx, v: &'a View, bar: Bar, fit: Fit) -> (Option<String>, Option<&'a str>) {
    let percent = v.percent.filter(|_| fit != Fit::Icon).map(|p| format!("{p}%"));
    let second = v.second.as_deref().filter(|_| percent.is_some() && fit == Fit::Full);
    // На вертикальной панели строка не может быть шире самой панели.
    let second = second.filter(|s| !bar.vertical || gfx.width(s, SECOND) <= bar.thickness - 4.0);
    (percent, second)
}

/// Длина виджета вдоль панели.
pub fn widget_length(gfx: &Gfx, v: &View, bar: Bar, fit: Fit) -> f32 {
    let (percent, second) = lines(gfx, v, bar, fit);
    if bar.vertical {
        let text = percent.map_or(0.0, |_| 4.0 + 17.0) + second.map_or(0.0, |_| 14.0);
        return 2.0 * PAD + icons::HEIGHT + text;
    }
    let icon = 2.0 * PAD + icon_size(v.form).0;
    let Some(percent) = percent else { return icon };
    // Запас под две широкие цифры, чтобы виджет не дёргался на каждом проценте.
    let first = gfx.width(&percent, PERCENT).max(gfx.width("88%", PERCENT));
    let second = second.map_or(0.0, |s| gfx.width(s, SECOND));
    let text = match bar.thickness >= TWO_LINES {
        true => first.max(second),
        false if second > 0.0 => first + 6.0 + second,
        false => first,
    };
    icon + GAP + text.ceil()
}

/// Как сейчас выглядит кнопка под мышкой.
#[derive(Clone, Copy, Default)]
pub struct Press {
    pub hover: f32,
    pub down: bool,
}

pub fn widget(c: &mut Canvas, v: &View, t: &Theme, bar: Bar, fit: Fit, press: Press) {
    let (percent, second) = lines(c.gfx(), v, bar, fit);
    let length = widget_length(c.gfx(), v, bar, fit);
    let (w, h) = if bar.vertical { (bar.thickness, length) } else { (length, bar.thickness) };

    // Почти прозрачная подложка: полностью прозрачные пиксели пропускают клики насквозь.
    c.fill(Rect::new(0.0, 0.0, w, h), 0.0, Color(0.0, 0.0, 0.0, 0.005));
    let inset = if bar.thickness >= TWO_LINES { 4.0 } else { 2.0 };
    let button = match bar.vertical {
        true => Rect::new(inset, 0.0, w - 2.0 * inset, h),
        false => Rect::new(0.0, inset, w, h - 2.0 * inset),
    };
    c.fill(button, 4.0, if press.down { t.pressed } else { t.hover }.fade(press.hover));
    c.stroke(button, 4.0, 1.0, t.line.fade(press.hover * 0.8));

    let fill = t.level_fill(v.level, t.text);
    let calm = matches!(v.level, Level::Good | Level::Charging | Level::Resting);
    let quiet = if calm { t.muted } else { t.level(v.level, t.text) };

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
            c.text(second, SECOND, mid, y, Align::Center, quiet);
        }
        return;
    }

    headset(c, v, t, fill, (PAD, c.snap((h - icon.1) / 2.0)), k);
    let x = PAD + icon.0 + GAP;
    let mid = h / 2.0;
    match (percent, second) {
        (Some(percent), Some(second)) if h >= TWO_LINES => {
            c.text(&percent, PERCENT, x, mid - 7.5, Align::Left, t.text);
            c.text(second, SECOND, x, mid + 8.5, Align::Left, quiet);
        }
        (Some(percent), second) => {
            let first = c.text(&percent, PERCENT, x, mid, Align::Left, t.text);
            if let Some(second) = second {
                c.text(second, SECOND, x + first + 6.0, mid + 0.5, Align::Left, quiet);
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------- всплывающее окно

pub const FLYOUT: (f32, f32) = (340.0, 296.0);
const MARGIN: f32 = 22.0;
const RIGHT: f32 = FLYOUT.0 - MARGIN;
const MID: f32 = FLYOUT.0 / 2.0;
/// Нижняя полоса с кнопками, как у быстрых настроек Windows 11.
const FOOTER: f32 = 48.0;
const FOOTER_TOP: f32 = FLYOUT.1 - FOOTER;
const FOOTER_MID: f32 = FLYOUT.1 - FOOTER / 2.0;
const BODY: Font = Font::text(14.0);
const CAPTION: Font = Font::small(12.0);
const GLYPH: Font = Font::icon(16.0);

mod glyph {
    pub const SETTINGS: &str = "\u{E713}";
    pub const BACK: &str = "\u{E72B}";
    pub const MINUS: &str = "\u{E738}";
    pub const PLUS: &str = "\u{E710}";
    pub const VOLUME: &str = "\u{E767}";
    pub const CHART: &str = "\u{E9D2}";
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    OpenSettings,
    OpenUsage,
    Back,
    /// Столбик графика: под мышкой показывает свои числа.
    Band(usize),
    SecondLine(SecondLine),
    Shorter,
    Longer,
    Signal,
    PlaySignal,
    Autostart,
    HideWhenAway,
    CopyReport,
    Quit,
}

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub rect: Rect,
    pub action: Action,
}

/// Что сейчас под мышкой и под клавиатурой.
#[derive(Clone, Copy, Default)]
pub struct Pointer {
    pub hover: Option<Action>,
    pub pressed: bool,
    pub focus: Option<Action>,
}

/// Кадр окна: рисует и попутно собирает области для кликов.
struct Page<'a> {
    c: &'a mut Canvas,
    t: &'a Theme,
    pointer: Pointer,
    hits: Vec<Hit>,
}

impl Page<'_> {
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
        let (x, y) = center;
        self.button(Rect::new(x - 18.0, y - 16.0, 36.0, 32.0), action);
        self.c.text(icon, GLYPH, x, y, Align::Center, self.t.text);
    }

    fn label(&self, text: &str, y: f32) {
        self.c.text(text, BODY, MARGIN, y, Align::Left, self.t.text);
    }

    fn toggle(&mut self, y: f32, on: f32, action: Action) {
        let t = *self.t;
        let track = Rect::new(RIGHT - 40.0, y - 10.0, 40.0, 20.0);
        // Кликается вся строка, а не только сам переключатель.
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

    fn header(&mut self, title: &str) {
        self.icon_button(glyph::BACK, (MARGIN + 8.0, 28.0), Action::Back);
        self.c.text(title, Font::text(15.0).bold(), MARGIN + 34.0, 28.0, Align::Left, self.t.text);
    }

    fn footer(&mut self) {
        self.c.fill(Rect::new(0.0, FOOTER_TOP, FLYOUT.0, FOOTER), 0.0, self.t.footer);
        self.c.fill(Rect::new(0.0, FOOTER_TOP, FLYOUT.0, 1.0), 0.0, self.t.line);
    }
}

pub fn main_page(c: &mut Canvas, v: &View, t: &Theme, name: &str, pointer: Pointer) -> Vec<Hit> {
    let mut p = Page { c, t, pointer, hits: Vec::new() };
    p.footer();
    p.c.text(&v.footer, CAPTION, MARGIN, FOOTER_MID, Align::Left, t.muted);
    if v.usage.is_some() {
        p.icon_button(glyph::CHART, (RIGHT - 49.0, FOOTER_MID), Action::OpenUsage);
    }
    p.icon_button(glyph::SETTINGS, (RIGHT - 9.0, FOOTER_MID), Action::OpenSettings);

    let Some(games) = v.gauge else {
        headset(p.c, v, t, t.muted, (MID - icons::whole_width(v.form) * 1.25, 66.0), 2.5);
        p.c.text(&v.title, Font::display(20.0), MID, 148.0, Align::Center, t.text);
        p.c.text(&v.detail, BODY, MID, 176.0, Align::Center, t.muted);
        return p.hits;
    };

    p.c.text(name, CAPTION, MARGIN, 25.0, Align::Left, t.muted);
    p.c.text(&v.title, Font::display(26.0), MARGIN, 53.0, Align::Left, t.text);
    p.c.text(&v.detail, BODY, MARGIN, 83.0, Align::Left, t.muted);
    // Не акцентный цвет: у кого-то он оранжевый или красный и выглядел бы как предупреждение.
    let color = t.level_fill(v.level, t.good_fill);
    gauge(p.c, t, Rect::new(MARGIN, 107.0, RIGHT - MARGIN, 8.0), games, color);

    let column = (RIGHT - MARGIN) / v.parts.len().max(1) as f32;
    for (i, part) in v.parts.iter().enumerate() {
        // Снятый серый, как и на панели. Исключение: сняты оба, а заряда мало, тогда цвет зовёт зарядить.
        let color = if part.idle && (v.worn || v.level == Level::Resting) { t.faint } else { t.level_fill(v.level, t.text) };
        item(p.c, t, v.form, part, color, MARGIN + column * (i as f32 + 0.5));
    }
    p.hits
}

fn item(c: &mut Canvas, t: &Theme, form: Form, part: &Part, headset_color: Color, x: f32) {
    let color = match part.kind {
        _ if part.charging => t.good_fill,
        // Кейс здесь справочно, главное наушники.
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
    let percent = part.percent.map_or("–".into(), |p| format!("{p}%"));
    c.text(&percent, Font::text(15.0).bold(), x, TOP + 63.0, Align::Center, t.text);
    c.text(part.caption, CAPTION, x, TOP + 83.0, Align::Center, t.muted);
}

/// Шкала, разрезанная на игры: сколько целых кусков залито, на столько игр и хватит.
/// Хвост, которого на целую игру мало, бледнее. Если кроме хвоста ничего нет, он яркий.
fn gauge(c: &mut Canvas, t: &Theme, r: Rect, gauge: Gauge, color: Color) {
    const CUT: f32 = 3.0;
    // Полноразмерным хватает и на сорок игр: такие мелкие куски уже не сосчитать.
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

/// График расхода. По ширине заряд от полного к пустому, по высоте время, за которое уходит каждый десяток.
/// Время, а не проценты в час: так площадь столбиков и есть срок жизни, а обрыв в конце виден сразу.
/// `grow` от 0 до 1: столбики вырастают слева направо.
pub fn usage_page(c: &mut Canvas, usage: &Usage, t: &Theme, pointer: Pointer, grow: f32) -> Vec<Hit> {
    let mut p = Page { c, t, pointer, hits: Vec::new() };
    p.header("Сколько держатся каждые 10%");
    let chosen = [pointer.hover, pointer.focus].into_iter().flatten().find_map(|a| match a {
        Action::Band(band) => Some(band),
        _ => None,
    });
    p.footer();
    p.c.text(&usage.note(chosen), CAPTION, MARGIN, FOOTER_MID, Align::Left, t.muted);

    // Легенда и подробности сразу: числа меняются на месте, всплывающие подсказки не нужны.
    p.c.text(&Usage::range(chosen), CAPTION, MARGIN, 61.0, Align::Left, t.muted);
    let inks = [t.text, t.text.fade(0.5)];
    let several = usage.batteries.len() > 1;
    for (i, (battery, ink)) in usage.batteries.iter().zip(inks).enumerate() {
        let mut x = MARGIN + i as f32 * (RIGHT - MARGIN) / 2.0;
        if several {
            p.c.fill(Rect::new(x, 79.0, 8.0, 8.0), 2.0, ink);
            x += 14.0;
        }
        x += p.c.text(battery.name, CAPTION, x, 83.0, Align::Left, t.muted) + 7.0;
        let time = view::duration(battery.minutes(chosen), "мин");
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
        p.c.text(&view::duration(minutes, "мин"), CAPTION, RIGHT, y, Align::Right, t.muted);
        // Столбики полупрозрачные, и линия под ними просвечивала бы: ведём её только по свободным местам.
        let mut from = MARGIN;
        for &(x, ..) in bars.iter().filter(|(_, h, measured, _)| *measured && BASE - h < y + 1.0) {
            p.c.fill(Rect::new(from, y, x - from, 1.0), 0.0, t.line);
            from = x + width;
        }
        p.c.fill(Rect::new(from, y, MARGIN + plot - from, 1.0), 0.0, t.line);
    }
    for (x, h, measured, ink) in bars {
        // Скруглён только верх: низ стоит на оси, лишнее срезано.
        let bar = Rect::new(x, BASE - h, width, h + 4.0);
        p.c.clipped(Rect::new(x, BASE - h, width, h), |c| match measured {
            true => c.fill(bar, 3.0, ink),
            false => c.stroke(bar, 3.0, 1.0, ink),
        });
    }
    p.c.fill(Rect::new(MARGIN, BASE, plot, 1.0), 0.0, t.faint);
    for (text, x, align) in
        [("100%", MARGIN, Align::Left), ("50%", MARGIN + plot / 2.0, Align::Center), ("0%", MARGIN + plot, Align::Right)]
    {
        p.c.text(text, CAPTION, x, BASE + 14.0, align, t.muted);
    }
    p.hits
}

/// Положения переключателей от 0 до 1: анимирует их окно.
#[derive(Clone, Copy, Default)]
pub struct Toggles {
    pub signal: f32,
    pub autostart: f32,
    pub hide: f32,
}

/// `copied`: отчёт только что попал в буфер обмена.
pub fn settings_page(
    c: &mut Canvas, s: &Settings, on: Toggles, copied: bool, t: &Theme, pointer: Pointer,
) -> Vec<Hit> {
    let mut p = Page { c, t, pointer, hits: Vec::new() };
    p.header("Настройки");

    let row = |i: usize| 70.0 + i as f32 * 38.0;
    let y = row(0);
    p.label("Под процентами", y);
    let option = |name, line| (name, Action::SecondLine(line), s.second_line == line);
    p.segments(
        y,
        &[
            option("Игры", SecondLine::Matches),
            option("Время", SecondLine::Time),
            option("Нет", SecondLine::Nothing),
        ],
    );

    let y = row(1);
    p.label("Длина игры", y);
    p.icon_button(glyph::MINUS, (RIGHT - 114.0, y), Action::Shorter);
    p.c.text(&format!("{} мин", s.match_minutes), BODY, RIGHT - 65.0, y, Align::Center, t.text);
    p.icon_button(glyph::PLUS, (RIGHT - 16.0, y), Action::Longer);

    let y = row(2);
    p.label("Звук при низком заряде", y);
    p.toggle(y, on.signal, Action::Signal);
    p.icon_button(glyph::VOLUME, (RIGHT - 64.0, y), Action::PlaySignal);

    let y = row(3);
    p.label("Запускать вместе с Windows", y);
    p.toggle(y, on.autostart, Action::Autostart);

    let y = row(4);
    p.label("Скрывать без наушников", y);
    p.toggle(y, on.hide, Action::HideWhenAway);

    p.footer();
    let [quit, report] = ["Закрыть BudsBar", "Скопировать отчёт"];
    let [quit_width, report_width] = [quit, report].map(|s| p.c.measure(s, CAPTION).ceil());
    let mut link = |text: &str, x: f32, width: f32, action| {
        p.button(Rect::new(x - 10.0, FOOTER_MID - 16.0, width + 20.0, 32.0), action);
        p.c.text(text, CAPTION, x + width / 2.0, FOOTER_MID, Align::Center, t.text);
    };
    link(quit, MARGIN, quit_width, Action::Quit);
    // Ширина не зависит от надписи: кнопка не прыгает, когда та меняется.
    link(if copied { "Скопировано" } else { report }, RIGHT - report_width, report_width, Action::CopyReport);
    p.hits
}
