//! Окна и главный цикл. Поток спит в `GetMessage`, пока ничего не происходит;
//! кадры рисуются, только когда что-то поменялось или идёт анимация.

use crate::anim::{self, Tween};
use crate::forecast::{Countdown, Forecast};
use crate::gfx::{Canvas, Color, Gfx};
use crate::link::{self, Event, Headset, Notify, Source};
use crate::models::{CaseShape, Form};
use crate::neighbors::{self, Button, Neighbors};
use crate::report;
use crate::settings::{self, MATCH_RANGE, SecondLine, Seen, Store};
use crate::shell::{self, RadioEvent, RadioWatch, Taskbar};
use crate::status::Status;
use crate::theme::Theme;
use crate::ui::{self, Action, Bar, Fit, Hit, Pointer, Press};
use crate::view::{self, Alarm, Level, Looks, View, Waiting};
use crate::sound;
use std::cell::RefCell;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, Sender, channel};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result, w};

pub const HUB_CLASS: PCWSTR = w!("BudsBar.Hub");
/// Второй запуск программы просит первую показать окно. С wParam = 1 окно не забирает фокус.
pub const WM_OPEN: u32 = WM_APP + 1;
const WM_LINK: u32 = WM_APP + 2;
const WM_LAYOUT: u32 = WM_APP + 3;
const WM_NEIGHBORS: u32 = WM_APP + 4;

const TIMER_FORECAST: usize = 1;
const TIMER_AUTOCLOSE: usize = 2;
const TIMER_NEIGHBORS: usize = 3;
const TIMER_COPIED: usize = 4;
/// Когда минут на экране нет, спешить некуда: система может сдвинуть таймер к другим пробуждениям.
const RELAXED_MS: u32 = 45_000;
const RELAXED_SLACK_MS: u32 = 15_000;
/// Кнопка на панели появляется с анимацией, меряем, когда она закончится.
const NEIGHBORS_MS: u32 = 500;
const AUTOCLOSE_MS: u32 = 7_000;
/// Столько на кнопке отчёта держится «Скопировано».
const COPIED_MS: u32 = 2_000;

const OPEN_MS: f32 = 260.0;
const CLOSE_MS: f32 = 140.0;
const PAGE_MS: f32 = 220.0;
const BARS_MS: f32 = 700.0;
const HOVER_MS: f32 = 120.0;
const FLYOUT_MARGIN: f32 = 12.0;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Что открывается поверх главной страницы.
#[derive(Clone, Copy, PartialEq)]
enum Second {
    Settings,
    Usage,
}

struct App {
    gfx: Gfx,
    theme: Theme,
    hub: HWND,
    taskbar_created: u32,
    shell_hook: u32,

    events: Receiver<Event>,
    wake: Sender<()>,
    radio: Option<RadioWatch>,

    store: Store,
    forecast: Forecast,
    countdown: Countdown,
    /// Последние подключённые наушники.
    headset: Option<Headset>,
    waiting: Waiting,
    status: Option<Status>,
    /// Откуда пришёл этот заряд.
    source: Option<Source>,
    view: View,
    alarm: Alarm,
    autostart: bool,

    taskbar: Option<Taskbar>,
    hook: Option<HWINEVENTHOOK>,
    neighbors: Neighbors,
    buttons: Vec<Button>,
    widget: Option<HWND>,
    fit: Fit,
    /// Середина виджета вдоль панели: над ней открывается окно.
    widget_center: i32,
    widget_canvas: Option<Canvas>,
    widget_hover: Tween,
    widget_pressed: bool,

    flyout: HWND,
    /// Windows умеет размывать фон под окном.
    backdrop: bool,
    flyout_canvas: Option<Canvas>,
    open: Tween,
    page: Tween,
    second: Second,
    /// Столбики графика вырастают, когда его открыли.
    bars: Tween,
    toggles: [Tween; 3],
    copied: bool,
    pointer: Pointer,
    captured: Option<Action>,
    hits: Vec<Hit>,
}

/// `source` работает в своём потоке и присылает состояние наушников.
pub fn run(
    source: impl FnOnce(Sender<Event>, Receiver<()>, Notify) + Send + 'static, store: Store,
) -> Result<()> {
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let cursor = LoadCursorW(None, IDC_ARROW)?;
        let class = |name: PCWSTR, proc: WNDPROC| {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: proc,
                hInstance: instance,
                hCursor: cursor,
                lpszClassName: name,
                ..Default::default()
            })
        };
        class(HUB_CLASS, Some(hub_proc));
        class(WIDGET_CLASS, Some(widget_proc));
        class(FLYOUT_CLASS, Some(flyout_proc));

        // Обычное, но невидимое окно: message-only не получает TaskbarCreated и смену темы.
        let hub = CreateWindowExW(
            WS_EX_TOOLWINDOW, HUB_CLASS, w!("BudsBar"), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None,
        )?;
        let flyout = CreateWindowExW(
            // Без рамки Windows не размывает фон, а рисует глухой серый. Саму рамку убирает WM_NCCALCSIZE.
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST, FLYOUT_CLASS, w!("BudsBar"), WS_POPUP | WS_THICKFRAME, 0, 0, 0, 0,
            None, None, Some(instance), None,
        )?;

        let (event_tx, events) = channel();
        let (wake, wake_rx) = channel();
        let target = hub.0 as isize;
        let post = move |msg| {
            let _ = PostMessageW(Some(HWND(target as _)), msg, WPARAM(0), LPARAM(0));
        };
        std::thread::Builder::new()
            .name("bluetooth".into())
            .stack_size(512 * 1024)
            .spawn(move || source(event_tx, wake_rx, Box::new(move || post(WM_LINK))))
            .expect("поток bluetooth");
        let neighbors = Neighbors::new(move || post(WM_NEIGHBORS));
        // Сообщает об открытии и закрытии окон: от них меняется число кнопок на панели.
        let _ = RegisterShellHookWindow(hub);

        shell::watch_adapters(hub);
        anim::ENABLED.store(shell::animations_enabled(), Ordering::Relaxed);

        settings::repair_autostart();
        // График можно открыть и без наушников: он расскажет про те, что были последними.
        let forecast =
            store.latest().map_or_else(Forecast::default, |m| Forecast::new(m.hours, m.curves.clone()));
        let view = view::build(&view::Input {
            looks: looks(None, &store),
            waiting: Waiting::Away,
            status: None,
            estimate: None,
            case: None,
            last_seen: None,
            forecast: &forecast,
            settings: &store.settings,
            now: 0.0,
            clock: 0.0,
        });
        let on = |v: bool| Tween::at(v as u8 as f32);
        let autostart = settings::autostart();
        let mut app = App {
            gfx: Gfx::new()?,
            theme: Theme::current(),
            hub,
            taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
            shell_hook: RegisterWindowMessageW(w!("SHELLHOOK")),
            events,
            wake,
            radio: RadioWatch::new(hub),
            toggles: [on(store.settings.signal), on(autostart), on(store.settings.hide_when_away)],
            store,
            forecast,
            countdown: Countdown::default(),
            headset: None,
            waiting: Waiting::Away,
            status: None,
            source: None,
            view,
            alarm: Alarm::default(),
            autostart,
            taskbar: None,
            hook: None,
            neighbors,
            buttons: Vec::new(),
            widget: None,
            fit: Fit::Full,
            widget_center: 0,
            widget_canvas: None,
            widget_hover: Tween::at(0.0),
            widget_pressed: false,
            flyout,
            backdrop: false,
            flyout_canvas: None,
            open: Tween::at(0.0),
            page: Tween::at(0.0),
            second: Second::Settings,
            bars: Tween::at(0.0),
            copied: false,
            pointer: Pointer::default(),
            captured: None,
            hits: Vec::new(),
        };
        app.style_flyout();
        app.attach();
        app.refresh();
        APP.set(Some(app));
        pump();
        APP.set(None);
    }
    Ok(())
}

fn pump() {
    let mut msg = MSG::default();
    unsafe {
        loop {
            if with(|app| app.animating()).unwrap_or(false) {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == WM_QUIT {
                        return;
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                with(App::frame);
                // Ждём следующий кадр композитора, поэтому анимация идёт с частотой монитора.
                let _ = DwmFlush();
            } else {
                if GetMessageW(&mut msg, None, 0, 0).0 <= 0 {
                    return;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

/// Пока программа сама двигает окна, Windows вызывает оконную процедуру вложенно.
/// Такие вложенные сообщения достаются обработчику по умолчанию.
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|cell| cell.try_borrow_mut().ok()?.as_mut().map(f))
}

impl App {
    // ------------------------------------------------------------ данные

    fn receive(&mut self) {
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::Absent => self.wait(Waiting::Away),
                Event::Connecting(headset) => {
                    self.switch(headset);
                    self.wait(Waiting::Connecting);
                }
                Event::Silent(headset) => {
                    self.switch(headset);
                    self.wait(Waiting::Silent);
                }
                Event::Status(headset, status, source) => {
                    self.switch(headset);
                    self.source = Some(source);
                    self.on_status(status);
                }
            }
        }
        self.refresh();
    }

    fn wait(&mut self, waiting: Waiting) {
        self.waiting = waiting;
        self.status = None;
        self.forecast.pause();
    }

    /// У других наушников своя батарея: прогноз и сигнал начинаются с их собственной памяти.
    fn switch(&mut self, headset: Headset) {
        if self.headset.as_ref().is_none_or(|h| h.address != headset.address) {
            let memory = self.store.device(headset.address, &headset.model);
            self.forecast = Forecast::new(headset.model.hours, memory.curves.clone());
            self.countdown.reset();
            self.alarm = Alarm::default();
        }
        self.headset = Some(headset);
    }

    fn on_status(&mut self, status: Status) {
        let Some(headset) = &self.headset else { return };
        let now = shell::now();
        let learned = self.forecast.observe(&status, now);
        let estimate = self.forecast.estimate(&status, now);
        self.status = Some(status);
        let memory = self.store.device(headset.address, &headset.model);
        let before = (memory.last_seen.map(|s| s.percent), memory.case);
        memory.case = status.case.or(memory.case);
        if let Some(e) = estimate {
            memory.last_seen = Some(Seen { percent: e.percent, at: now });
        }
        if learned || before != (memory.last_seen.map(|s| s.percent), memory.case) {
            memory.curves = self.forecast.curves.clone();
            self.store.save();
        }
    }

    /// Что показывать прямо сейчас. Заодно ставит таймер на момент, когда это устареет.
    fn compute(&mut self) -> View {
        let now = shell::now();
        let mut estimate = self.status.as_ref().and_then(|s| self.forecast.estimate(s, now));
        let worn = self.status.is_some_and(|s| s.worn());
        let charging = self.status.is_some_and(|s| s.units().any(|(_, u)| u.charging));
        match &mut estimate {
            Some(e) if worn => e.minutes = self.countdown.update(e.minutes, now),
            // Снятые почти не садятся: время стоит, пока их снова не наденут.
            Some(e) if !charging => e.minutes = self.countdown.hold(e.minutes, now),
            _ => self.countdown.reset(),
        }
        let minutes_visible = self.flyout_canvas.is_some() || self.store.settings.second_line == SecondLine::Time;
        unsafe {
            match estimate {
                // Просыпаемся ровно тогда, когда на экране должна смениться минута.
                Some(e) if worn && minutes_visible => {
                    let left = (e.minutes.fract() * 60_000.0) as u32 + 50;
                    SetTimer(Some(self.hub), TIMER_FORECAST, left.max(1_000), None);
                }
                Some(_) if worn => {
                    SetCoalescableTimer(Some(self.hub), TIMER_FORECAST, RELAXED_MS, None, RELAXED_SLACK_MS);
                }
                // Снятые ждут, время не идёт: о переменах наушники сообщат сами.
                _ => {
                    let _ = KillTimer(Some(self.hub), TIMER_FORECAST);
                }
            }
        }
        let memory = match &self.headset {
            Some(headset) => Some(&*self.store.device(headset.address, &headset.model)),
            None => self.store.latest(),
        };
        let (case, last_seen) = memory.map_or((None, None), |m| (m.case, m.last_seen));
        view::build(&view::Input {
            looks: looks(self.headset.as_ref(), &self.store),
            waiting: self.waiting,
            status: self.status.as_ref(),
            estimate,
            case,
            last_seen,
            forecast: &self.forecast,
            settings: &self.store.settings,
            now,
            clock: shell::clock(),
        })
    }

    /// Пересчитывает, что показывать, и перерисовывает то, что изменилось.
    fn refresh(&mut self) {
        let view = self.compute();
        // Подключились незнакомые наушники, про их расход рассказывать пока нечего.
        if view.usage.is_none() && self.second == Second::Usage && self.page.target() > 0.5 {
            self.turn_page(0.0);
        }
        if view != self.view || self.widget_canvas.is_none() {
            self.view = view;
            self.layout_widget();
            self.paint_flyout();
        } else {
            self.moved();
        }
        if self.alarm.check(&self.view) && self.store.settings.signal {
            sound::play();
            if !shell::fullscreen_app() && self.open.target() == 0.0 {
                self.show_flyout(0.0, false);
                unsafe { SetTimer(Some(self.hub), TIMER_AUTOCLOSE, AUTOCLOSE_MS, None) };
            }
        }
    }

    // ------------------------------------------------------------ виджет

    /// Создаёт виджет на панели задач. Вызывается и после перезапуска explorer.
    fn attach(&mut self) {
        self.detach();
        self.taskbar = Taskbar::find();
        let Some(bar) = self.taskbar else { return };
        unsafe {
            // Дочернее окно само прячется, едет и перекрывается вместе с панелью.
            self.widget = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                WIDGET_CLASS, w!("BudsBar"), WS_CHILD | WS_CLIPSIBLINGS, 0, 0, 0, 0,
                Some(bar.window), None, GetModuleHandleW(None).ok().map(Into::into), None,
            )
            .ok();
            // Узнаём, что область с часами сдвинулась, не опрашивая её по таймеру.
            let mut process = 0;
            let thread = GetWindowThreadProcessId(bar.tray, Some(&mut process));
            let hook = SetWinEventHook(
                EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, None, Some(on_shell_moved), process,
                thread, WINEVENT_OUTOFCONTEXT,
            );
            self.hook = (!hook.is_invalid()).then_some(hook);
        }
        self.ask_neighbors();
    }

    /// Когда на панели что-то поменялось. Много событий подряд дают один вопрос.
    fn ask_neighbors_soon(&self) {
        unsafe { SetTimer(Some(self.hub), TIMER_NEIGHBORS, NEIGHBORS_MS, None) };
    }

    fn ask_neighbors(&self) {
        let _ = unsafe { KillTimer(Some(self.hub), TIMER_NEIGHBORS) };
        if let Some(bar) = self.taskbar {
            let origin = if bar.vertical() { bar.rect.top } else { bar.rect.left };
            self.neighbors.ask(bar.window, origin, bar.vertical());
        }
    }

    fn neighbors_changed(&mut self) {
        if let Some(buttons) = self.neighbors.latest().filter(|b| *b != self.buttons) {
            self.buttons = buttons;
            self.layout_widget();
        }
    }

    fn detach(&mut self) {
        unsafe {
            if let Some(hook) = self.hook.take() {
                let _ = UnhookWinEvent(hook);
            }
            if let Some(widget) = self.widget.take().filter(|w| IsWindow(Some(*w)).as_bool()) {
                let _ = DestroyWindow(widget);
            }
        }
        self.widget_canvas = None;
    }

    fn layout_widget(&mut self) {
        let Some(widget) = self.widget else { return };
        let Some(bar) = Taskbar::find() else { return };
        self.taskbar = Some(bar);
        if self.view.level == Level::Away && self.store.settings.hide_when_away {
            let _ = unsafe { ShowWindow(widget, SW_HIDE) };
            // Виджета нет, но окно всё равно должно открываться у часов.
            self.widget_center = bar.tray_at;
            return;
        }
        let look = look(&bar);
        const FITS: [Fit; 3] = [Fit::Full, Fit::Percent, Fit::Icon];
        let lengths =
            FITS.map(|fit| (ui::widget_length(&self.gfx, &self.view, look, fit) * bar.scale).ceil() as i32);
        let margin = (4.0 * bar.scale) as i32;
        let (fit, end) = neighbors::slot(&self.buttons, bar.tray_at, &lengths, margin);
        self.fit = FITS[fit];
        let (length, thickness) = (lengths[fit], bar.thickness());
        self.widget_center = end - length / 2;
        let ((x, y), (width, height)) = match bar.vertical() {
            true => ((0, end - length), (thickness, length)),
            false => ((end - length, 0), (length, thickness)),
        };
        if self.widget_canvas.as_ref().is_none_or(|c| (c.width, c.height, c.scale) != (width, height, bar.scale)) {
            self.widget_canvas = Canvas::new(&self.gfx, width, height, bar.scale).ok();
        }
        let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
        let _ = unsafe { SetWindowPos(widget, Some(HWND_TOP), x, y, width, height, flags) };
        self.paint_widget();

        let title = match self.view.percent {
            Some(p) => format!("Наушники: {p}%. {}. {}", self.view.title, self.view.detail),
            None => self.view.title.clone(),
        };
        let _ = unsafe { SetWindowTextW(widget, &HSTRING::from(title)) };
    }

    fn paint_widget(&mut self) {
        let (Some(widget), Some(bar), Some(canvas)) = (self.widget, self.taskbar, &mut self.widget_canvas) else {
            return;
        };
        // Пока окно открыто, кнопка остаётся подсвеченной.
        let hover = self.widget_hover.value().max(self.open.target());
        canvas.paint(Color(0.0, 0.0, 0.0, 0.0), |c| {
            let press = Press { hover, down: self.widget_pressed };
            ui::widget(c, &self.view, &self.theme, look(&bar), self.fit, press);
        });
        let _ = canvas.present_layered(widget);
    }

    fn moved(&mut self) {
        if Taskbar::find() != self.taskbar {
            self.layout_widget();
            self.ask_neighbors_soon();
        }
    }

    // ------------------------------------------------------------ всплывающее окно

    fn style_flyout(&mut self) {
        let set = |attribute, value: i32| unsafe {
            DwmSetWindowAttribute(self.flyout, attribute, &raw const value as _, 4).is_ok()
        };
        set(DWMWA_USE_IMMERSIVE_DARK_MODE, self.theme.dark as i32);
        set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND.0);
        // Первая версия Windows 11 (21H2) этого атрибута не знает.
        self.backdrop = set(DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_TRANSIENTWINDOW.0) && Theme::transparency();
        let all = MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 };
        let _ = unsafe { DwmExtendFrameIntoClientArea(self.flyout, &all) };
    }

    fn show_flyout(&mut self, page: f32, activate: bool) {
        let Some(bar) = Taskbar::find() else { return };
        self.taskbar = Some(bar);
        self.autostart = settings::autostart();
        self.toggles[1] = Tween::at(self.autostart as u8 as f32);
        self.page = Tween::at(page);
        self.second = Second::Settings;
        self.pointer = Pointer::default();
        let (w, h) = self.flyout_size(bar.scale);
        self.flyout_canvas = Canvas::new(&self.gfx, w, h, bar.scale).ok();
        // «15 мин назад» и время окончания могли устареть, пока окно было закрыто.
        self.view = self.compute();
        self.open.go(1.0, OPEN_MS);
        self.place_flyout();
        self.paint_flyout();
        self.paint_widget();
        unsafe {
            let _ = KillTimer(Some(self.hub), TIMER_AUTOCLOSE);
            if activate {
                let _ = SetForegroundWindow(self.flyout);
            }
        }
        self.paint_flyout();
    }

    fn close_flyout(&mut self) {
        self.open.go(0.0, CLOSE_MS);
        let _ = unsafe { KillTimer(Some(self.hub), TIMER_AUTOCLOSE) };
        if !self.open.running() {
            self.frame();
        }
    }

    fn flyout_size(&self, scale: f32) -> (i32, i32) {
        ((ui::FLYOUT.0 * scale).round() as i32, (ui::FLYOUT.1 * scale).round() as i32)
    }

    /// Окно выезжает из-за панели задач: по высоте оно стоит прямо под ней.
    fn place_flyout(&self) {
        let Some(bar) = self.taskbar else { return };
        let (w, h) = self.flyout_size(bar.scale);
        let margin = (FLYOUT_MARGIN * bar.scale) as i32;
        let (x, y) = bar.place((w, h), self.widget_center, margin, 1.0 - self.open.value());
        // ShowWindow поднял бы окно на самый верх, а так оно не вылезет поверх игры.
        let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
        let _ = unsafe { SetWindowPos(self.flyout, Some(bar.window), x, y, w, h, flags) };
    }

    fn paint_flyout(&mut self) {
        let Some(canvas) = &mut self.flyout_canvas else { return };
        let page = self.page.value();
        let [signal, autostart, hide] = self.toggles.map(|t| t.value());
        let on = ui::Toggles { signal, autostart, hide };
        let name = self.headset.as_ref().map_or("", |h| h.name.as_str());
        let (mut main, mut second) = (Vec::new(), Vec::new());
        let theme = if self.backdrop { self.theme } else { self.theme.solid() };
        canvas.paint(theme.sheet, |c| {
            if page < 1.0 {
                (c.opacity, c.shift) = (1.0 - page, -28.0 * page);
                main = ui::main_page(c, &self.view, &theme, name, self.pointer);
            }
            if page > 0.0 {
                (c.opacity, c.shift) = (page, 28.0 * (1.0 - page));
                second = match (&self.view.usage, self.second) {
                    (Some(usage), Second::Usage) => ui::usage_page(c, usage, &theme, self.pointer, self.bars.value()),
                    _ => ui::settings_page(c, &self.store.settings, on, self.copied, &theme, self.pointer),
                };
            }
        });
        self.hits = if self.page.target() < 0.5 { main } else { second };
        unsafe {
            let dc = GetDC(Some(self.flyout));
            canvas.blit(dc);
            ReleaseDC(Some(self.flyout), dc);
        }
    }

    // ------------------------------------------------------------ анимация

    fn animating(&self) -> bool {
        self.open.running()
            || self.page.running()
            || self.bars.running()
            || self.widget_hover.running()
            || self.toggles.iter().any(Tween::running)
            || (self.open.target() == 0.0 && self.flyout_canvas.is_some())
    }

    fn frame(&mut self) {
        if self.flyout_canvas.is_some() {
            if self.open.target() == 0.0 && !self.open.running() {
                let _ = unsafe { ShowWindow(self.flyout, SW_HIDE) };
                self.flyout_canvas = None;
            } else {
                self.place_flyout();
                self.paint_flyout();
            }
        }
        self.paint_widget();
    }

    // ------------------------------------------------------------ действия

    fn act(&mut self, action: Action) {
        let s = &mut self.store.settings;
        match action {
            Action::OpenSettings => {
                self.second = Second::Settings;
                return self.turn_page(1.0);
            }
            Action::OpenUsage => {
                self.second = Second::Usage;
                self.bars = Tween::at(0.0);
                self.bars.go(1.0, BARS_MS);
                return self.turn_page(1.0);
            }
            Action::Band(_) => return,
            Action::Back => return self.turn_page(0.0),
            Action::PlaySignal => return sound::play(),
            Action::CopyReport => {
                self.copied = shell::copy(self.hub, &self.report());
                unsafe { SetTimer(Some(self.hub), TIMER_COPIED, COPIED_MS, None) };
                return self.paint_flyout();
            }
            Action::Quit => {
                unsafe { PostQuitMessage(0) };
                return;
            }
            Action::Autostart => {
                settings::set_autostart(!self.autostart);
                self.autostart = settings::autostart();
            }
            Action::SecondLine(line) => s.second_line = line,
            Action::Shorter => s.match_minutes = (s.match_minutes - 5).max(*MATCH_RANGE.start()),
            Action::Longer => s.match_minutes = (s.match_minutes + 5).min(*MATCH_RANGE.end()),
            Action::Signal => s.signal = !s.signal,
            Action::HideWhenAway => s.hide_when_away = !s.hide_when_away,
        }
        let s = &self.store.settings;
        for (tween, on) in self.toggles.iter_mut().zip([s.signal, self.autostart, s.hide_when_away]) {
            tween.go(on as u8 as f32, HOVER_MS);
        }
        self.store.save();
        self.refresh();
        self.layout_widget();
        self.paint_flyout();
    }

    fn report(&self) -> String {
        // Телефоны и мышки к делу не относятся. Класс 0 бывает у наушников, которые его не сообщили.
        let devices = link::devices().into_iter().filter(|d| d.audio() || d.class == 0).collect();
        let hidden = self.view.level == Level::Away && self.store.settings.hide_when_away;
        report::write(&report::Facts {
            windows: shell::Windows::current(),
            adapter: self.radio.is_some(),
            headset: self.headset.as_ref().filter(|_| self.waiting != Waiting::Away || self.status.is_some()),
            status: self.status.zip(self.source),
            shown: (&self.view.title, &self.view.detail),
            devices,
            refusal: link::REFUSAL.load(Ordering::Relaxed),
            bar: self.taskbar.map(|b| (b.edge, b.thickness(), b.scale)),
            widget: match (self.widget, self.fit) {
                (None, _) => "не создан",
                _ if hidden => "скрыт в настройках",
                (_, Fit::Full) => "полный",
                (_, Fit::Percent) => "только проценты",
                (_, Fit::Icon) => "только иконка",
            }
            .into(),
            crash: report::last_crash(),
        })
    }

    fn turn_page(&mut self, page: f32) {
        self.page.go(page, PAGE_MS);
        // С клавиатуры фокус переходит на первую кнопку новой страницы.
        let first = match self.second {
            _ if page > 0.5 => Action::Back,
            Second::Settings => Action::OpenSettings,
            Second::Usage => Action::OpenUsage,
        };
        self.pointer.focus = self.pointer.focus.map(|_| first);
        self.pointer.hover = None;
        self.paint_flyout();
    }

    fn hit(&self, lparam: LPARAM) -> Option<Action> {
        let scale = self.taskbar.map_or(1.0, |b| b.scale);
        let (x, y) = (lparam.0 as i16 as f32 / scale, (lparam.0 >> 16) as i16 as f32 / scale);
        // Кнопка внутри строки важнее самой строки, а она добавлена позже.
        self.hits.iter().rev().find(|h| h.rect.contains(x, y)).map(|h| h.action)
    }

    fn point(&mut self, hover: Option<Action>, pressed: bool) {
        if (self.pointer.hover, self.pointer.pressed) != (hover, pressed) {
            (self.pointer.hover, self.pointer.pressed) = (hover, pressed);
            self.paint_flyout();
        }
    }

    fn key(&mut self, key: VIRTUAL_KEY) {
        match key {
            VK_ESCAPE if self.page.target() > 0.5 => self.turn_page(0.0),
            VK_ESCAPE => self.close_flyout(),
            VK_TAB | VK_DOWN | VK_UP | VK_RIGHT | VK_LEFT if !self.hits.is_empty() => {
                let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
                let count = self.hits.len();
                let current = self.hits.iter().position(|h| Some(h.action) == self.pointer.focus);
                let next = match (current, matches!(key, VK_UP | VK_LEFT) || key == VK_TAB && shift) {
                    (None, _) => 0,
                    (Some(i), false) => (i + 1) % count,
                    (Some(i), true) => (i + count - 1) % count,
                };
                self.pointer.focus = Some(self.hits[next].action);
                self.paint_flyout();
            }
            VK_RETURN | VK_SPACE => {
                if let Some(action) = self.pointer.focus {
                    self.act(action);
                }
            }
            _ => {}
        }
    }

    fn click_widget(&mut self, page: f32) {
        if self.open.target() > 0.5 {
            self.close_flyout();
        } else {
            self.show_flyout(page, true);
        }
    }

    fn theme_changed(&mut self) {
        anim::ENABLED.store(shell::animations_enabled(), Ordering::Relaxed);
        self.theme = Theme::current();
        self.style_flyout();
        self.paint_widget();
        self.paint_flyout();
    }
}

/// Какие наушники рисовать: подключённые, а без них последние знакомые.
fn looks(headset: Option<&Headset>, store: &Store) -> Looks {
    match headset {
        Some(headset) => Looks { form: headset.model.form, case: headset.model.case },
        None => Looks { form: store.latest().map_or(Form::OverEar, |m| m.form), case: CaseShape::Pocket },
    }
}

/// Панель задач глазами рисующего кода: без координат, в независимых от масштаба единицах.
fn look(bar: &Taskbar) -> Bar {
    Bar { thickness: bar.thickness() as f32 / bar.scale, vertical: bar.vertical() }
}

const WIDGET_CLASS: PCWSTR = w!("BudsBar.Widget");
const FLYOUT_CLASS: PCWSTR = w!("BudsBar.Flyout");

unsafe extern "system" fn on_shell_moved(
    _: HWINEVENTHOOK, _: u32, window: HWND, object: i32, _: i32, _: u32, _: u32,
) {
    if object != OBJID_WINDOW.0 {
        return;
    }
    with(|app| {
        if app.taskbar.is_some_and(|b| window == b.tray || window == b.window) {
            let _ = unsafe { PostMessageW(Some(app.hub), WM_LAYOUT, WPARAM(0), LPARAM(0)) };
        }
    });
}

unsafe extern "system" fn hub_proc(window: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    with(|app| match msg {
        WM_LINK => app.receive(),
        WM_LAYOUT | WM_DISPLAYCHANGE | WM_DPICHANGED => app.moved(),
        WM_OPEN => app.show_flyout(0.0, wparam.0 == 0),
        WM_NEIGHBORS => app.neighbors_changed(),
        WM_TIMER if wparam.0 == TIMER_FORECAST => app.refresh(),
        WM_TIMER if wparam.0 == TIMER_NEIGHBORS => app.ask_neighbors(),
        // Не закрываем окно под мышкой: его читают.
        WM_TIMER if wparam.0 == TIMER_AUTOCLOSE && app.pointer.hover.is_none() => app.close_flyout(),
        WM_TIMER if wparam.0 == TIMER_COPIED => {
            let _ = unsafe { KillTimer(Some(window), TIMER_COPIED) };
            app.copied = false;
            app.paint_flyout();
        }
        WM_SETTINGCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED => app.theme_changed(),
        WM_DEVICECHANGE => match shell::radio_event(wparam, lparam) {
            Some(RadioEvent::Link) => drop(app.wake.send(())),
            Some(RadioEvent::AdapterAdded) => {
                app.radio = RadioWatch::new(window);
                let _ = app.wake.send(());
            }
            Some(RadioEvent::AdapterGone) => app.radio = None,
            None => {}
        },
        _ if msg == app.taskbar_created => {
            app.attach();
            app.layout_widget();
        }
        _ if msg == app.shell_hook && matches!(wparam.0 as u32, HSHELL_WINDOWCREATED | HSHELL_WINDOWDESTROYED) => {
            app.ask_neighbors_soon();
        }
        _ => {}
    });
    unsafe { DefWindowProcW(window, msg, wparam, lparam) }
}

fn track_leave(window: HWND) {
    let mut track = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: window,
        dwHoverTime: 0,
    };
    let _ = unsafe { TrackMouseEvent(&mut track) };
}

unsafe extern "system" fn widget_proc(window: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        // Клик не забирает фокус у того, что открыто.
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE => {
            with(|app| {
                if app.widget_hover.target() == 0.0 {
                    track_leave(window);
                    app.widget_hover.go(1.0, HOVER_MS);
                }
            });
            return LRESULT(0);
        }
        WM_MOUSELEAVE => {
            with(|app| {
                app.widget_pressed = false;
                app.widget_hover.go(0.0, HOVER_MS);
                app.paint_widget();
            });
            return LRESULT(0);
        }
        WM_LBUTTONDOWN => {
            with(|app| {
                app.widget_pressed = true;
                app.paint_widget();
            });
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            with(|app| {
                if std::mem::take(&mut app.widget_pressed) {
                    app.click_widget(0.0);
                    app.paint_widget();
                }
            });
            return LRESULT(0);
        }
        // Правая кнопка сразу ведёт в настройки.
        WM_RBUTTONUP => {
            with(|app| app.click_widget(1.0));
            return LRESULT(0);
        }
        _ => {}
    }
    unsafe { DefWindowProcW(window, msg, wparam, lparam) }
}

unsafe extern "system" fn flyout_proc(window: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            unsafe {
                let dc = BeginPaint(window, &mut paint);
                with(|app| app.flyout_canvas.as_ref().map(|c| c.blit(dc)));
                let _ = EndPaint(window, &paint);
            }
            return LRESULT(0);
        }
        WM_ERASEBKGND => return LRESULT(1),
        // Рамка нужна только композитору: места она не занимает и за неё не тянут.
        WM_NCCALCSIZE => return LRESULT(0),
        WM_NCHITTEST => return LRESULT(HTCLIENT as isize),
        // Неактивному окну Windows отключает размытие, а окно по сигналу открывается без фокуса.
        WM_NCACTIVATE => return unsafe { DefWindowProcW(window, msg, WPARAM(1), lparam) },
        WM_ACTIVATE => {
            if wparam.0 as u32 & 0xFFFF == WA_INACTIVE {
                with(App::close_flyout);
            } else {
                // По сигналу окно открылось само, но теперь им пользуются.
                with(|app| unsafe { KillTimer(Some(app.hub), TIMER_AUTOCLOSE) });
            }
        }
        WM_MOUSEMOVE => {
            with(|app| {
                track_leave(window);
                let hover = app.hit(lparam);
                let hover = hover.filter(|h| app.captured.is_none_or(|c| c == *h));
                app.point(hover, app.captured.is_some());
            });
        }
        WM_MOUSELEAVE => {
            with(|app| app.point(None, false));
        }
        WM_LBUTTONDOWN => {
            with(|app| {
                app.pointer.focus = None;
                app.captured = app.hit(lparam);
                unsafe { SetCapture(window) };
                app.point(app.captured, true);
            });
        }
        WM_LBUTTONUP => {
            with(|app| {
                let _ = unsafe { ReleaseCapture() };
                let target = app.captured.take().filter(|a| app.hit(lparam) == Some(*a));
                app.point(app.hit(lparam), false);
                if let Some(action) = target {
                    app.act(action);
                }
            });
        }
        WM_KEYDOWN => {
            with(|app| app.key(VIRTUAL_KEY(wparam.0 as u16)));
        }
        _ => {}
    }
    unsafe { DefWindowProcW(window, msg, wparam, lparam) }
}
