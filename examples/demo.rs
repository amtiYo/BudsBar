//! Настоящая программа с ненастоящими наушниками: `cargo run --example demo -- 82 81 worn`.
//! Третий аргумент: worn, out, case или away. С четвёртым заряд падает на процент раз в столько секунд.

use budsbar::app;
use budsbar::link::Event;
use budsbar::protocol::{Bud, Placement, Status};
use std::time::Duration;

fn main() -> windows::core::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize| args.get(i).and_then(|a| a.parse::<u64>().ok());
    let (mut left, mut right) = (number(0).unwrap_or(82) as u8, number(1).unwrap_or(81) as u8);
    let state = args.get(2).cloned().unwrap_or_default();
    let step = number(3).map(Duration::from_secs);

    app::run(move |events, wake, notify| {
        loop {
            let placement = match state.as_str() {
                "out" => Placement::Out,
                "case" => Placement::InCase,
                _ => Placement::Worn,
            };
            let bud = |percent| Bud { percent, placement, charging: state == "case" };
            let status = Status { left: bud(left), right: bud(right), case: Some(64) };
            let event = match state.as_str() {
                "away" => Event::Absent,
                _ => Event::Status { name: "Galaxy Buds2 Pro".into(), status },
            };
            if events.send(event).is_err() {
                return;
            }
            notify();
            match step {
                Some(step) => std::thread::sleep(step),
                None => while wake.recv().is_ok() {},
            }
            (left, right) = (left.saturating_sub(1), right.saturating_sub(1));
        }
    })
}
