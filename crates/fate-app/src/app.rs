// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The application: two windows, one connection, one tray icon, and what passes between them.
//!
//! All of it lives on the UI thread. The connection runs on Tokio and the tray on a thread of its
//! own, and both reach the app only by leaving a [`Message`] for it.

mod actions;
mod asking;
mod browse;
mod connection;
mod details;
mod history;
mod layout;
mod notices;
mod pins;
mod shortcuts;
#[cfg(feature = "shots")]
mod shots;
mod theme_tools;
mod themes;
mod updates;
mod welcome;
mod windows;

use std::cell::{Cell, RefCell};
use std::error::Error;
use std::rc::Rc;
use std::time::Duration;

use fate_core::browser::Browser;
use fate_core::{AppSettings, SettingsStore};
use fate_ha::{ClientOptions, HistoryPoint, Hub, HubEvent};
use fate_theme::ThemeRepository;
use fate_win::autostart::Autostart;
use fate_win::shell::{ShellEvent, ShellHandle};
use fate_win::{AppIdentity, system};
use slint::{ComponentHandle, SharedString, Timer, VecModel};
use tokio::runtime::Handle;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::board::Board;
use crate::folders::Folders;
use crate::log_file;
use crate::panel::Panel;
use crate::ui::{self, CountData, MainWindow, RoomData, ToastData};

use actions::Surface;
use asking::Asking;
use details::Details;
use themes::{LastTheme, ThemeWatcher};

#[cfg(feature = "shots")]
pub(crate) use shots::take as take_shots;
pub(crate) use windows::menu;

/// The pages, in the order the rail lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Page {
    Home,
    Everything,
    Shortcuts,
    Appearance,
    Settings,
    About,
}

impl Page {
    /// The page the window knows by a number.
    const fn at(index: i32) -> Self {
        match index {
            0 => Self::Home,
            1 => Self::Everything,
            2 => Self::Shortcuts,
            3 => Self::Appearance,
            4 => Self::Settings,
            _ => Self::About,
        }
    }
}

/// What a command was, which decides what its answer means to the tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sent {
    /// A press, or one of the extra controls.
    Command,
    /// A slider that settled.
    Slider,
    /// A press from the tray icon, where there may be no window to show a failure in.
    Gesture,
}

/// Something that happened on another thread.
#[derive(Debug)]
pub(crate) enum Message {
    Hub(HubEvent),
    Shell(ShellEvent),
    /// A command came back.
    Answered {
        entity_id: String,
        sent: Sent,
        result: Result<(), String>,
    },
    /// Turning every light off came back.
    AllOff(Result<(), String>),
    /// The Test connection button has its answer.
    Tested(Result<String, String>),
    /// A sensor's last day.
    History {
        entity_id: String,
        points: Vec<HistoryPoint>,
    },
    /// A shortcut's commands came back.
    Shortcut(shortcuts::Ran),
    /// The readings behind a graph on the Home page or in the panel.
    Graph {
        entity_id: String,
        hours: i32,
        points: Vec<HistoryPoint>,
    },
    /// Something in the themes folder changed.
    ThemesChanged,
    /// A check for a newer version, or the download of one, got somewhere.
    Update(updates::Event),
    /// The theme tools heard from a dialog or finished some work.
    ThemeTools(theme_tools::News),
    /// Something the guided setup asked for.
    Welcome(welcome::News),
}

/// How the app was started.
pub(crate) struct Setup {
    pub(crate) identity: AppIdentity,
    pub(crate) folders: Folders,
    pub(crate) runtime: Handle,
    /// The invented house to use instead of the saved server.
    pub(crate) demo: Option<ClientOptions>,
    /// The theme to use instead of the saved one.
    pub(crate) theme: Option<String>,
}

/// Everything, on the UI thread.
pub(crate) struct App {
    setup: Setup,
    pub(crate) main: MainWindow,
    pub(crate) panel: Rc<Panel>,
    shell: RefCell<Option<ShellHandle>>,
    settings: RefCell<SettingsStore>,
    themes: RefCell<ThemeRepository>,
    watcher: RefCell<Option<ThemeWatcher>>,
    autostart: Option<Autostart>,
    hub: Hub,
    outbox: UnboundedSender<Message>,
    board: RefCell<Board>,
    browser: RefCell<Browser>,
    details: Details,
    shortcuts: shortcuts::Shortcuts,
    layout: layout::Layout,
    notices: notices::Notices,
    welcome: welcome::Welcome,
    pins: pins::Pins,
    theme_tools: theme_tools::ThemeTools,
    updates: updates::Updates,
    asking: Asking,
    history: RefCell<history::History>,
    rooms: Rc<VecModel<RoomData>>,
    counts: Rc<VecModel<CountData>>,
    /// Whether the board holds what the house looks like now. A connection alone does not mean
    /// that: the list still has to arrive, and may fail to.
    has_house: Cell<bool>,
    /// The theme in use, for as long as its file is there but cannot be read.
    last_theme: RefCell<Option<LastTheme>>,
    toast_serial: Cell<i32>,
    /// Wakes the board when a drag settles or a guess runs out.
    board_timer: Timer,
    /// Gathers a burst of changes into one recount of the house.
    recount_timer: Timer,
    /// The same for the browser, which is dearer.
    relist_timer: Timer,
    toast_timer: Timer,
    note_timer: Timer,
    /// Reads a theme again that was caught half saved.
    theme_timer: Timer,
}

/// Before this one it was a .NET app.
const FIRST_RUST_VERSION: &str = "1.0.0";

impl App {
    /// Builds the windows, wires them up and starts connecting. Nothing is shown yet.
    pub(crate) fn start(setup: Setup) -> Result<Rc<Self>, Box<dyn Error>> {
        let (outbox, inbox) = unbounded_channel();
        let hub = {
            let outbox = outbox.clone();
            Hub::new(setup.runtime.clone(), move |event| {
                // Fails only once the app has gone, and then nobody minds.
                let _ = outbox.send(Message::Hub(event));
            })
        };
        let mut settings = SettingsStore::open(setup.folders.settings());
        settings.keep_from_before(FIRST_RUST_VERSION);
        log_file::set_verbose(settings.current().verbose_logging);
        if setup.demo.is_some() {
            settings.update(demo_settings);
        }
        let themes = ThemeRepository::new(setup.folders.themes());
        let autostart = std::env::current_exe()
            .ok()
            .filter(|_| setup.demo.is_none())
            .map(|exe| Autostart::new(&setup.identity, exe));

        let app = Rc::new(Self {
            panel: Panel::new()?,
            main: MainWindow::new()?,
            shell: RefCell::default(),
            settings: settings.into(),
            themes: themes.into(),
            watcher: RefCell::default(),
            autostart,
            hub,
            outbox,
            board: Board::new().into(),
            browser: Browser::new([]).into(),
            details: Details::default(),
            shortcuts: shortcuts::Shortcuts::default(),
            layout: layout::Layout::default(),
            notices: notices::Notices::default(),
            welcome: welcome::Welcome::default(),
            pins: pins::Pins::default(),
            theme_tools: theme_tools::ThemeTools::default(),
            updates: updates::Updates::default(),
            asking: Asking::default(),
            history: RefCell::default(),
            rooms: Rc::default(),
            counts: Rc::default(),
            has_house: Cell::default(),
            last_theme: RefCell::default(),
            toast_serial: Cell::default(),
            board_timer: Timer::default(),
            recount_timer: Timer::default(),
            relist_timer: Timer::default(),
            toast_timer: Timer::default(),
            note_timer: Timer::default(),
            theme_timer: Timer::default(),
            setup,
        });
        app.wire();
        app.paint();
        app.list_themes();
        app.watch_themes();
        if let Some(autostart) = &app.autostart {
            autostart.repair_if_stale();
        }
        app.show_settings();
        // Started in the tray there is no focus to lose, and so nothing to say the sky is unseen.
        app.main.global::<ui::App>().set_awake(false);
        app.follow_saving();
        app.connect();
        app.welcome();
        listen(&app, inbox)?;
        Ok(app)
    }

    /// A handle to leave messages with from any thread.
    pub(crate) fn outbox(&self) -> UnboundedSender<Message> {
        self.outbox.clone()
    }

    /// Takes over the tray icon.
    pub(crate) fn set_shell(&self, shell: ShellHandle) {
        self.panel.set_shell(shell.clone());
        self.claim_shortcuts(Box::new(shell.clone()));
        self.shell.replace(Some(shell));
    }

    fn is_demo(&self) -> bool {
        self.setup.demo.is_some()
    }

    fn settings(&self) -> std::cell::Ref<'_, AppSettings> {
        std::cell::Ref::map(self.settings.borrow(), SettingsStore::current)
    }

    /// Changes a setting and saves it, saying so when saving stops working. Returns whether it is
    /// saved.
    fn update_settings(&self, change: impl FnOnce(&mut AppSettings)) -> bool {
        let mut store = self.settings.borrow_mut();
        let was_well = store.problem().is_none();
        store.update(change);
        let problem = store.problem().map(str::to_owned);
        drop(store);
        self.apply_shortcuts();
        self.lay_out_again();
        self.follow_saving();
        if problem.is_some() && was_well {
            self.tell_unsaved();
        }
        problem.is_none()
    }

    /// The same for something the user pressed Save for, who is told every time it fails.
    fn save_settings(&self, change: impl FnOnce(&mut AppSettings)) -> bool {
        let saved = self.update_settings(change);
        if !saved {
            self.tell_unsaved();
        }
        saved
    }

    /// The same global in both windows.
    fn both<'a, G>(&'a self) -> [G; 2]
    where
        G: slint::Global<'a, MainWindow> + slint::Global<'a, ui::PanelWindow>,
    {
        [self.main.global::<G>(), self.panel.window.global::<G>()]
    }

    fn receive(self: &Rc<Self>, message: Message) {
        match message {
            Message::Hub(event) => self.hub_event(event),
            Message::Shell(event) => self.shell_event(event),
            Message::Answered {
                entity_id,
                sent,
                result,
            } => {
                self.answered(&entity_id, sent, result);
            }
            Message::AllOff(Ok(())) => self.note("All lights off"),
            Message::AllOff(Err(reason)) => {
                let what = "The lights could not be turned off";
                self.note_failure(&format!("{what}. {reason}"));
                if self.is_window_seen() {
                    self.toast(what, &reason, true);
                } else if !self.panel.is_open() {
                    // Somebody on the way out of the house has closed the panel by now.
                    self.notify(&format!("{what}. {reason}"));
                }
            }
            Message::Tested(result) => self.tested(result),
            Message::History { entity_id, points } => self.draw_history(&entity_id, &points),
            Message::Shortcut(ran) => self.shortcut_ran(ran),
            Message::Graph {
                entity_id,
                hours,
                points,
            } => self.draw_graph(&entity_id, hours, &points),
            Message::ThemesChanged => self.reload_themes(false),
            Message::Update(event) => self.update_event(event),
            Message::ThemeTools(news) => self.theme_news(news),
            Message::Welcome(news) => self.welcome_news(news),
        }
    }

    // ---------------------------------------------------------------- small talk

    /// Puts the keyboard where it belongs in a window: in its dialog, in its sheet, or nowhere in
    /// particular. Without this, whatever just disappeared would keep it, and no key would work.
    fn settle_focus(&self, surface: Surface) {
        match surface {
            Surface::Main => self.main.invoke_take_focus(),
            Surface::Panel => self.panel.window.invoke_take_focus(),
        }
    }

    /// Announces a failure from the tray icon, for when there may be no window to show it in.
    fn notify(&self, text: &str) {
        if let Some(shell) = &*self.shell.borrow() {
            shell.notify(&self.setup.identity.product_name, text);
        }
    }

    /// Says something at the bottom of the main window. A failure stays until it is closed.
    fn toast(&self, text: &str, detail: &str, failed: bool) {
        let serial = self.toast_serial.get().wrapping_add(1);
        self.toast_serial.set(serial);
        let toasts = self.main.global::<ui::Toasts>();
        toasts.set_current(ToastData {
            text: text.into(),
            detail: detail.into(),
            failed,
            serial,
        });
        toasts.set_showing(true);
        if failed {
            self.toast_timer.stop();
        } else {
            let window = self.main.as_weak();
            self.toast_timer.start(
                slint::TimerMode::SingleShot,
                Duration::from_millis(4500),
                move || {
                    if let Some(window) = window.upgrade() {
                        window.global::<ui::Toasts>().set_showing(false);
                    }
                },
            );
        }
    }

    /// Says what just happened at the foot of the panel, for a few seconds.
    fn note(self: &Rc<Self>, text: &str) {
        self.show_note(text, "", Duration::from_secs(4));
    }

    /// The same for something that was not done. A reason is longer, and nobody was expecting it.
    fn note_failure(self: &Rc<Self>, reason: &str) {
        self.show_note("", reason, Duration::from_secs(10));
    }

    fn show_note(self: &Rc<Self>, done: &str, reason: &str, stays: Duration) {
        for house in self.both::<ui::House>() {
            house.set_last_action(done.into());
            house.set_went_wrong(reason.into());
        }
        let clear = self.weakly(|app| app.quieten());
        self.note_timer
            .start(slint::TimerMode::SingleShot, stays, clear);
    }

    /// Clears the foot of the panel.
    fn quieten(&self) {
        self.note_timer.stop();
        for house in self.both::<ui::House>() {
            house.set_last_action(SharedString::default());
            house.set_went_wrong(SharedString::default());
        }
    }

    /// Saves, and takes the tray icon away. Doing it twice does no harm.
    pub(crate) fn put_away(&self) {
        self.settle_label();
        self.save_name();
        self.settings.borrow_mut().save();
        if let Some(shell) = self.shell.take() {
            shell.shutdown();
        }
    }

    /// Leaves.
    pub(crate) fn quit(&self) {
        self.put_away();
        if let Err(error) = slint::quit_event_loop() {
            log::error!("The app could not be closed cleanly: {error}");
        }
    }

    /// Closes the connection politely, once the windows have gone.
    pub(crate) async fn hang_up(&self) {
        self.hub.shutdown().await;
    }
}

/// Hands messages over on the UI thread for as long as there is an app to hand them to.
fn listen(app: &Rc<App>, mut inbox: UnboundedReceiver<Message>) -> Result<(), Box<dyn Error>> {
    let app = Rc::downgrade(app);
    slint::spawn_local(async move {
        while let Some(message) = inbox.recv().await {
            let Some(app) = app.upgrade() else {
                return;
            };
            app.receive(message);
        }
    })?;
    Ok(())
}

/// What the invented house starts with.
fn demo_settings(settings: &mut AppSettings) {
    for id in [
        "light.long_table",
        "light.chandelier",
        "scene.feast",
        "cover.tall_curtains",
        "climate.great_hall",
        "media_player.gramophone",
        "lock.front_gate",
        "sensor.cellar_temperature",
        "scene.stargazing",
    ] {
        settings.set_pinned(id, true);
    }
}

/// Whether Windows has asked for less motion.
fn reduced_motion() -> bool {
    system::reduced_motion()
}
