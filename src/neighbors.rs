//! What else is on the taskbar and how much room is left for the widget.
//!
//! Regular window coordinates lie here: XAML draws the buttons, and the old `ReBarWindow32` doesn't
//! follow them. UI Automation knows the real edges, but it takes tens of milliseconds to answer,
//! so we ask it in a separate thread and only when somebody's window has appeared or closed.

use std::sync::mpsc::{Receiver, Sender, channel};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::FindWindowExW;
use windows::core::{PCWSTR, Result, w};

const XAML: PCWSTR = w!("Windows.UI.Composition.DesktopWindowContentBridge");

/// A button on the taskbar: its start and end along the bar in pixels from the edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Button {
    pub start: i32,
    pub end: i32,
    /// A button of an open or pinned app, not the weather widgets and not the search.
    pub app: bool,
}

#[derive(Clone, Copy)]
struct Ask {
    taskbar: isize,
    origin: i32,
    vertical: bool,
}

pub struct Neighbors {
    ask: Sender<Ask>,
    answers: Receiver<Vec<Button>>,
}

impl Neighbors {
    /// `notify` is called from the thread when the answer is ready.
    pub fn new(notify: impl Fn() + Send + 'static) -> Self {
        let (ask, asked) = channel();
        let (answer, answers) = channel();
        let thread = std::thread::Builder::new().name("taskbar".into()).stack_size(512 * 1024);
        let _ = thread.spawn(move || serve(asked, answer, notify));
        Self { ask, answers }
    }

    pub fn ask(&self, taskbar: HWND, origin: i32, vertical: bool) {
        let _ = self.ask.send(Ask { taskbar: taskbar.0 as isize, origin, vertical });
    }

    pub fn latest(&self) -> Option<Vec<Button>> {
        self.answers.try_iter().last()
    }
}

fn serve(asked: Receiver<Ask>, answer: Sender<Vec<Button>>, notify: impl Fn()) {
    unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return;
        }
        let Ok(automation) = CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER) else {
            return;
        };
        while let Ok(first) = asked.recv() {
            // Only the last question needs an answer.
            let ask = asked.try_iter().last().unwrap_or(first);
            if let Ok(buttons) = look(&automation, ask) {
                if answer.send(buttons).is_err() {
                    return;
                }
                notify();
            }
        }
    }
}

/// The buttons live in a window of their own, and asking only that one is four times cheaper for us and for
/// explorer. If it is not there or has no apps, the whole taskbar gets asked.
fn look(automation: &IUIAutomation, ask: Ask) -> Result<Vec<Button>> {
    let taskbar = HWND(ask.taskbar as _);
    let inner = unsafe { FindWindowExW(Some(taskbar), None, XAML, None) };
    if let Ok(buttons) = inner.and_then(|window| measure(automation, window, ask))
        && buttons.iter().any(|b| b.app)
    {
        return Ok(buttons);
    }
    measure(automation, taskbar, ask)
}

fn measure(automation: &IUIAutomation, window: HWND, ask: Ask) -> Result<Vec<Button>> {
    unsafe {
        // Everything comes in one answer, without a request per button.
        let cache = automation.CreateCacheRequest()?;
        cache.AddProperty(UIA_ClassNamePropertyId)?;
        cache.AddProperty(UIA_ControlTypePropertyId)?;
        cache.AddProperty(UIA_BoundingRectanglePropertyId)?;
        cache.SetAutomationElementMode(AutomationElementMode_None)?;
        let root = automation.ElementFromHandle(window)?;
        let all = root.FindAllBuildCache(TreeScope_Descendants, &automation.CreateTrueCondition()?, &cache)?;
        let mut buttons = Vec::new();
        for i in 0..all.Length()? {
            let item = all.GetElement(i)?;
            let class = String::from_utf16_lossy(&item.CachedClassName()?);
            if item.CachedControlType()? != UIA_ButtonControlTypeId || class.starts_with("SystemTray.") {
                continue;
            }
            let r = item.CachedBoundingRectangle()?;
            let (start, end) = if ask.vertical { (r.top, r.bottom) } else { (r.left, r.right) };
            if end > start {
                let app = class.starts_with("Taskbar.TaskListButton");
                buttons.push(Button { start: start - ask.origin, end: end - ask.origin, app });
            }
        }
        buttons.sort_by_key(|b| b.start);
        Ok(buttons)
    }
}

/// Looks for a place for the widget between the last app button and the clock. `lengths` go from the full
/// look to the shortest. Returns the number of the look and the coordinate where the widget ends.
pub fn slot(buttons: &[Button], tray_at: i32, lengths: &[i32], margin: i32) -> (usize, i32) {
    let apps_end = buttons.iter().filter(|b| b.app).map(|b| b.end).max().unwrap_or(0);
    // The weather button may stand between the apps and the clock: go around it.
    let between = buttons.iter().filter(|b| b.start >= apps_end && b.start < tray_at);
    for (fit, length) in lengths.iter().enumerate() {
        let mut end = tray_at;
        for button in between.clone().rev() {
            if end - button.end >= length + margin {
                return (fit, end);
            }
            end = button.start;
        }
        if end - apps_end >= length + margin {
            return (fit, end);
        }
    }
    (lengths.len() - 1, tray_at)
}

/// The same for the other end of the taskbar. When the apps stand in the middle, it is the corner or the room
/// after the weather. When they begin at the edge, it is right after them, with `spare` left for one more
/// button: otherwise a new window would show up under the widget.
pub fn far_slot(buttons: &[Button], tray_at: i32, lengths: &[i32], margin: i32, spare: i32) -> (usize, i32) {
    let apps = || buttons.iter().filter(|b| b.app);
    let (Some(first), Some(last)) = (apps().map(|b| b.start).min(), apps().map(|b| b.end).max()) else {
        return slot(buttons, tray_at, lengths, margin);
    };
    for (fit, length) in lengths.iter().enumerate() {
        let mut from = 0;
        for button in buttons.iter().filter(|b| b.start <= first) {
            if button.start - from >= length + 2 * margin {
                return (fit, from + margin + length);
            }
            from = from.max(button.end);
        }
    }
    let from = last + spare;
    let until = buttons.iter().map(|b| b.start).filter(|start| *start >= last).fold(tray_at, i32::min);
    let by_clock = slot(buttons, tray_at, lengths, margin);
    // When there is little room, both ends are the same place, and the one that shows more wins.
    match lengths.iter().position(|length| until - from >= length + margin) {
        Some(fit) if until < tray_at || fit <= by_clock.0 => (fit, from + lengths[fit]),
        _ => by_clock,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn button(start: i32, end: i32, app: bool) -> Button {
        Button { start, end, app }
    }

    const SIZES: [i32; 3] = [100, 70, 38];

    #[test]
    fn shrinks_when_apps_come_close() {
        let at = |end| slot(&[button(0, 55, false), button(55, end, true)], 1583, &SIZES, 4);
        assert_eq!(at(495), (0, 1583));
        assert_eq!(at(1490), (1, 1583));
        assert_eq!(at(1520), (2, 1583));
        assert_eq!(at(1583), (2, 1583), "no room at all: only the icon stays by the clock");
    }

    #[test]
    fn steps_over_weather() {
        let weather = button(1430, 1583, false);
        assert_eq!(slot(&[button(55, 495, true), weather], 1583, &SIZES, 4), (0, 1430));
        // It is tight to the left of the weather, but there is a gap between it and the clock.
        let weather = button(1340, 1500, false);
        assert_eq!(slot(&[button(55, 1300, true), weather], 1583, &SIZES, 4), (1, 1583));
    }

    #[test]
    fn far_end_is_the_corner_or_right_after_the_apps() {
        let at = |buttons: &[Button]| far_slot(buttons, 1583, &SIZES, 4, 44);
        // The apps are in the middle.
        let middle = |start| [button(start, start + 55, false), button(start + 55, 1100, true)];
        assert_eq!(at(&middle(600)), (0, 104));
        assert_eq!(at(&middle(90)), (1, 74));
        // The weather is in the corner already.
        let [start, app] = middle(600);
        assert_eq!(at(&[button(0, 180, false), start, app]), (0, 284));
        // The apps begin at the edge.
        assert_eq!(at(&[button(0, 55, false), button(55, 495, true)]), (0, 639));
        assert_eq!(at(&[button(0, 55, false), button(55, 495, true), button(620, 700, false)]), (1, 609));
        assert_eq!(at(&[button(0, 55, false), button(55, 1470, true)]), (0, 1583), "more fits by the clock");
        assert_eq!(at(&[]), (0, 1583));
    }

    #[test]
    fn knows_nothing_yet() {
        assert_eq!(slot(&[], 1583, &SIZES, 4), (0, 1583));
    }

    /// Asks the real taskbar: `cargo test --lib live -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs a desktop"]
    fn live() {
        let bar = crate::shell::Taskbar::find().unwrap();
        let ask = Ask { taskbar: bar.window.0 as isize, origin: bar.rect.left, vertical: bar.vertical() };
        let automation: IUIAutomation = unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).unwrap();
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap()
        };
        let buttons = look(&automation, ask).unwrap();
        println!("{:?}, clock from {}\n{buttons:?}", bar.edge, bar.tray_at);
        assert!(buttons.iter().any(|b| b.app));
        assert_eq!(buttons, measure(&automation, bar.window, ask).unwrap(), "the short way sees the same");
    }
}
