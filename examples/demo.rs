//! The real program with fake headphones. Keeps its settings next to itself.
//!
//!   cargo run --example demo -- "Galaxy Buds2 Pro" 82 81 worn
//!   cargo run --example demo -- WH-1000XM5 64
//!
//! After the name go the percentages of the left and the right one, or a single common one. Then the state: worn, out,
//! case, closed (the lid closes over them at once), away, silent, or tour (worn, out, case and away in turn). The last number: the charge drops by one percent every that many seconds.
//!
//! To see an update, put a path to a newer exe into BUDSBAR_DEMO_UPDATE: in 15 seconds the demo replaces itself with it.

use budsbar::app::{self, Exit};
use budsbar::link::{Event, Headset, Source};
use budsbar::models::recognize;
use budsbar::settings::Store;
use budsbar::status::{Placement, Status, Unit};
use budsbar::{PROGRAM, update};
use std::time::Duration;

fn main() -> windows::core::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version") {
        return Ok(());
    }
    let newer = std::env::var("BUDSBAR_DEMO_UPDATE").ok().map(|path| PROGRAM.pretend("99.0.0", path.into()));
    let name = args.first().cloned().unwrap_or("Galaxy Buds2 Pro".into());
    let mut rest = args.into_iter().skip(1).peekable();
    let number = |rest: &mut std::iter::Peekable<_>| {
        let parsed = rest.peek().and_then(|a: &String| a.parse::<u64>().ok());
        parsed.inspect(|_| drop(rest.next()))
    };
    let (mut first, mut second) = (number(&mut rest).unwrap_or(82) as u8, number(&mut rest).map(|p| p as u8));
    let state = rest.next().unwrap_or("worn".into());
    let step = number(&mut rest).map(Duration::from_secs);
    let model = recognize(&name, 0x240404, None).expect("a headset is recognized by any name");
    let headset = Headset::new(1, name, model);
    let store = Store::at(std::env::current_exe().unwrap().with_file_name("demo.ini"));

    let exit = app::run(
        move |events, wake, notify| {
            for turn in 0.. {
                let state = if state == "tour" { ["worn", "out", "case", "away"][turn % 4] } else { state.as_str() };
                let placement = match state {
                    "out" => Placement::Out,
                    "case" | "closed" => Placement::InCase,
                    _ => Placement::Worn,
                };
                let unit = |percent| Unit { percent, placement, charging: placement == Placement::InCase };
                let status = match second {
                    Some(second) => Status::pair(unit(first), unit(second), Some(64)),
                    None => Status::whole(first),
                };
                let event = match state {
                    "away" => Event::Absent,
                    "silent" => Event::Silent(headset.clone()),
                    _ => Event::Status(headset.clone(), status, Source::Windows),
                };
                let closed = (state == "closed").then_some(Event::Absent);
                if std::iter::once(event).chain(closed).any(|e| events.send(e).is_err()) {
                    return;
                }
                notify();
                match step {
                    Some(step) => std::thread::sleep(step),
                    None => while wake.recv().is_ok() {},
                }
                first = first.saturating_sub(1);
                second = second.map(|p| p.saturating_sub(1));
            }
        },
        store,
        newer,
    )?;
    if exit == Exit::Restart {
        // Otherwise the new demo would find the same update again.
        unsafe { std::env::remove_var("BUDSBAR_DEMO_UPDATE") };
        update::restart();
    }
    Ok(())
}
