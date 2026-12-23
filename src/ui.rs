//! Как всё выглядит. Рисует на холсте и возвращает кликабельные области, окон не знает.

use crate::gfx::{Align, Canvas, Color, Font, Gfx, Rect};
use crate::settings::{SecondLine, Settings};
use crate::theme::Theme;
use crate::view::{Kind, Level, Part, View};

// ---------------------------------------------------------------- наушники и кейс

/// Вкладыш 8.5 на 18. Ножек у Buds2 Pro нет, но без них силуэт такого размера не узнать.
const BUD: (f32, f32) = (8.5, 18.0);
const BUD_GAP: f32 = 3.0;
const PAIR_WIDTH: f32 = 2.0 * BUD.0 + BUD_GAP;

/// Заливка поднимается снизу вверх по заряду. `level` от 0 до 1.
fn bud(c: &mut Canvas, (x, y): (f32, f32), k: f32, right: bool, level: f32, color: Color, empty: Color) {
    let (w, h) = (BUD.0 * k, BUD.1 * k);
    // Правый зеркалит левый: ножки снаружи.
    let stem = if right { x + w - 3.8 * k } else { x };
    let shape = [Rect::new(x, y, w, 9.5 * k), Rect::new(stem, y + 3.5 * k, 3.8 * k, h - 3.5 * k)];
    c.fill_union(&shape, empty);
    if level > 0.0 {
        // Меньше двух пикселей в скруглении ножки не видно.
        let filled = (h * level).max(2.5 * k);
        c.clipped(Rect::new(x, y + h - filled, w, filled), |c| c.fill_union(&shape, color));
    }
}

fn pair(c: &mut Canvas, v: &View, t: &Theme, color: Color, x: f32, y: f32, k: f32) {
    for (i, (level, active)) in v.buds.into_iter().enumerate() {
        let left = x + i as f32 * (BUD.0 + BUD_GAP) * k;
        bud(c, (left, y), k, i == 1, level, if active { color } else { t.faint }, t.faint);
    }
}

/// Кейс: крышка и дно с щелью между ними, заряд заливает их снизу вверх.
fn case(c: &mut Canvas, r: Rect, level: f32, color: Color, empty: Color) {
    let seam = c.snap(r.y + r.h * 0.40);
    let slit = 1.5;
    let fill = r.y + r.h * (1.0 - level);
    // Уровень рядом с щелью рисовал бы вторую черту, поэтому прижимаем его к ней.
    let fill = if (fill - seam).abs() < 4.0 { seam } else { fill };
    for (top, bottom) in [(r.y, seam), (seam + slit, r.y + r.h)] {
        c.clipped(Rect::new(r.x, top, r.w, bottom - top), |c| c.fill(r, 12.0, empty));
        let top = top.max(fill);
        if level > 0.0 && bottom > top {
            c.clipped(Rect::new(r.x, top, r.w, bottom - top), |c| c.fill(r, 12.0, color));
        }
    }
}

// ---------------------------------------------------------------- виджет на панели

const PERCENT: Font = Font::text(14.0).bold();
const SECOND: Font = Font::small(11.0);
const PAD: f32 = 9.0;
const GAP: f32 = 8.0;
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
        return 2.0 * PAD + BUD.1 + text;
    }
    let icon = 2.0 * PAD + PAIR_WIDTH;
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
    let calm = matches!(v.level, Level::Good | Level::Charging);
    let quiet = if calm { t.muted } else { t.level(v.level, t.text) };

    if bar.vertical {
        let mid = w / 2.0;
        pair(c, v, t, fill, c.snap(mid - PAIR_WIDTH / 2.0), PAD, 1.0);
        let mut y = PAD + BUD.1 + 4.0 + 8.5;
        if let Some(percent) = percent {
            c.text(&percent, PERCENT, mid, y, Align::Center, t.text);
            y += 15.0;
        }
        if let Some(second) = second {
            c.text(second, SECOND, mid, y, Align::Center, quiet);
        }
        return;
    }

    pair(c, v, t, fill, PAD, c.snap((h - BUD.1) / 2.0), 1.0);
    let x = PAD + PAIR_WIDTH + GAP;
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
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    OpenSettings,
    Back,
    SecondLine(SecondLine),
    Shorter,
    Longer,
    Signal,
    PlaySignal,
    Autostart,
    HideWhenAway,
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

    fn footer(&mut self) {
        self.c.fill(Rect::new(0.0, FOOTER_TOP, FLYOUT.0, FOOTER), 0.0, self.t.footer);
        self.c.fill(Rect::new(0.0, FOOTER_TOP, FLYOUT.0, 1.0), 0.0, self.t.line);
    }
}

pub fn main_page(c: &mut Canvas, v: &View, t: &Theme, name: &str, pointer: Pointer) -> Vec<Hit> {
    let mut p = Page { c, t, pointer, hits: Vec::new() };
    p.footer();
    p.c.text(&v.footer, CAPTION, MARGIN, FOOTER_MID, Align::Left, t.muted);
    p.icon_button(glyph::SETTINGS, (RIGHT - 9.0, FOOTER_MID), Action::OpenSettings);

    let Some((charge, marks)) = &v.gauge else {
        pair(p.c, v, t, t.muted, MID - PAIR_WIDTH * 1.25, 66.0, 2.5);
        p.c.text(&v.title, Font::display(20.0), MID, 148.0, Align::Center, t.text);
        p.c.text(&v.detail, BODY, MID, 176.0, Align::Center, t.muted);
        return p.hits;
    };

    p.c.text(name, CAPTION, MARGIN, 25.0, Align::Left, t.muted);
    p.c.text(&v.title, Font::display(26.0), MARGIN, 53.0, Align::Left, t.text);
    p.c.text(&v.detail, BODY, MARGIN, 83.0, Align::Left, t.muted);
    // Не акцентный цвет: у кого-то он оранжевый или красный и выглядел бы как предупреждение.
    let color = t.level_fill(v.level, t.good_fill);
    gauge(p.c, t, Rect::new(MARGIN, 107.0, RIGHT - MARGIN, 8.0), *charge, marks, color);

    let column = (RIGHT - MARGIN) / v.parts.len().max(1) as f32;
    for (i, part) in v.parts.iter().enumerate() {
        item(p.c, t, part, t.level_fill(v.level, t.text), MARGIN + column * (i as f32 + 0.5));
    }
    p.hits
}

fn item(c: &mut Canvas, t: &Theme, part: &Part, buds_color: Color, x: f32) {
    let level = part.percent.map_or(0.0, |p| p as f32 / 100.0);
    let color = match part.kind {
        _ if part.charging => t.good_fill,
        // Кейс здесь справочно, главное наушники.
        Kind::Case => t.muted,
        _ => buds_color,
    };
    const TOP: f32 = 135.0;
    const K: f32 = 2.4;
    match part.kind {
        Kind::Case => case(c, Rect::new(x - 24.0, TOP + 5.0, 48.0, 36.0), level, color, t.faint),
        kind => bud(c, (x - BUD.0 * K / 2.0, TOP), K, kind == Kind::Right, level, color, t.faint),
    }
    let percent = part.percent.map_or("–".into(), |p| format!("{p}%"));
    c.text(&percent, Font::text(15.0).bold(), x, TOP + 63.0, Align::Center, t.text);
    c.text(part.caption, CAPTION, x, TOP + 83.0, Align::Center, t.muted);
}

/// Шкала, разрезанная на катки: сколько целых кусков залито, на столько каток и хватит.
/// Хвост, которого на целую катку мало, бледнее. Если кроме хвоста ничего нет, он яркий.
fn gauge(c: &mut Canvas, t: &Theme, r: Rect, charge: f32, marks: &[f32], color: Color) {
    const CUT: f32 = 3.0;
    let nothing_whole = marks.first().is_none_or(|m| charge < *m);
    let mut from = 0.0f32;
    for (i, to) in marks.iter().copied().chain([1.0]).enumerate() {
        let left = r.x + from * r.w + if i > 0 { CUT / 2.0 } else { 0.0 };
        let right = r.x + to * r.w - if to < 1.0 { CUT / 2.0 } else { 0.0 };
        if right - left > 1.0 {
            let cell = Rect::new(left, r.y, right - left, r.h);
            let radius = 4.0f32.min(cell.w / 2.0);
            c.fill(cell, radius, t.faint.fade(0.6));
            let filled = (r.x + charge * r.w).min(right) - left;
            if filled > 0.5 {
                let whole = charge >= to - 0.001 || nothing_whole;
                let clip = Rect::new(left, r.y, filled, r.h);
                c.clipped(clip, |c| c.fill(cell, radius, color.fade(if whole { 1.0 } else { 0.45 })));
            }
        }
        from = to;
    }
}

/// Положения переключателей от 0 до 1: анимирует их окно.
#[derive(Clone, Copy, Default)]
pub struct Toggles {
    pub signal: f32,
    pub autostart: f32,
    pub hide: f32,
}

pub fn settings_page(c: &mut Canvas, s: &Settings, on: Toggles, t: &Theme, pointer: Pointer) -> Vec<Hit> {
    let mut p = Page { c, t, pointer, hits: Vec::new() };
    p.icon_button(glyph::BACK, (MARGIN + 8.0, 28.0), Action::Back);
    p.c.text("Настройки", Font::text(15.0).bold(), MARGIN + 34.0, 28.0, Align::Left, t.text);

    let row = |i: usize| 70.0 + i as f32 * 38.0;
    let y = row(0);
    p.label("Под процентами", y);
    let option = |name, line| (name, Action::SecondLine(line), s.second_line == line);
    p.segments(
        y,
        &[
            option("Катки", SecondLine::Matches),
            option("Время", SecondLine::Time),
            option("Нет", SecondLine::Nothing),
        ],
    );

    let y = row(1);
    p.label("Длина катки", y);
    p.icon_button(glyph::MINUS, (RIGHT - 114.0, y), Action::Shorter);
    p.c.text(&format!("{} мин", s.match_minutes), BODY, RIGHT - 65.0, y, Align::Center, t.text);
    p.icon_button(glyph::PLUS, (RIGHT - 16.0, y), Action::Longer);

    let y = row(2);
    p.label("Звук за катку до нуля", y);
    p.toggle(y, on.signal, Action::Signal);
    p.icon_button(glyph::VOLUME, (RIGHT - 64.0, y), Action::PlaySignal);

    let y = row(3);
    p.label("Запускать вместе с Windows", y);
    p.toggle(y, on.autostart, Action::Autostart);

    let y = row(4);
    p.label("Прятать без наушников", y);
    p.toggle(y, on.hide, Action::HideWhenAway);

    p.footer();
    let quit = "Закрыть BudsBar";
    let width = p.c.measure(quit, CAPTION).ceil();
    p.button(Rect::new(MARGIN - 10.0, FOOTER_MID - 16.0, width + 20.0, 32.0), Action::Quit);
    p.c.text(quit, CAPTION, MARGIN, FOOTER_MID, Align::Left, t.text);
    p.hits
}
