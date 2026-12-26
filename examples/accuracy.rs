//! Replays the log of the drain and tells how far the forecast was from what really happened.
//!   cargo run --example accuracy [history.txt]
//! The model starts knowing nothing, so every number was forecast before it was learned.

use budsbar::forecast::{Curves, DEFAULT_HOURS, Forecast};
use budsbar::history;
use budsbar::refill::Refill;
use budsbar::settings::home;
use budsbar::status::{Charge, Status};

/// The forecast is checked over this many percent.
const SPANS: [u8; 3] = [10, 20, 40];

/// One battery at the moment when it got to a new percent.
struct Mark {
    at: f64,
    percent: u8,
    /// Minutes the forecast gave from here down to every lower percent.
    promised: Vec<f32>,
}

/// What was promised for a stretch and what it took, in minutes.
struct Check {
    span: u8,
    from: u8,
    promised: f64,
    real: f64,
}

/// The closed case is checked when it stayed closed for at least this many minutes.
const CLOSED: f64 = 3.0;

fn main() {
    let path = std::env::args().nth(1).map_or_else(|| home().join("history.txt"), Into::into);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut forecasts: Vec<Forecast> = Vec::new();
    // Marks of every battery since it was last charged or disconnected.
    let mut runs: Vec<[Vec<Mark>; 3]> = Vec::new();
    let mut found: Vec<Check> = Vec::new();
    for (at, state) in text.lines().filter_map(history::parse) {
        let Some((device, status)) = state else {
            forecasts.iter_mut().for_each(Forecast::pause);
            runs.iter_mut().for_each(|r| *r = Default::default());
            continue;
        };
        while forecasts.len() <= device {
            forecasts.push(Forecast::new(DEFAULT_HOURS, Curves::default()));
            runs.push(Default::default());
        }
        let forecast = &mut forecasts[device];
        forecast.observe(&status, at);
        for (side, unit) in status.units() {
            let run = &mut runs[device][side];
            if !unit.worn() || run.last().is_some_and(|m| m.percent < unit.percent) {
                run.clear();
            }
            if !unit.worn() || run.last().is_some_and(|m| m.percent == unit.percent) {
                continue;
            }
            for mark in run.iter() {
                let span = mark.percent - unit.percent;
                if SPANS.contains(&span) {
                    let promised = mark.promised[0] - mark.promised[unit.percent as usize];
                    let real = (at - mark.at) / 60.0;
                    found.push(Check { span, from: mark.percent, promised: promised as f64, real });
                }
            }
            let promised = (0..=unit.percent).map(|p| if p == 0 { 0.0 } else { minutes(forecast, &status, side, p) });
            let mut promised: Vec<f32> = promised.collect();
            promised[0] = *promised.last().unwrap();
            run.push(Mark { at, percent: unit.percent, promised });
        }
    }
    println!(
        "{:>6} {:>10} {:>7} {:>10} {:>10} {:>9} {:>7}",
        "span", "from", "checks", "promised", "real", "error", "bias"
    );
    for span in SPANS {
        for (name, range) in [("100-51%", 51..=100), ("50-1%", 1..=50)] {
            let part: Vec<_> = found.iter().filter(|f| f.span == span && range.contains(&f.from)).collect();
            if part.is_empty() {
                continue;
            }
            let mean = |f: fn(&Check) -> f64| part.iter().map(|c| f(c)).sum::<f64>() / part.len() as f64;
            let real = mean(|c| c.real);
            println!(
                "{span:>5}% {name:>10} {:>7} {:>6.0} min {real:>6.0} min {:>8.0}% {:>+6.0}%",
                part.len(),
                mean(|c| c.promised),
                mean(|c| (c.promised - c.real).abs()) / real * 100.0,
                mean(|c| c.promised - c.real) / real * 100.0,
            );
        }
    }
    refills(&text);
    if found.is_empty() {
        println!("There is no stretch of {}% without a break yet.", SPANS[0]);
    }
}

/// How much charge was promised in the closed case and how much there was when it opened.
fn refills(text: &str) {
    let mut refills: Vec<Refill> = Vec::new();
    let mut heard = 0.0;
    println!("\n{:>10} {:>9} {:>6}", "closed for", "promised", "real");
    for (at, state) in text.lines().filter_map(history::parse) {
        let Some((device, status)) = state else { continue };
        refills.resize_with(refills.len().max(device + 1), Refill::default);
        let refill = &mut refills[device];
        let real = status.units().filter(|(_, u)| u.present()).map(|(_, u)| u.percent).min();
        let minutes = (at - heard) / 60.0;
        if let (Some(promised), Some(real)) = (refill.estimate(None, at), real)
            && minutes >= CLOSED
        {
            println!("{minutes:>6.0} min {:>8}% {real:>5}%", promised.percent);
        }
        refill.observe(&status, at);
        heard = at;
    }
}

/// What the forecast would say about this battery at another percentage.
fn minutes(forecast: &Forecast, status: &Status, side: usize, percent: u8) -> f32 {
    let mut status = *status;
    let unit = match &mut status.charge {
        Charge::Pair(pair) => {
            pair[1 - side].percent = 0; // the other one is not here
            &mut pair[side]
        }
        Charge::Whole(unit) => unit,
    };
    unit.percent = percent;
    // This percent has only begun, nothing of it is spent yet.
    let mut still = forecast.clone();
    still.pause();
    still.estimate(&status, 0.0).map_or(0.0, |e| e.minutes)
}
