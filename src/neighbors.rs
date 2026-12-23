//! Что ещё стоит на панели задач и сколько места остаётся виджету.
//!
//! Обычные координаты окон тут врут: кнопки рисует XAML, а старый `ReBarWindow32` за ними
//! не следит. Настоящие границы знает UI Automation, но она отвечает десятки миллисекунд,
//! поэтому спрашиваем её в отдельном потоке и только когда появилось или закрылось чьё-то окно.

use std::sync::mpsc::{Receiver, Sender, channel};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Accessibility::*;
use windows::core::Result;

/// Кнопка на панели: начало и конец вдоль панели в пикселях от её края.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Button {
    pub start: i32,
    pub end: i32,
    /// Кнопка открытого или закреплённого приложения, а не виджеты погоды и не поиск.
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
    /// `notify` вызывается из потока, когда готов ответ.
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
            // Нужен ответ только на последний вопрос.
            let ask = asked.try_iter().last().unwrap_or(first);
            if let Ok(buttons) = measure(&automation, ask) {
                if answer.send(buttons).is_err() {
                    return;
                }
                notify();
            }
        }
    }
}

fn measure(automation: &IUIAutomation, ask: Ask) -> Result<Vec<Button>> {
    unsafe {
        // Всё нужное приходит одним ответом, без запроса на каждую кнопку.
        let cache = automation.CreateCacheRequest()?;
        cache.AddProperty(UIA_ClassNamePropertyId)?;
        cache.AddProperty(UIA_ControlTypePropertyId)?;
        cache.AddProperty(UIA_BoundingRectanglePropertyId)?;
        cache.SetAutomationElementMode(AutomationElementMode_None)?;
        let root = automation.ElementFromHandle(HWND(ask.taskbar as _))?;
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

/// Ищет виджету место между последней кнопкой приложения и часами. `lengths` идут от полного
/// вида к самому короткому. Возвращает номер вида и координату, где виджет заканчивается.
pub fn slot(buttons: &[Button], tray_at: i32, lengths: &[i32], margin: i32) -> (usize, i32) {
    let apps_end = buttons.iter().filter(|b| b.app).map(|b| b.end).max().unwrap_or(0);
    // Между приложениями и часами может стоять кнопка виджетов погоды: обходим её.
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
        assert_eq!(at(1583), (2, 1583), "места нет совсем: остаётся один значок у часов");
    }

    #[test]
    fn steps_over_weather() {
        let weather = button(1430, 1583, false);
        assert_eq!(slot(&[button(55, 495, true), weather], 1583, &SIZES, 4), (0, 1430));
        // Слева от погоды тесно, зато есть щель между ней и часами.
        let weather = button(1340, 1500, false);
        assert_eq!(slot(&[button(55, 1300, true), weather], 1583, &SIZES, 4), (1, 1583));
    }

    #[test]
    fn knows_nothing_yet() {
        assert_eq!(slot(&[], 1583, &SIZES, 4), (0, 1583));
    }

    /// Спрашивает настоящую панель: `cargo test live -- --ignored --nocapture`.
    #[test]
    #[ignore = "нужен рабочий стол"]
    fn live() {
        let bar = crate::shell::Taskbar::find().unwrap();
        let (tx, rx) = channel();
        let neighbors = Neighbors::new(move || tx.send(()).unwrap());
        let start = std::time::Instant::now();
        neighbors.ask(bar.window, bar.rect.left, bar.vertical());
        rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        let buttons = neighbors.latest().unwrap();
        println!("{:?}, часы с {}, {:?}\n{buttons:?}", bar.edge, bar.tray_at, start.elapsed());
        assert!(buttons.iter().any(|b| b.app));
    }
}
