//! Interface texts, one file per language.
//!
//! To add a language, copy `en.rs`, translate it and list the module in `ALL` below. The compiler
//! will not let you miss a line, and `cargo test` checks the placeholders and that every text fits.

mod de;
mod en;
mod es;
mod fr;
mod it;
mod ja;
mod ko;
mod pl;
mod pt_br;
mod ru;
mod tr;
mod uk;
mod zh_cn;

use crate::gfx::{Canvas, Gfx};
use crate::settings::Activity;
use std::ops::Deref;

/// Order of the list in the settings: English first, then by native name.
static ALL: [&Text; 13] = [
    &en::TEXT,
    &de::TEXT,
    &es::TEXT,
    &fr::TEXT,
    &it::TEXT,
    &pl::TEXT,
    &pt_br::TEXT,
    &tr::TEXT,
    &ru::TEXT,
    &uk::TEXT,
    &ja::TEXT,
    &ko::TEXT,
    &zh_cn::TEXT,
];

/// One of the languages in `ALL`. Derefs to its texts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lang(usize);

impl Lang {
    pub const ENGLISH: Self = Self(0);

    pub fn all() -> impl Iterator<Item = Self> {
        (0..ALL.len()).map(Self)
    }

    /// Finds a language by its tag: `de` and `de-AT` are both German.
    pub fn find(tag: &str) -> Option<Self> {
        let tag = tag.to_lowercase();
        // Traditional Chinese is a different script, not a flavour of the simplified one.
        if tag.starts_with("zh") && ["hant", "tw", "hk", "mo"].iter().any(|t| tag.split('-').any(|part| part == *t)) {
            return None;
        }
        let primary = |t: &str| t.split('-').next().unwrap_or_default().to_lowercase();
        Self::all()
            .find(|l| l.tag.to_lowercase() == tag)
            .or_else(|| Self::all().find(|l| primary(l.tag) == primary(&tag)))
    }

    /// The first language from the Windows list that BudsBar speaks.
    pub fn system() -> Self {
        crate::shell::languages().iter().find_map(|tag| Self::find(tag)).unwrap_or(Self::ENGLISH)
    }
}

/// What is drawn on knows only the tag of its language.
pub trait Speaks {
    fn lang(&self) -> Lang;
}

impl Speaks for Gfx {
    fn lang(&self) -> Lang {
        Lang::all().find(|l| l.tag == self.tag).unwrap_or(Lang::ENGLISH)
    }
}

impl Speaks for Canvas {
    fn lang(&self) -> Lang {
        self.gfx().lang()
    }
}

impl Deref for Lang {
    type Target = Text;

    fn deref(&self) -> &Text {
        ALL[self.0]
    }
}

/// How the word after a number changes. The forms go in this order.
#[derive(Clone, Copy, Debug)]
pub enum Plural {
    /// Never changes: Japanese, Korean, Chinese.
    Same,
    /// 1, then everything else.
    One,
    /// 0 and 1, then everything else: French.
    ZeroOne,
    /// 1 21 31, then 2 3 4 22, then 5 11 20: Russian and Ukrainian.
    East,
    /// 1, then 2 3 4 22, then 5 11 21: Polish.
    Polish,
}

impl Plural {
    fn form(self, n: u32) -> usize {
        let few = matches!(n % 10, 2..=4) && !matches!(n % 100, 12..=14);
        match self {
            Self::Same => 0,
            Self::One => (n != 1) as usize,
            Self::ZeroOne => (n > 1) as usize,
            Self::East if n % 10 == 1 && n % 100 != 11 => 0,
            Self::Polish if n == 1 => 0,
            Self::East | Self::Polish => {
                if few {
                    1
                } else {
                    2
                }
            }
        }
    }

    #[cfg(test)]
    fn forms(self) -> usize {
        (0..200).map(|n| self.form(n)).max().unwrap() + 1
    }
}

/// How to talk about one of the things that time can be counted in.
pub struct Words {
    /// In a list and on a button: "Games".
    pub many: &'static str,
    /// The name of the setting: "Game length".
    pub length: &'static str,
    /// The way it goes after "enough for": "one game".
    pub one: &'static str,
    /// On its own: "5 games".
    pub count: Forms,
    /// After "enough for", where the words differ from `count`. Otherwise empty.
    pub object: Forms,
}

type Line = &'static str;
type Forms = &'static [&'static str];

macro_rules! texts {
    ($($(#[$doc:meta])* $field:ident: $kind:ident,)*) => {
        pub struct Text {
            /// BCP 47 tag. It also picks the right shapes for Chinese characters.
            pub tag: &'static str,
            /// The language in its own words.
            pub name: &'static str,
            pub plural: Plural,
            /// In the order of `Activity`.
            pub activities: [Words; Activity::ALL.len()],
            $($(#[$doc])* pub $field: $kind,)*
        }

        #[cfg(test)]
        impl Text {
            /// Every text with its name, for the tests.
            fn lines(&self) -> Vec<(&'static str, Vec<&'static str>)> {
                vec![$((stringify!($field), texts!(@list self.$field, $kind))),*]
            }
        }
    };
    (@list $value:expr, Line) => { vec![$value] };
    (@list $value:expr, Forms) => { $value.to_vec() };
}

texts! {
    // Numbers.
    percent: Line,
    /// The character between 3 and 5 in 3.5.
    decimal: Line,
    hours: Line,
    minutes: Line,
    hours_minutes: Line,
    /// The same on the taskbar, where every pixel counts.
    hours_minutes_short: Line,
    under_a_minute: Line,
    /// Put around a number while the forecast is still rough.
    about: Line,

    // On the taskbar, under the percentage.
    charging_short: Line,
    /// Not enough for one game, episode or whatever time is counted in.
    charge_now: Line,

    // Window title.
    /// For those who count in time.
    time_left: Line,
    /// `{piece}` is one or several of `activities`: "one game", "5 games".
    enough: Line,
    not_enough: Line,
    charging: Line,
    /// Both earbuds are out of the ears.
    taken_off: Line,
    in_case: Line,

    // The line under the title.
    left: Line,
    left_until: Line,
    charge_soon: Line,
    /// `{enough}` is one of the titles above.
    enough_with_time: Line,
    charge_while_off: Line,
    already: Line,
    not_yet: Line,
    // The same line for those who count in time.
    until: Line,
    /// While the forecast is still rough.
    until_about: Line,
    charge_by: Line,
    /// While charging.
    already_time: Line,
    /// Over-ear headphones last for days, and a time of day would say nothing.
    full_charge: Line,

    // No charge to show.
    connecting: Line,
    connecting_hint: Line,
    unknown: Line,
    unknown_hint: Line,
    away: Line,
    away_hint: Line,
    last_seen: Line,
    /// They lie in the closed case: the charge by our own count.
    filled_in_case: Line,
    /// When they will be full.
    full_at: Line,
    just_now: Line,
    minutes_ago: Line,
    hours_ago: Line,
    days_ago: Line,
    case_was: Line,

    // Captions under the pictures.
    left_bud: Line,
    right_bud: Line,
    headphones: Line,
    case: Line,
    bud_charging: Line,
    bud_out: Line,
    bud_in_case: Line,
    bud_offline: Line,

    // Battery drain. `{rate}` is a percentage.
    drain: Line,
    usual_drain: Line,
    usage_title: Line,
    range: Line,
    /// `{n}` months, two or more. `{change}` is one or two percentages with a sign.
    wear: Line,
    two_rates: Line,
    little_data: Line,
    empty_bar: Line,
    from_specs: Line,

    // Settings.
    settings: Line,
    widget: Line,
    /// Followed by `show_time` and the chosen one of `activities`.
    count_in: Line,
    /// Followed by a number of minutes.
    warn_at: Line,
    /// Followed by `show_one`, `show_both` and `show_nothing`: which earbud the number is about.
    percents: Line,
    show_one: Line,
    show_both: Line,
    second_line: Line,
    show_time: Line,
    show_nothing: Line,
    /// The place of the widget on the taskbar, followed by the next two.
    position: Line,
    on_the_left: Line,
    by_the_clock: Line,
    low_sound: Line,
    autostart: Line,
    auto_update: Line,
    hide_when_away: Line,
    quit: Line,
    copy_report: Line,
    copied: Line,
    language: Line,
    same_as_windows: Line,

    // When the program cannot start.
    needs_windows_11: Line,
    needs_windows_11_text: Line,
    failed: Line,
    failed_text: Line,
}

/// Puts values into `{places}` of a text.
pub fn fill<const N: usize>(text: &str, values: [(&str, &str); N]) -> String {
    values.iter().fold(text.to_string(), |text, (place, value)| text.replace(&format!("{{{place}}}"), value))
}

impl Text {
    pub fn count(&self, forms: Forms, n: u32) -> String {
        fill(forms[self.plural.form(n)], [("n", &n.to_string())])
    }

    pub fn words(&self, activity: Activity) -> &Words {
        &self.activities[activity as usize]
    }

    /// Puts "one game" or "5 games" into a sentence. For zero games it talks about one: "not enough for one game".
    pub fn pieces(&self, text: &str, activity: Activity, n: u32) -> String {
        let words = self.words(activity);
        let forms = if words.object.is_empty() { words.count } else { words.object };
        let piece = if n <= 1 { words.one.into() } else { self.count(forms, n) };
        self.sentence(fill(text, [("piece", &piece)]))
    }

    pub fn percent(&self, n: impl std::fmt::Display) -> String {
        fill(self.percent, [("n", &n.to_string())])
    }

    pub fn duration(&self, minutes: f32) -> String {
        self.time(minutes, self.hours_minutes)
    }

    pub fn duration_short(&self, minutes: f32) -> String {
        self.time(minutes, self.hours_minutes_short)
    }

    fn time(&self, minutes: f32, both: &str) -> String {
        let (h, m) = (minutes as u32 / 60, minutes as u32 % 60);
        let values = [("h", &*h.to_string()), ("m", &*m.to_string())];
        match (h, m) {
            (0, 0) => self.under_a_minute.into(),
            (0, _) => fill(self.minutes, values),
            (_, 0) => fill(self.hours, values),
            _ => fill(both, values),
        }
    }

    pub fn ago(&self, seconds: f64) -> String {
        let minutes = (seconds / 60.0).max(0.0) as u32;
        let (text, n) = match minutes {
            0 => (self.just_now, 0),
            1..60 => (self.minutes_ago, minutes),
            60..1440 => (self.hours_ago, minutes / 60),
            _ => (self.days_ago, minutes / 1440),
        };
        fill(text, [("n", &n.to_string())])
    }

    /// A sentence may begin with a value that was written for its middle.
    pub fn sentence(&self, text: String) -> String {
        let mut rest = text.chars();
        match rest.next() {
            Some('i') if self.tag == "tr" => format!("İ{}", rest.as_str()),
            Some(first) => first.to_uppercase().chain(rest).collect(),
            None => text,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(text: &str) -> Vec<&str> {
        let mut places: Vec<_> = text.split('{').skip(1).filter_map(|part| part.split_once('}')).map(|p| p.0).collect();
        places.sort();
        places
    }

    #[test]
    fn translations_keep_every_placeholder() {
        for lang in Lang::all() {
            for ((field, lines), (_, english)) in lang.lines().iter().zip(Lang::ENGLISH.lines()) {
                for line in lines {
                    assert_eq!(places(line), places(english[0]), "{}: {field} = {line:?}", lang.tag);
                    assert_eq!(line.trim(), *line, "{}: {field} has spaces at the ends", lang.tag);
                    assert!(!line.is_empty(), "{}: {field} is empty", lang.tag);
                }
            }
            for words in &lang.activities {
                let object = if words.object.is_empty() { words.count } else { words.object };
                for forms in [words.count, object] {
                    assert_eq!(forms.len(), lang.plural.forms(), "{}: {forms:?}", lang.tag);
                    assert!(forms.iter().all(|f| places(f) == ["n"] && f.trim() == *f), "{}: {forms:?}", lang.tag);
                }
                for line in [words.many, words.length, words.one] {
                    assert!(!line.is_empty() && line.trim() == line && places(line).is_empty(), "{}: {line}", lang.tag);
                }
            }
        }
    }

    #[test]
    fn languages_are_found_by_tag() {
        let find = |tag| Lang::find(tag).map(|l| l.tag);
        assert_eq!(["de", "de-AT", "RU-ru", "uk"].map(find), ["de", "de", "ru", "uk"].map(Some));
        assert_eq!(["pt-PT", "zh-Hans-CN", "zh-SG", "en-GB"].map(find), ["pt-BR", "zh-CN", "zh-CN", "en"].map(Some));
        assert_eq!(["zh-Hant-TW", "zh-HK", "sv", ""].map(find), [None; 4]);
        let mut tags: Vec<_> = Lang::all().map(|l| l.tag).collect();
        tags.sort();
        tags.dedup();
        assert_eq!(tags.len(), ALL.len());
    }

    #[test]
    fn words_agree_with_numbers() {
        let say = |tag, numbers: &[u32]| {
            let lang = Lang::find(tag).unwrap();
            numbers.iter().map(|n| lang.count(lang.words(Activity::Game).count, *n)).collect::<Vec<_>>()
        };
        let ru = ["1 игра", "2 игры", "5 игр", "11 игр", "12 игр", "21 игра", "22 игры"];
        assert_eq!(say("ru", &[1, 2, 5, 11, 12, 21, 22]), ru);
        assert_eq!(say("pl", &[1, 2, 5, 12, 21, 22]), ["1 gra", "2 gry", "5 gier", "12 gier", "21 gier", "22 gry"]);
        assert_eq!(say("fr", &[0, 1, 2]), ["0 partie", "1 partie", "2 parties"]);
        assert_eq!(say("en", &[1, 21]), ["1 game", "21 games"]);

        let enough = |tag, activity, n| {
            let lang = Lang::find(tag).unwrap();
            lang.pieces(lang.enough, activity, n)
        };
        assert_eq!(enough("ru", Activity::Episode, 1), "Хватит на одну серию");
        assert_eq!(enough("ru", Activity::Chapter, 21), "Хватит на 21 главу");
        assert_eq!(enough("ru", Activity::Podcast, 3), "Хватит на 3 подкаста");
        assert_eq!(enough("tr", Activity::Trip, 1), "Bir yolculuğa yeter");
        assert_eq!(enough("tr", Activity::Trip, 4), "4 yolculuğa yeter");
    }

    #[test]
    fn time_is_exact_to_the_minute() {
        let en = Lang::ENGLISH;
        assert_eq!(en.duration_short(251.9), "4 h 11 m");
        assert_eq!([180.2, 59.9, 0.4].map(|m| en.duration(m)), ["3 h", "59 min", "under a minute"]);
        assert_eq!(
            [5.0, 900.0, 7_300.0, 200_000.0].map(|s| en.ago(s)),
            ["just now", "15 min ago", "2 h ago", "2 d ago"]
        );
    }

    #[test]
    fn sentences_start_with_a_capital() {
        let turkish = Lang::find("tr").unwrap();
        assert_eq!(turkish.sentence("iki".into()), "İki");
        assert_eq!(Lang::ENGLISH.sentence("about 3 h left".into()), "About 3 h left");
        assert_eq!(Lang::ENGLISH.sentence("4 h left".into()), "4 h left");
    }
}
