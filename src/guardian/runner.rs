//! Runs the player process: starts it, freezes it, puts it to sleep, replaces
//! it without a gap, and helps it up when it falls.

use super::mood::Mood;
use crate::messages::*;
use crate::platform::geometry::Rect;
use crate::platform::log;
use crate::platform::process::Family;
use crate::platform::screens::Screen;
use crate::platform::window;
use crate::player::Show;
use std::ffi::OsString;
use std::process::Child;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::WM_CLOSE;

/// What should be on the screens. A player only ever knows one scene. If
/// anything in here changes, a new player takes over.
#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub wallpaper: u32,
    pub screens: Vec<Screen>,
    /// The rectangle around all screens, also those without a wallpaper.
    pub desktop: Rect,
}

struct Player {
    process: Child,
    /// Known as soon as the player listens.
    window: Option<HWND>,
    scene: Scene,
    started: Instant,
    is_showing: bool,
    /// The last thing it was told, and when.
    mood: Mood,
    told: Instant,
}

impl Player {
    fn tell(&mut self, mood: Mood) {
        self.mood = mood;
        self.told = Instant::now();
        let order = match mood {
            Mood::Play => PLAYER_PLAY,
            Mood::Freeze => PLAYER_PAUSE,
            Mood::Sleep => PLAYER_SLEEP,
        };
        post(self.window.unwrap_or_default(), order, 0, 0);
    }

    fn dismiss(mut self) {
        match self.window {
            Some(window) => post(window, WM_CLOSE, 0, 0),
            None => _ = self.process.kill(),
        }
    }

    fn is_window(&self, window: HWND) -> bool {
        self.window == Some(window)
    }

    fn has_ended(&mut self) -> bool {
        self.process.try_wait().is_ok_and(|status| status.is_some())
    }

    /// Something hangs, most likely the driver of the graphics card.
    fn is_stuck(&self) -> bool {
        let does_not_start = !self.is_showing && self.started.elapsed() > Duration::from_secs(30);
        let does_not_leave = self.mood == Mood::Sleep && self.told.elapsed() > Duration::from_secs(5);
        does_not_start || does_not_leave
    }
}

pub struct Runner {
    guardian: HWND,
    player: Option<Player>,
    /// The last wallpaper stays on the screens until the new one is visible.
    predecessor: Option<Player>,
    /// Which wallpaper went to sleep, and where it continues.
    bookmark: Option<(u32, u64)>,
    /// How often the player has fallen in a row, and when it may try again.
    falls: u32,
    rests_until: Option<Instant>,
}

/// After this many falls in a row the player gets careful.
const ENOUGH_FALLS: u32 = 2;
/// After this many falls in a row the computer obviously cannot do it.
const MOST_FALLS: u32 = 5;
/// A player that ran this long was fine. Its fall is a new story.
const GOOD_RUN: Duration = Duration::from_secs(60);

impl Runner {
    pub fn new(guardian: HWND) -> Self {
        Self { guardian, player: None, predecessor: None, bookmark: None, falls: 0, rests_until: None }
    }

    /// Brings the player into the wanted state, step by step. Safe to call at
    /// any time and as often as you like.
    pub fn arrange(&mut self, scene: Option<&Scene>, mood: Mood, family: &Family) {
        let Some(scene) = scene else {
            self.stop();
            self.bookmark = None;
            return;
        };
        if !self.player.as_ref().is_some_and(|player| player.scene == *scene) {
            if mood == Mood::Sleep {
                // Nobody would see the change. Start when somebody looks.
                self.stop();
            } else if self.may_start() {
                self.start(scene, family);
            }
            return;
        }
        if let Some(player) = &mut self.player {
            // A sleeping player is already on its way out, and a new one has
            // to show its first picture before anything else.
            if player.is_showing && player.mood != mood && player.mood != Mood::Sleep {
                player.tell(mood);
            }
        }
    }

    fn start(&mut self, scene: &Scene, family: &Family) {
        // Good for one wake-up. If a playing wallpaper is replaced later, an
        // old position and its still would only confuse.
        let position = match self.bookmark.take() {
            Some((wallpaper, position)) if wallpaper == scene.wallpaper => position,
            _ => 0,
        };
        let show = Show {
            guardian: self.guardian,
            wallpaper: scene.wallpaper,
            position,
            is_careful: self.falls >= ENOUGH_FALLS,
            screens: scene.screens.iter().map(|screen| screen.id.clone()).collect(),
        };
        let mut arguments = vec![OsString::from("--play")];
        arguments.extend(show.to_arguments());
        match family.spawn(&arguments) {
            Ok(process) => {
                let player = Player {
                    process,
                    window: None,
                    scene: scene.clone(),
                    started: Instant::now(),
                    is_showing: false,
                    mood: Mood::Play,
                    told: Instant::now(),
                };
                if let Some(last) = self.player.replace(player) {
                    // If it never got to show anything, the one before it is
                    // still what the user sees.
                    if last.is_showing { self.retire(last) } else { last.dismiss() }
                }
            }
            Err(error) => {
                log::line(&format!("cannot start the player: {error}"));
                self.note_fall();
            }
        }
    }

    fn retire(&mut self, player: Player) {
        if let Some(older) = self.predecessor.replace(player) {
            older.dismiss();
        }
    }

    /// Takes the wallpaper off the screens at once.
    pub fn stop(&mut self) {
        self.player.take().into_iter().chain(self.predecessor.take()).for_each(Player::dismiss);
    }

    /// Starts the same wallpaper again, for example because the screens have
    /// moved. The old one stays until the new one is visible.
    pub fn start_over(&mut self) {
        self.forgive();
        if let Some(player) = self.player.take() {
            if player.is_showing { self.retire(player) } else { player.dismiss() }
        }
    }

    /// Something has changed, so earlier falls no longer count.
    pub fn forgive(&mut self) {
        self.falls = 0;
        self.rests_until = None;
    }

    pub fn processes(&self) -> impl Iterator<Item = &Child> {
        self.player.iter().chain(&self.predecessor).map(|player| &player.process)
    }

    pub fn is_busy(&self) -> bool {
        self.player.is_some() || self.predecessor.is_some()
    }

    pub fn on_opened(&mut self, window: HWND) {
        if let Some(player) = &mut self.player
            && player.process.id() == window::owner_of(window)
        {
            player.window = Some(window);
        }
    }

    pub fn on_showing(&mut self, window: HWND) {
        if let Some(player) = &mut self.player
            && player.is_window(window)
        {
            player.is_showing = true;
            if let Some(predecessor) = self.predecessor.take() {
                predecessor.dismiss();
            }
        }
    }

    pub fn on_asleep(&mut self, window: HWND, position: u64) {
        if let Some(player) = &self.player
            && player.is_window(window)
        {
            self.bookmark = Some((player.scene.wallpaper, position));
        }
    }

    /// Notices players that have ended, and ends those that hang. Returns false
    /// when the player has fallen so often that trying again makes no sense.
    pub fn check_processes(&mut self) -> bool {
        self.predecessor.take_if(Player::has_ended);
        if let Some(player) = &mut self.player
            && player.is_stuck()
        {
            log::line("the player does not answer any more");
            let _ = player.process.kill();
        }
        let Some(mut player) = self.player.take_if(Player::has_ended) else { return true };
        if player.mood == Mood::Sleep {
            return true;
        }
        let (run, status) = (player.started.elapsed(), player.process.try_wait().ok().flatten());
        log::line(&format!("the player ended by itself after {run:.1?}: {status:?}"));
        if run > GOOD_RUN {
            self.forgive();
        }
        self.note_fall();
        self.falls < MOST_FALLS
    }

    fn note_fall(&mut self) {
        self.falls += 1;
        self.rests_until = Some(Instant::now() + Duration::from_secs(1 << self.falls));
    }

    fn may_start(&self) -> bool {
        self.falls < MOST_FALLS && self.rests_until.is_none_or(|until| Instant::now() >= until)
    }
}
