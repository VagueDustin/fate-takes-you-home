// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The windows, the tray icon, and which callback does what.

use std::rc::Rc;

use fate_win::shell::{MenuItem, ShellEvent};
use fate_win::single_instance::LaunchIntent;
use fate_win::{system, window};
use slint::winit_030::winit::event::{ElementState, MouseButton, WindowEvent};
use slint::winit_030::{EventResult, WinitWindowAccessor};
use slint::{CloseRequestResponse, ComponentHandle, Global};

use super::actions::Surface;
use super::history::Way;
use super::theme_tools::Leave;
use super::{App, Page};
use crate::glyphs::nav;
use crate::ui;
use crate::{gestures, hwnd, log_file};

const OPEN: u32 = 1;
const SHOW_PANEL: u32 = 2;
const RECONNECT: u32 = 3;
const SETTINGS: u32 = 4;
const EXIT: u32 = 5;

/// What a right click on the tray icon offers.
pub(crate) fn menu() -> Vec<MenuItem> {
    vec![
        MenuItem::default_command(OPEN, "Open"),
        MenuItem::command(SHOW_PANEL, "Show panel"),
        MenuItem::Separator,
        MenuItem::command(RECONNECT, "Reconnect"),
        MenuItem::command(SETTINGS, "Settings"),
        MenuItem::Separator,
        MenuItem::command(EXIT, "Exit"),
    ]
}

impl App {
    /// Does what a launch asked for.
    pub(crate) fn launch(self: &Rc<Self>, intent: LaunchIntent) {
        match intent {
            LaunchIntent::Window => self.open(None),
            LaunchIntent::Panel => self.panel.open(None),
            LaunchIntent::Tray => {}
        }
        // The full window has a strip for this.
        if intent != LaunchIntent::Window {
            self.tell_unsaved();
        }
    }

    pub(super) fn shell_event(self: &Rc<Self>, event: ShellEvent) {
        match event {
            ShellEvent::TrayClick { anchor, pressed } => self.panel.toggle(Some(anchor), pressed),
            ShellEvent::TrayDoubleClick => {
                let action = self.settings().tray_double_click_action;
                self.tray_action(action);
            }
            ShellEvent::TrayMiddleClick => {
                let action = self.settings().tray_middle_click_action;
                self.tray_action(action);
            }
            ShellEvent::MenuCommand(OPEN) => self.open(None),
            ShellEvent::MenuCommand(SHOW_PANEL) => self.panel.open(None),
            ShellEvent::MenuCommand(RECONNECT) => self.connect(),
            ShellEvent::MenuCommand(SETTINGS) => self.open(Some(Page::Settings)),
            ShellEvent::MenuCommand(EXIT) => self.exit(),
            ShellEvent::SecondInstance(intent) => self.launch(intent),
            ShellEvent::ClickedAway => {
                if !self.panel_stays() {
                    self.panel.close();
                }
            }
            ShellEvent::DisplayChanged => self.panel.follow_icon(),
            ShellEvent::SystemThemeChanged => self.repaint(),
            // Whatever the socket thinks, the server gave up on it while the computer slept.
            ShellEvent::PowerResumed => self.hub.reconnect(),
            // Also how an installer asks the app to get out of the way of its own files.
            ShellEvent::SessionEnding => self.quit(),
            ShellEvent::HotkeyDown(id) => self.hotkey_down(id),
            ShellEvent::HotkeyUp(id) => self.hotkey_up(id),
            ShellEvent::MenuCommand(_) => {}
        }
    }

    /// Shows the full window, in front, on a page if one is given.
    pub(super) fn open(self: &Rc<Self>, page: Option<Page>) {
        if let Some(page) = page {
            self.go(page);
        }
        // Pictures are taken off the screen, and must not take the keyboard from whoever is at
        // the desk.
        #[cfg(feature = "shots")]
        if self.panel.is_parked() {
            self.main.invoke_take_focus();
            return;
        }
        if let Err(error) = self.main.show() {
            log::error!("The window could not be shown: {error}");
            return;
        }
        self.main.window().set_minimized(false);
        let hwnd = hwnd::of(self.main.window());
        window::set_corners(hwnd, window::Corners::Round);
        window::force_foreground(hwnd);
        self.main.invoke_take_focus();
    }

    pub(super) fn go(&self, page: Page) {
        if self.is_held_by_editor(Leave::Page(page)) {
            return;
        }
        self.leaving_for(page);
        self.show_page(page);
    }

    pub(super) fn show_page(&self, page: Page) {
        self.main.global::<ui::App>().set_page(page as i32);
        self.close_details();
        if page == Page::Shortcuts {
            self.retry_shortcuts();
        }
    }

    /// Goes to a page from something on another, which takes the keyboard with it when it goes.
    pub(super) fn visit(&self, page: Page) {
        self.go(page);
        self.settle_focus(Surface::Main);
    }

    /// The close button. It hides the window or leaves, as the user chose.
    pub(super) fn dismiss(self: &Rc<Self>) {
        self.forget_question();
        self.confirm(Surface::Main, false);
        if self.is_held_by_editor(Leave::Window) {
            return;
        }
        self.stop_recording();
        if self.settings().close_to_tray && self.shell.borrow().is_some() {
            self.close_details();
            if let Err(error) = self.main.hide() {
                log::warn!("The window could not be hidden: {error}");
            }
        } else {
            self.exit();
        }
    }

    // ---------------------------------------------------------------- wiring

    pub(super) fn wire(self: &Rc<Self>) {
        self.wire_house(&self.main, Surface::Main);
        self.wire_house(&self.panel.window, Surface::Panel);
        self.wire_window();
        self.wire_pages();
        self.wire_shortcuts();
        self.wire_asking();
        self.wire_layout();
        self.wire_welcome();
        self.wire_pins();
        self.wire_notices();
        self.wire_theme_tools();
        self.wire_updates();

        let icons = self.panel.window.global::<ui::Icons>();
        icons.set_settings(nav::SETTINGS.into());
        self.panel.window.on_settings(self.weakly(|app| {
            app.panel.close();
            app.open(Some(Page::Settings));
        }));
        self.panel
            .window
            .on_arrange_widgets(self.weakly(|app| app.arrange_panel()));
        self.panel.window.on_expand(self.weakly(|app| {
            let nothing_pinned = app.settings().pinned.is_empty();
            app.panel.close();
            app.open(Some(if nothing_pinned {
                Page::Everything
            } else {
                Page::Home
            }));
        }));
    }

    /// A callback that does nothing once the app has gone.
    pub(super) fn weakly(
        self: &Rc<Self>,
        act: impl Fn(&Rc<Self>) + 'static,
    ) -> impl Fn() + 'static {
        let app = Rc::downgrade(self);
        move || {
            if let Some(app) = app.upgrade() {
                act(&app);
            }
        }
    }

    /// The same for a callback with something to say.
    pub(super) fn weakly_with<T>(
        self: &Rc<Self>,
        act: impl Fn(&Rc<Self>, T) + 'static,
    ) -> impl Fn(T) + 'static {
        let app = Rc::downgrade(self);
        move |value| {
            if let Some(app) = app.upgrade() {
                act(&app, value);
            }
        }
    }

    /// What both windows can do to the house.
    fn wire_house<W>(self: &Rc<Self>, window: &W, surface: Surface)
    where
        W: ComponentHandle + 'static,
        for<'a> ui::House<'a>: Global<'a, W>,
        for<'a> ui::Confirm<'a>: Global<'a, W>,
        for<'a> ui::App<'a>: Global<'a, W>,
        for<'a> ui::Gestures<'a>: Global<'a, W>,
    {
        let moves = window.global::<ui::Gestures>();
        moves.on_pose(|commands, at, vigour| {
            gestures::pose(&commands, at.into(), vigour.into()).into()
        });
        moves.on_glint(|commands, at, vigour| {
            gestures::glint(&commands, at.into(), vigour.into()).into()
        });
        let house = window.global::<ui::House>();
        house.set_pinned(self.board.borrow().pinned());
        house.on_tap(self.weakly_with(move |app, id: slint::SharedString| app.tap(&id, surface)));
        let app = Rc::downgrade(self);
        house.on_drag(move |id, value| {
            if let Some(app) = app.upgrade() {
                app.drag(&id, value, surface);
            }
        });
        house.on_details(self.weakly_with(move |app, id: slint::SharedString| {
            if surface == Surface::Panel {
                app.panel.close();
                app.open(Some(Page::Home));
                // Unsaved changes have something to ask first, and the sheet would open behind it.
                if app.page() != Page::Home {
                    app.open_details_after_question(&id);
                    return;
                }
            }
            app.open_details(&id);
        }));
        house.on_pin(self.weakly_with(|app, id: slint::SharedString| app.toggle_pin(&id)));
        house.on_room(self.weakly_with(|app, room: slint::SharedString| {
            // In this order, so that going back leaves the search as it was.
            app.visit(Page::Everything);
            app.main.global::<ui::Browser>().set_query(room);
            app.search();
        }));
        house.on_all_off(self.weakly(|app| app.all_off()));
        house.on_heard(self.weakly(|app| app.quieten()));

        let confirm = window.global::<ui::Confirm>();
        confirm.on_answer(self.weakly_with(move |app, yes| app.confirm(surface, yes)));

        window
            .global::<ui::App>()
            .set_version(env!("CARGO_PKG_VERSION").into());
        window.global::<ui::App>().set_demo(self.is_demo());
    }

    fn wire_window(self: &Rc<Self>) {
        let icons = self.main.global::<ui::Icons>();
        icons.set_home(nav::HOME.into());
        icons.set_everything(nav::EVERYTHING.into());
        icons.set_layout(nav::LAYOUT.into());
        icons.set_appearance(nav::APPEARANCE.into());
        icons.set_shortcuts(nav::SHORTCUTS.into());
        icons.set_settings(nav::SETTINGS.into());
        icons.set_help(nav::HELP.into());

        let bar = self.main.global::<ui::App>();
        bar.on_go(self.weakly_with(|app, index| app.go(Page::at(index))));
        bar.on_visit(self.weakly_with(|app, index| app.visit(Page::at(index))));
        bar.on_back(self.weakly(|app| app.step_pages(Way::Back)));
        bar.on_forward(self.weakly(|app| app.step_pages(Way::Forward)));
        let house = self.main.global::<ui::House>();
        house.set_rooms(self.rooms.clone().into());
        house.set_counts(self.counts.clone().into());
        bar.on_drag(self.weakly(|app| {
            app.main.window().with_winit_window(|window| {
                if let Err(error) = window.drag_window() {
                    log::debug!("The window could not be dragged: {error}");
                }
            });
        }));
        bar.on_minimise(self.weakly(|app| app.main.window().set_minimized(true)));
        bar.on_maximise(self.weakly(|app| {
            let window = app.main.window();
            window.set_maximized(!window.is_maximized());
        }));
        bar.on_dismiss(self.weakly(|app| app.dismiss()));
        bar.on_open_link(self.weakly_with(|app, link: slint::SharedString| {
            if let Err(error) = system::open_url(&link) {
                app.toast("That could not be opened", &error.to_string(), true);
            }
        }));
        self.main.window().on_close_requested({
            let dismiss = self.weakly(|app| app.dismiss());
            move || {
                dismiss();
                // Hiding is done above when that is what was wanted.
                CloseRequestResponse::KeepWindowShown
            }
        });

        let window = self.main.as_weak();
        let themes = Rc::downgrade(self);
        let recorder = Rc::downgrade(self);
        self.main.window().on_winit_window_event(move |_, event| {
            if let Some(app) = themes.upgrade() {
                match event {
                    WindowEvent::HoveredFile(_) => app.theme_file_near(true),
                    WindowEvent::HoveredFileCancelled => app.theme_file_near(false),
                    WindowEvent::DroppedFile(path) => app.theme_dropped(path.clone()),
                    _ => {}
                }
            }
            if let Some(app) = recorder.upgrade() {
                match event {
                    WindowEvent::KeyboardInput { event, .. } if app.hear_key(event) => {
                        return EventResult::PreventDefault;
                    }
                    // No key arrives any more, and every shortcut is waiting for it to finish.
                    WindowEvent::Focused(false) => app.stop_recording(),
                    // Perhaps from closing whatever had the keys.
                    WindowEvent::Focused(true) => app.retry_shortcuts(),
                    WindowEvent::MouseInput {
                        state: ElementState::Pressed,
                        button: button @ (MouseButton::Back | MouseButton::Forward),
                        ..
                    } => {
                        app.step_pages(if *button == MouseButton::Back {
                            Way::Back
                        } else {
                            Way::Forward
                        });
                    }
                    _ => {}
                }
            }
            if let Some(main) = window.upgrade() {
                let app = main.global::<ui::App>();
                match event {
                    WindowEvent::Resized(_) => app.set_maximised(main.window().is_maximized()),
                    // The sky holds still while somebody is working in another window.
                    WindowEvent::Focused(focused) => app.set_awake(*focused),
                    _ => {}
                }
            }
            EventResult::Propagate
        });
        let panel = Rc::downgrade(self);
        self.panel
            .window
            .window()
            .on_winit_window_event(move |_, event| {
                if let WindowEvent::Focused(false) = event
                    && let Some(app) = panel.upgrade()
                    && !app.panel_stays()
                {
                    app.panel.close();
                }
                EventResult::Propagate
            });
    }

    fn wire_pages(self: &Rc<Self>) {
        let browser = self.main.global::<ui::Browser>();
        browser.set_rows(self.board.borrow().rows());
        browser.on_search(self.weakly_with(|app, _: slint::SharedString| app.search()));
        browser.on_columns_changed(self.weakly(|app| app.search()));
        browser.on_group_by(self.weakly_with(|app, index| app.group_by(index)));
        browser.on_size_tiles(self.weakly_with(|app, index| app.size_tiles(index)));
        browser.on_show_unavailable(self.weakly_with(|app, on| {
            app.update_browser(|settings| settings.show_unavailable = on);
        }));
        browser.on_show_diagnostics(self.weakly_with(|app, on| {
            app.update_browser(|settings| settings.show_auxiliary_entities = on);
        }));

        let details = self.main.global::<ui::Details>();
        details.set_warm(crate::light::WARM);
        details.set_neutral(crate::light::NEUTRAL);
        details.set_cool(crate::light::COOL);
        details.on_close(self.weakly(|app| app.close_details()));
        let app = Rc::downgrade(self);
        details.on_set_value(move |control, value| {
            if let Some(app) = app.upgrade() {
                app.set_value(control, value);
            }
        });
        let app = Rc::downgrade(self);
        details.on_choose(move |control, index| {
            if let Some(app) = app.upgrade() {
                app.choose(&control, index);
            }
        });
        details.on_act(self.weakly_with(|app, action: slint::SharedString| {
            if let Some(id) = app.details_entity() {
                app.act(&id, &action);
            }
        }));

        let looks = self.main.global::<ui::Appearance>();
        looks.on_choose(self.weakly_with(|app, index| app.choose_theme(index)));
        looks.on_set_animations(self.weakly_with(|app, on| app.set_animations(on)));
        looks.on_open_folder(self.weakly(|app| app.open_themes_folder()));
        looks.on_reload(self.weakly(|app| app.reload_themes(true)));

        self.main
            .global::<ui::Toasts>()
            .on_close(self.weakly(|app| {
                app.main.global::<ui::Toasts>().set_showing(false);
            }));

        self.wire_settings();
    }

    fn wire_settings(self: &Rc<Self>) {
        use fate_core::settings::TrayAction;
        let gesture = |index: i32| {
            usize::try_from(index)
                .ok()
                .and_then(|index| TrayAction::ALL.get(index))
                .copied()
                .unwrap_or(TrayAction::None)
        };
        let page = self.main.global::<ui::Settings>();
        page.on_address_edited(self.weakly(|app| app.address_changed()));
        page.on_test(self.weakly(|app| app.test_connection()));
        page.on_save(self.weakly(|app| app.save_connection()));
        page.on_forget_token(self.weakly(|app| app.forget_token()));
        page.on_set_autostart(self.weakly_with(|app, on| app.set_autostart(on)));
        page.on_set_close_to_tray(self.weakly_with(|app, on| {
            app.update_settings(|settings| settings.close_to_tray = on);
            app.main.global::<ui::Settings>().set_close_to_tray(on);
        }));
        page.on_set_keep_panel_open(self.weakly_with(|app, on| {
            app.update_settings(|settings| settings.pin_flyout_open = on);
            app.main.global::<ui::Settings>().set_keep_panel_open(on);
        }));
        page.on_set_double_click(self.weakly_with(move |app, index| {
            app.update_settings(|settings| settings.tray_double_click_action = gesture(index));
            app.main.global::<ui::Settings>().set_double_click(index);
        }));
        page.on_set_middle_click(self.weakly_with(move |app, index| {
            app.update_settings(|settings| settings.tray_middle_click_action = gesture(index));
            app.main.global::<ui::Settings>().set_middle_click(index);
        }));
        page.on_set_verbose(self.weakly_with(|app, on| {
            app.update_settings(|settings| settings.verbose_logging = on);
            log_file::set_verbose(on);
            app.main.global::<ui::Settings>().set_verbose(on);
        }));
        page.on_open_folder(self.weakly(|app| {
            // Until something has been saved there is no folder to open.
            let folder = &app.setup.folders.data;
            if let Err(error) = std::fs::create_dir_all(folder) {
                log::warn!("The settings folder could not be made: {error}");
            }
            app.open_path(folder);
        }));
        page.on_open_log(self.weakly(|app| app.open_path(&app.setup.folders.log())));
    }
}
