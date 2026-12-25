//! The player role: shows one wallpaper until it is told to stop.
//!
//! It has two threads. The first owns the window and does nothing but answer
//! its messages: the window is a child of the desktop, and a child that does
//! not answer freezes Explorer. The second reads, decodes and shows frames, and
//! may wait for the disk or the graphics card as long as it has to.

mod clock;
mod color;
mod copies;
mod decoder;
mod desktop;
mod direct;
mod stage;
mod still;

use crate::messages::*;
use crate::pack::{Header, PackReader};
use crate::platform::geometry::Rect;
use crate::platform::gpu::{self, Adapter, Gpu};
use crate::platform::screens::{self, Screen};
use crate::platform::window::{self, Handler, Look};
use crate::platform::{log, paths, process};
use clock::Clock;
use decoder::{Decoder, Layout};
use desktop::Layer;
use stage::Stage;
use std::ffi::OsString;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Error, Result, w};

/// What the guardian asks for.
#[derive(Clone, Debug, PartialEq)]
pub struct Show {
    pub guardian: HWND,
    pub wallpaper: u32,
    /// Where to continue, from an earlier `PLAYER_ASLEEP`. 0 is the beginning.
    pub position: u64,
    /// The players before this one have fallen, so do nothing fancy.
    pub is_careful: bool,
    /// The ids of the screens to cover.
    pub screens: Vec<String>,
}

impl Show {
    pub fn to_arguments(&self) -> Vec<OsString> {
        let guardian = (self.guardian.0 as isize).to_string();
        let care = (self.is_careful as u8).to_string();
        let numbers = [guardian, self.wallpaper.to_string(), self.position.to_string(), care];
        numbers.iter().chain(&self.screens).map(OsString::from).collect()
    }

    pub fn from_arguments(arguments: &[OsString]) -> Option<Self> {
        let [guardian, wallpaper, position, care, screens @ ..] = arguments else { return None };
        let guardian: isize = guardian.to_str()?.parse().ok()?;
        Some(Self {
            guardian: HWND(guardian as *mut _),
            wallpaper: wallpaper.to_str()?.parse().ok()?,
            position: position.to_str()?.parse().ok()?,
            is_careful: care != "0",
            screens: screens.iter().map(|id| id.to_string_lossy().into_owned()).collect(),
        })
    }
}

/// Returns when the wallpaper has been taken down.
pub fn run(show: Show) -> Result<()> {
    process::stay_in_the_background();
    let screens = chosen_screens(&show.screens);
    let areas: Vec<Rect> = screens.iter().map(|screen| desktop::relative_to_desktop(&screen.bounds)).collect();

    let layer = Layer::find()?;
    let remote = Arc::new(Remote::new()?);
    let still = if show.position == 0 { None } else { still::show(&layer, &areas).ok() };
    let window = window::create(
        Look {
            class: w!("WallpaperKanonStage"),
            title: w!("Wallpaper Kanon PC"),
            style: WS_CHILD,
            // No bitmap of its own: DirectComposition draws straight into it.
            ex_style: WS_EX_NOREDIRECTIONBITMAP | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
            bounds: Rect::default(),
            parent: Some(layer.parent),
        },
        StageWindow { remote: remote.clone(), layer: Layer::find()?, still },
    )?;
    layer.place(window)?;
    unsafe { SetTimer(Some(window), CHECK_PLACE, 2000, None) };

    // Before the pictures start, or the guardian could hear about them first.
    post(show.guardian, PLAYER_OPENED, window.0 as usize, 0);

    let guardian = show.guardian.0 as isize;
    let window = window.0 as isize;
    std::thread::spawn(move || {
        // Windows handles may cross threads, Rust just cannot know that.
        let (guardian, window) = (HWND(guardian as *mut _), HWND(window as *mut _));
        let (wallpaper, position, is_careful) = (show.wallpaper, show.position, show.is_careful);
        let show = Performance { guardian, window, wallpaper, position, is_careful, areas };
        if let Err(error) = show.perform(&screens, &remote) {
            log::line(&format!("the wallpaper stopped: {error}"));
        }
        // Whatever the reason, without frames the window has no purpose.
        post(window, WM_CLOSE, 0, 0);
    });
    window::run_message_loop();
    Ok(())
}

/// Keeps the words of the reader for the log. An ordinary `?` loses them.
fn bad_pack(error: std::io::Error) -> Error {
    Error::new(ERROR_INVALID_DATA.into(), error.to_string())
}

/// The wanted screens that are really connected, or else the main one.
fn chosen_screens(ids: &[String]) -> Vec<Screen> {
    let (chosen, others): (Vec<Screen>, Vec<Screen>) = screens::all().into_iter().partition(|s| ids.contains(&s.id));
    if chosen.is_empty() { others.into_iter().filter(|screen| screen.is_primary).collect() } else { chosen }
}

#[derive(Clone, Copy, PartialEq)]
enum Order {
    Play,
    Pause,
    Sleep,
    Stop,
}

/// How the window's thread controls the render thread.
struct Remote {
    order: AtomicU32,
    /// Rings when there is a new order.
    bell: HANDLE,
}

// SAFETY: an event handle may be used from any thread.
unsafe impl Send for Remote {}
unsafe impl Sync for Remote {}

impl Remote {
    fn new() -> Result<Self> {
        let bell = unsafe { CreateEventW(None, false, false, None)? };
        Ok(Self { order: AtomicU32::new(Order::Play as u32), bell })
    }

    fn send(&self, order: Order) {
        self.order.store(order as u32, Ordering::Release);
        let _ = unsafe { SetEvent(self.bell) };
    }

    fn order(&self) -> Order {
        match self.order.load(Ordering::Acquire) {
            0 => Order::Play,
            1 => Order::Pause,
            2 => Order::Sleep,
            _ => Order::Stop,
        }
    }

    fn wait_for_order(&self) {
        unsafe { WaitForSingleObject(self.bell, INFINITE) };
    }
}

const CHECK_PLACE: usize = 1;
/// From the render thread: the wallpaper is visible, the still can go.
const STAGE_IS_LIT: u32 = WM_APP + 100;

struct StageWindow {
    remote: Arc<Remote>,
    layer: Layer,
    still: Option<HWND>,
}

impl Handler for StageWindow {
    fn on_message(&self, window: HWND, message: u32, wparam: WPARAM, _: LPARAM) -> Option<LRESULT> {
        match message {
            PLAYER_PLAY => self.remote.send(Order::Play),
            PLAYER_PAUSE => self.remote.send(Order::Pause),
            PLAYER_SLEEP => self.remote.send(Order::Sleep),
            STAGE_IS_LIT => {
                if let Some(still) = self.still {
                    let _ = unsafe { DestroyWindow(still) };
                }
            }
            WM_TIMER if wparam.0 == CHECK_PLACE => {
                if !self.layer.is_in_place(window) {
                    log::line("Explorer moved the wallpaper, putting it back");
                    let _ = self.layer.place(window);
                }
            }
            // Also arrives when Explorer ends and takes the desktop with it.
            WM_DESTROY => {
                self.remote.send(Order::Stop);
                unsafe { PostQuitMessage(0) };
            }
            _ => return None,
        }
        Some(LRESULT(0))
    }
}

/// The work of the render thread.
struct Performance {
    guardian: HWND,
    window: HWND,
    wallpaper: u32,
    position: u64,
    is_careful: bool,
    areas: Vec<Rect>,
}

impl Performance {
    fn perform(&self, screens: &[Screen], remote: &Remote) -> Result<()> {
        /// The driver touches a little more of its memory all the time, and gives
        /// nothing back by itself. Tidying up takes less than a millisecond. Twice
        /// as often would save a little more, but the processor would feel it.
        const TIDY_EVERY: Duration = Duration::from_secs(1);

        let mut pack = PackReader::open(&paths::pack_file(self.wallpaper)).map_err(bad_pack)?;
        pack.resume_at(self.position).map_err(bad_pack)?;
        let header = *pack.header();
        let (gpu, mut decoder) = open_gpu(screens, &header, self.is_careful)?;
        let stage = Stage::new(&gpu, self.window, &header, &self.areas, &decoder)?;
        let mut clock = Clock::new()?;
        let mut is_lit = false;
        let mut next_tidy = Instant::now() + TIDY_EVERY;
        loop {
            match remote.order() {
                Order::Play => {}
                Order::Pause => {
                    process::release_unused_memory();
                    remote.wait_for_order();
                    clock.restart();
                    continue;
                }
                Order::Sleep => return self.fall_asleep(&mut pack, &gpu, &mut decoder),
                Order::Stop => return Ok(()),
            }
            if !stage.wait_for_canvas(remote.bell)? {
                continue;
            }
            // Later frames are built from this one, so it is always decoded, but
            // not always shown.
            let duration = paint_next(&mut pack, &mut decoder)?;
            if !clock.has_room_for_next() {
                clock.advance(duration);
                continue;
            }
            clock.wait(remote.bell);
            stage.show(&decoder, &mut clock)?;
            clock.advance(duration);

            if !is_lit {
                stage.wait_until_lit(&decoder, remote.bell)?;
                is_lit = true;
                post(self.window, STAGE_IS_LIT, 0, 0);
                post(self.guardian, PLAYER_SHOWING, self.window.0 as usize, 0);
            }
            if Instant::now() >= next_tidy {
                process::release_unused_memory();
                next_tidy = Instant::now() + TIDY_EVERY;
            }
        }
    }

    /// The next player starts with a keyframe. Its picture is kept, so that
    /// waking up looks as if nothing had happened.
    fn fall_asleep(&self, pack: &mut PackReader, gpu: &Gpu, decoder: &mut Decoder) -> Result<()> {
        let header = *pack.header();
        let position = pack.last_keyframe();
        pack.resume_at(position).map_err(bad_pack)?;
        paint_next(pack, decoder)?;
        still::save(gpu, decoder.picture(), &header)?;
        post(self.guardian, PLAYER_ASLEEP, self.window.0 as usize, position as isize);
        Ok(())
    }
}

/// Paints the next picture, all parts of it, and returns how long it stays on
/// the screens.
fn paint_next(pack: &mut PackReader, decoder: &mut Decoder) -> Result<u32> {
    let mut duration = 0;
    for _ in 0..pack.header().cut.count() {
        let (frame, bitstream) = pack.next_frame().map_err(bad_pack)?;
        decoder.decode(&frame, bitstream)?;
        duration = frame.duration;
    }
    Ok(duration)
}

/// Opens a graphics card that can decode this wallpaper.
///
/// First choice is the card a chosen screen is plugged into, because then the
/// pictures never have to travel to another card. If several qualify, the one
/// that needs the least power wins (`adapters` returns them in that order).
fn open_gpu(screens: &[Screen], header: &Header, is_careful: bool) -> Result<(Gpu, Decoder)> {
    let drives_a_screen = |adapter: &Adapter| screens.iter().any(|screen| adapter.screens.contains(&screen.bounds));
    let (first, others): (Vec<_>, Vec<_>) = gpu::adapters()?.into_iter().partition(drives_a_screen);

    let mut last_error = Error::empty();
    for adapter in first.into_iter().chain(others) {
        let decoder = if is_careful { open_carefully(&adapter, header) } else { open(&adapter, screens, header) };
        match decoder {
            Ok((gpu, decoder)) => {
                let way = if decoder.layout() == Layout::Separate { "" } else { ", every picture is copied" };
                log::line(&format!("playing wallpaper on {}{way}", adapter.name));
                return Ok((gpu, decoder));
            }
            Err(error) => {
                log::line(&format!("{} cannot play this: {error}", adapter.name));
                last_error = error;
            }
        }
    }
    Err(last_error)
}

/// The short way to the screens is only for those that are plugged into this
/// card and show every picture.
fn open(adapter: &Adapter, screens: &[Screen], header: &Header) -> Result<(Gpu, Decoder)> {
    let gpu = adapter.open_quietly()?;
    let is_simple = |screen: &Screen| adapter.screens.contains(&screen.bounds) && shows_everything(screen);
    let is_short = screens.iter().all(is_simple) && direct::is_possible(&gpu);
    let decoder = Decoder::new(&gpu, header, if is_short { Layout::Separate } else { Layout::Stacked })?;
    Ok((gpu, decoder))
}

/// Asks for nothing that only some drivers can do.
fn open_carefully(adapter: &Adapter, header: &Header) -> Result<(Gpu, Decoder)> {
    let gpu = adapter.open()?;
    let decoder = Decoder::new(&gpu, header, Layout::Stacked)?;
    Ok((gpu, decoder))
}

/// No pack has more than 60 pictures per second. A screen with 59.94 is one with
/// 59 for Windows.
fn shows_everything(screen: &Screen) -> bool {
    screen.frequency >= 59
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_show_survives_the_command_line() {
        let show = Show {
            guardian: HWND(0x77 as *mut _),
            wallpaper: 3,
            position: 123_456_789_012,
            is_careful: true,
            screens: vec![r"\\?\DISPLAY#ABC1234#5&12345678&0&UID1234#{e6f07b5f}".into()],
        };
        assert_eq!(Show::from_arguments(&show.to_arguments()), Some(show));
        assert_eq!(Show::from_arguments(&["1".into()]), None);
    }
}
