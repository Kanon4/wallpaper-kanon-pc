//! The guardian role: the only part of the program that is always there, and
//! therefore the smallest. It owns the tray icon and the library, starts the
//! other roles, and decides when the wallpaper plays.
//!
//! One thread, asleep until something happens: a message, the end of a child
//! process, or the time for the next look at the screens.

mod coverage;
mod events;
mod mood;
mod runner;
mod session;
mod tray;
mod watcher;
mod workshop;

use crate::app;
use crate::library::{Library, Wallpaper};
use crate::messages::*;
use crate::panel;
use crate::platform::autostart;
use crate::platform::controls;
use crate::platform::geometry::Rect;
use crate::platform::log;
use crate::platform::process::{self, Family};
use crate::platform::sandbox;
use crate::platform::screens::{self, Screen};
use crate::platform::window::{self, Look};
use crate::porter::Job;
use crate::words::LanguageChoice;
use events::{Event, Events};
use mood::{Mood, Situation, TIME_TO_FALL_ASLEEP};
use runner::{Runner, Scene};
use session::Session;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::process::Child;
use std::time::{Duration, Instant};
use tray::{Choice, Tray};
use watcher::Watcher;
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::{CreateMutexW, INFINITE};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Result, w};
use workshop::Workshop;

/// How often to look at the screens when nothing seems to happen.
const QUIET_PAUSE: Duration = Duration::from_secs(2);
/// Windows glide into place, so after a change we look again soon.
const PAUSE_AFTER_CHANGE: Duration = Duration::from_millis(250);
/// Moving a window causes hundreds of changes per second. This is enough.
const SHORTEST_PAUSE: Duration = Duration::from_millis(100);
/// Windows needs a moment to arrange itself on new screens.
const SCREENS_SETTLE: Duration = Duration::from_secs(1);
/// So long after something has happened nobody needs the memory that it took.
const TIDY_AFTER: Duration = Duration::from_secs(3);
/// Windows goes on working inside of us for some time, for example after a menu
/// was open. This is for what comes late.
const TIDY_EVERY: Duration = Duration::from_secs(60);

/// Returns when the user exits the program.
pub fn run(opens_panel: bool) -> Result<()> {
    if !is_the_only_one() {
        if opens_panel {
            ask_the_other_one_to_open_the_panel();
        }
        return Ok(());
    }
    log::trim_old_lines();
    log::line(&format!("{} {} starts", app::NAME, app::VERSION));

    let events = Events::new();
    // An ordinary window that is never shown. The kind that only exists for
    // messages would not hear about new screens or a new Explorer.
    let window = window::create(
        Look {
            class: GUARDIAN_CLASS,
            title: w!("Wallpaper Kanon PC"),
            style: WS_POPUP,
            ex_style: WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            bounds: Rect::default(),
            parent: None,
        },
        events.clone(),
    )?;
    let mut guardian = Guardian::new(window)
        .inspect_err(|error| explain(&format!("{}\n\n{error}", LanguageChoice::Automatic.words().cannot_start)))?;
    guardian.library.delete_leftovers();
    guardian.on_library_changed();
    if opens_panel {
        guardian.open_panel();
    }
    while guardian.is_running {
        guardian.sleep_until_something_happens();
        window::dispatch_waiting_messages();
        while let Some(event) = events.next() {
            guardian.on_event(event);
        }
        guardian.check_children();
        guardian.look_if_it_is_time();
        guardian.tidy_if_it_is_time();
    }
    guardian.say_goodbye();
    Ok(())
}

/// Without this the program would just not be there, and nobody would know why.
pub fn explain(text: &str) {
    controls::use_modern_ones();
    let (text, title) = (HSTRING::from(text), HSTRING::from(app::NAME));
    unsafe { MessageBoxW(None, &text, &title, MB_ICONERROR | MB_SETFOREGROUND) };
}

fn is_the_only_one() -> bool {
    unsafe {
        // Windows closes it when we exit, not a moment earlier.
        let _ = CreateMutexW(None, false, w!("WallpaperKanonPC"));
        GetLastError() != ERROR_ALREADY_EXISTS
    }
}

fn ask_the_other_one_to_open_the_panel() {
    // It may have been started only a moment ago, so give it some time.
    for _ in 0..20 {
        if let Ok(guardian) = unsafe { FindWindowW(GUARDIAN_CLASS, None) } {
            // The user has clicked on us, so only we may pass the focus on.
            let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
            return post(guardian, OPEN_PANEL, 0, 0);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

struct Guardian {
    window: HWND,
    is_running: bool,
    family: Family,
    tray: Tray,
    library: Library,
    workshop: Workshop,
    runner: Runner,

    panel: Option<Child>,
    /// Null until the panel says hello.
    panel_window: HWND,

    session: Session,
    watcher: Watcher,
    screens: Vec<Screen>,
    screens_changed: Option<Instant>,

    /// What should be on the screens right now.
    scene: Option<Scene>,
    /// Since when nobody can see the wallpaper.
    hidden_since: Option<Instant>,
    last_look: Instant,
    next_look: Instant,
    next_tidy: Instant,
}

impl Guardian {
    fn new(window: HWND) -> Result<Self> {
        Ok(Self {
            window,
            is_running: true,
            family: Family::new()?,
            tray: Tray::new(window),
            library: Library::load()?,
            workshop: Workshop::default(),
            runner: Runner::new(window),
            panel: None,
            panel_window: HWND::default(),
            session: Session::watch(window),
            watcher: Watcher::start(),
            screens: screens::all(),
            screens_changed: None,
            scene: None,
            hidden_since: None,
            last_look: Instant::now(),
            next_look: Instant::now(),
            next_tidy: Instant::now() + TIDY_AFTER,
        })
    }

    fn sleep_until_something_happens(&self) {
        let children =
            [self.panel.as_ref(), self.workshop.process()].into_iter().flatten().chain(self.runner.processes());
        let children: Vec<HANDLE> = children.map(|child| HANDLE(child.as_raw_handle())).collect();
        let is_unfinished = self.runner.is_busy()
            || self.screens_changed.is_some()
            || !self.tray.is_visible
            || self.next_tidy <= Instant::now() + TIDY_AFTER;
        let is_anybody_there = self.session.is_display_on && !self.session.is_locked;
        let must_look = is_unfinished || (self.scene.is_some() && is_anybody_there);
        let pause = if must_look {
            self.next_look.saturating_duration_since(Instant::now()).as_millis() as u32
        } else {
            INFINITE
        };
        unsafe { MsgWaitForMultipleObjectsEx(Some(&children), pause, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
    }

    fn on_event(&mut self, event: Event) {
        match event {
            Event::OpenPanel => self.open_panel(),
            Event::OpenMenu => self.open_menu(),
            Event::Quit => self.is_running = false,

            Event::PanelOpened(window) if self.is_our_panel(window) => self.panel_window = window,
            Event::PanelOpened(_) => {}
            Event::Activate(id) => {
                self.library.activate(id);
                self.on_library_changed();
            }
            Event::Remove(id) => {
                self.workshop.cancel(id, &self.family);
                self.library.remove(id);
                self.on_library_changed();
            }
            Event::StartWithWindows(is_wanted) => self.start_with_windows(is_wanted),
            Event::Letter(Letter::Add(video)) => {
                self.library.add(Path::new(&video));
                self.on_library_changed();
            }
            Event::Letter(Letter::ToggleScreen(id)) => {
                self.library.toggle_screen(&id.to_string_lossy(), &screens::all());
                self.on_library_changed();
            }

            Event::Progress { wallpaper, percent } if self.workshop.current() == Some(wallpaper) => {
                post(self.panel_window, CONVERT_PROGRESS, wallpaper as usize, percent.clamp(0, 99));
            }
            Event::Progress { .. } => {}

            Event::PlayerOpened(player) => self.runner.on_opened(player),
            Event::PlayerShowing(player) => {
                self.runner.on_showing(player);
                self.look_soon();
            }
            Event::PlayerAsleep { player, position } => self.runner.on_asleep(player, position),

            Event::ScreensChanged => self.screens_changed = Some(Instant::now()),
            Event::ExplorerStarted => {
                log::line("Explorer has started again");
                self.tray.show_again();
                self.runner.start_over();
                self.look_soon();
            }
            Event::SessionChanged(event) => {
                self.session.on_session_change(event);
                self.look_soon();
            }
            Event::PowerChanged { setting, value } => {
                self.session.on_power_change(setting, value);
                self.look_soon();
            }
        }
        self.next_tidy = Instant::now() + TIDY_AFTER;
    }

    /// Any program can say that it is the panel.
    fn is_our_panel(&self, window: HWND) -> bool {
        self.panel.as_ref().is_some_and(|panel| panel.id() == window::owner_of(window))
    }

    /// The user has decided, in the panel or in the tray menu.
    fn start_with_windows(&mut self, is_wanted: bool) {
        self.library.starts_with_windows = Some(is_wanted);
        if is_wanted {
            autostart::forget_task_manager();
        }
        self.on_library_changed();
    }

    /// Every change of the library ends here.
    fn on_library_changed(&mut self) {
        self.library.save();
        autostart::set(self.library.wants_to_start_with_windows());
        for wallpaper in self.library.wallpapers.iter().filter(|wallpaper| !wallpaper.is_ready()) {
            let job = Job { id: wallpaper.id, guardian: self.window, source: wallpaper.source.clone() };
            self.workshop.add(job, &self.family);
        }
        self.set_the_scene();
        post(self.panel_window, LIBRARY_CHANGED, 0, 0);
    }

    /// Works out what should be on the screens. Whatever went wrong before may
    /// work now, so the player gets all its chances again.
    fn set_the_scene(&mut self) {
        let is_ready = |id: &u32| self.library.get(*id).is_some_and(Wallpaper::is_ready);
        let current = self.scene.as_ref().map(|scene| scene.wallpaper);
        let wallpaper = match self.library.active {
            Some(active) if is_ready(&active) => Some(active),
            // Still being prepared. The one before it keeps playing until then.
            Some(_) => current.filter(is_ready),
            None => None,
        };
        let screens = self.library.chosen_screens(&self.screens);
        self.scene = wallpaper.map(|wallpaper| Scene { wallpaper, screens, desktop: screens::whole_desktop() });
        self.runner.forgive();
        self.look_soon();
    }

    /// Notices child processes that have ended.
    fn check_children(&mut self) {
        if let Some((id, result)) = self.workshop.take_result(&self.family) {
            if let Err(failure) = result {
                let was_active = self.library.active == Some(id);
                self.library.remove(id);
                if was_active && let Some(scene) = &self.scene {
                    self.library.activate(scene.wallpaper);
                }
                let words = self.library.language.words();
                self.report(CONVERT_FAILED, failure as isize, words.failure(failure));
            }
            self.on_library_changed();
        }
        if !self.runner.check_processes() {
            self.report(PLAYER_FAILED, 0, self.library.language.words().cannot_play);
        }
        if let Some(panel) = &mut self.panel
            && panel.try_wait().is_ok_and(|status| status.is_some())
        {
            self.panel = None;
            self.panel_window = HWND::default();
            self.point_at_the_tray_icon();
        }
    }

    /// Tells the user about a problem: in the panel, or else at the tray icon.
    fn report(&self, message: u32, detail: isize, text: &str) {
        if self.panel_window.is_invalid() {
            self.tray.say(app::NAME, text);
        } else {
            post(self.panel_window, message, 0, detail);
        }
    }

    /// The first time the window goes away, people may wonder where it went.
    fn point_at_the_tray_icon(&mut self) {
        if self.library.active.is_some() && !self.library.knows_tray_icon {
            let words = self.library.language.words();
            self.tray.say(words.still_here_title, words.still_here);
            self.library.knows_tray_icon = true;
            self.library.save();
        }
    }

    fn look_soon(&mut self) {
        self.next_look = self.next_look.min(self.last_look + SHORTEST_PAUSE);
    }

    /// Looks at the screens and gives the player its orders.
    fn look_if_it_is_time(&mut self) {
        let has_changed = self.watcher.has_seen_change();
        if has_changed {
            self.look_soon();
            // Never put off, or a busy desktop would do that for ever.
            self.next_tidy = self.next_tidy.min(Instant::now() + TIDY_AFTER);
        }
        let now = Instant::now();
        if now < self.next_look {
            return;
        }
        self.last_look = now;
        self.next_look = now + if has_changed { PAUSE_AFTER_CHANGE } else { QUIET_PAUSE };

        if self.screens_changed.is_some_and(|since| since.elapsed() >= SCREENS_SETTLE) {
            self.screens_changed = None;
            self.screens = screens::all();
            self.set_the_scene();
        }
        let mood = self.mood();
        self.runner.arrange(self.scene.as_ref(), mood, &self.family);
        self.watcher.follow_front_window();
        self.tray.show();
    }

    /// We are there all day and do next to nothing. What the menu, the window or
    /// a new wallpaper has needed is in the way of others then. Even hearing
    /// about the windows of other programs takes twice the memory that we have
    /// without that.
    fn tidy_if_it_is_time(&mut self) {
        if Instant::now() >= self.next_tidy {
            process::release_unused_memory();
            self.next_tidy = Instant::now() + TIDY_EVERY;
        }
    }

    fn mood(&mut self) -> Mood {
        let Some(scene) = &self.scene else { return Mood::Sleep };
        let view = coverage::look(&scene.screens, &self.screens);
        let situation = Situation {
            visible: view.visible,
            has_full_screen_app: view.has_full_screen_app,
            is_display_on: self.session.is_display_on,
            is_locked: self.session.is_locked,
            is_remote: self.session.is_remote(),
            is_saving_battery: self.session.is_saving_battery,
        };
        let mood = situation.mood();
        if mood != Mood::Sleep {
            self.hidden_since = None;
            return mood;
        }
        let since = *self.hidden_since.get_or_insert_with(Instant::now);
        // Only a player that is already there is worth keeping for a while.
        let waits = self.runner.is_busy() && since.elapsed() < TIME_TO_FALL_ASLEEP;
        if waits { Mood::Freeze } else { Mood::Sleep }
    }

    fn open_panel(&mut self) {
        if let Some(panel) = &self.panel {
            let _ = unsafe { AllowSetForegroundWindow(panel.id()) };
            post(self.panel_window, OPEN_PANEL, 0, 0);
            return;
        }
        match self.family.spawn(&panel::to_arguments(self.window)) {
            Ok(panel) => {
                let _ = unsafe { AllowSetForegroundWindow(panel.id()) };
                self.panel = Some(panel);
            }
            Err(error) => log::line(&format!("cannot open the panel: {error}")),
        }
    }

    fn open_menu(&mut self) {
        let starts = autostart::is_on();
        match tray::ask(self.window, self.library.language.words(), starts) {
            Some(Choice::Open) => self.open_panel(),
            Some(Choice::ToggleStart) => self.start_with_windows(!starts),
            Some(Choice::ToggleLanguage) => {
                let is_arabic = self.library.language.is_arabic();
                self.library.language = if is_arabic { LanguageChoice::English } else { LanguageChoice::Arabic };
                self.on_library_changed();
            }
            Some(Choice::Exit) => self.is_running = false,
            None => {}
        }
    }

    /// The other processes end together with us, see [`Family`].
    fn say_goodbye(&mut self) {
        self.runner.stop();
        self.tray.remove();
        self.workshop.stop();
        sandbox::delete_leftovers();
        log::line("goodbye");
    }
}
