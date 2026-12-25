//! The converter role: makes the light copy of a video, once, and exits.
//!
//! ```text
//! any video -> Source (read, resize) -> Encoder (cut, HEVC or H.264) -> Digester -> .kwp
//! ```
//!
//! This is the only part of the program that looks into files from strangers.
//! So it works in a sandbox (`platform/sandbox.rs`), where it cannot open files,
//! send messages or write into the log. Everything it needs comes from the
//! porter, already open, and everything it has to say goes there.

mod bits;
mod cover;
mod digest;
mod h264;
mod hevc;
pub mod news;
mod scissors;
mod stream;
mod time;
mod transcode;

use crate::pack::{self, Codec, Cut};
use crate::platform::geometry::Size;
use crate::platform::gpu::{self, Adapter, Gpu};
use crate::platform::{log, sandbox};
use cover::CoverPicker;
use digest::{Digester, Trouble};
use std::ffi::OsString;
use std::fs::File;
use std::io::Seek;
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use time::{FrameThinner, Timeline, calm_frame_rate, length_of_a_frame};
use transcode::{Encoder, Source, Worker};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Media::MediaFoundation::*;

/// What the porter hands in. All of the files are open already.
pub struct Task {
    pub video: File,
    pub pack: File,
    pub cover: File,
    /// Where the [`news`] go.
    pub news: File,
    pub screens: Vec<Size>,
}

impl Task {
    pub fn handles(&self) -> [HANDLE; 4] {
        [&self.video, &self.pack, &self.cover, &self.news].map(|file| HANDLE(file.as_raw_handle()))
    }

    /// The handles have the same numbers in the process that inherits them.
    pub fn to_arguments(&self) -> String {
        let handles = self.handles().map(|handle| (handle.0 as usize).to_string());
        let screens = self.screens.iter().map(|screen| format!("{}x{}", screen.width, screen.height));
        handles.into_iter().chain(screens).collect::<Vec<_>>().join(" ")
    }

    pub fn from_arguments(arguments: &[OsString]) -> Option<Self> {
        let (handles, screens) = arguments.split_at_checked(4)?;
        let mut files = handles.iter().map(|handle| {
            let handle: usize = handle.to_str()?.parse().ok()?;
            // SAFETY: the porter has opened them for us, and nobody else in
            // this process knows about them.
            Some(unsafe { File::from_raw_handle(handle as *mut _) })
        });
        let mut next = || files.next().flatten();
        let size = |text: &OsString| {
            let (width, height) = text.to_str()?.split_once('x')?;
            Some(Size { width: width.parse().ok()?, height: height.parse().ok()? })
        };
        Some(Self {
            video: next()?,
            pack: next()?,
            cover: next()?,
            news: next()?,
            screens: screens.iter().map(size).collect::<Option<_>>()?,
        })
    }
}

/// Why a video did not become a wallpaper. The number is the exit code of the
/// converter, and of the porter after it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Failure {
    NotAVideo = 11,
    /// Windows knows the file, but not how its pictures are packed.
    MissingCodec = 12,
    Damaged = 13,
    DiskFull = 14,
    /// Neither the graphics card nor Windows could encode it.
    NoEncoder = 15,
    /// Without one we do not even look at the video.
    NoSandbox = 16,
}

impl Failure {
    /// `None` means everything went well.
    pub fn from_exit_code(code: u32) -> Option<Self> {
        match code {
            0 => None,
            11 => Some(Self::NotAVideo),
            12 => Some(Self::MissingCodec),
            14 => Some(Self::DiskFull),
            15 => Some(Self::NoEncoder),
            16 => Some(Self::NoSandbox),
            _ => Some(Self::Damaged),
        }
    }
}

pub fn run(task: Task) -> Result<(), Failure> {
    let Task { video, pack, cover, news, screens } = task;
    news::start(news);
    if !sandbox::is_inside() {
        log::line("refuses to work outside of the sandbox");
        return Err(Failure::NoSandbox);
    }
    if let Err(error) = transcode::start() {
        log::line(&format!("Media Foundation did not start: {error}"));
        return Err(Failure::NoEncoder);
    }
    // This only reads what the file says about itself. Nothing is decoded yet.
    let source = open(&video, &Worker::Cpu)?;
    let size = fitting_size(source.size, &screens);
    let is_little = is_little_work(size, calm_frame_rate(source.frame_rate));
    drop(source);

    // The lightest copy first. If anything at all goes wrong, once more in a
    // way that asks less of the graphics card, and at last without it: slower,
    // but that works everywhere.
    let gpu = Worker::gpu().ok();
    let kinds = if is_little || !hevc_is_lighter() { &KINDS[2..] } else { &KINDS };
    let with_gpu = gpu.iter().flat_map(|gpu| kinds.iter().map(move |kind| (gpu, *kind)));
    let mut result = Err(Failure::NoEncoder);
    for (worker, kind) in with_gpu.chain([(&Worker::Cpu, KINDS[2])]) {
        result = convert(worker, kind, (&video, &pack, &cover), size);
        match result {
            Ok(()) | Err(Failure::DiskFull) => break,
            Err(failure) => log::line(&format!("{kind:?} on {worker:?} did not work: {failure:?}")),
        }
    }
    result
}

/// All kinds of light copies. HEVC in halves needs a fifth less of the memory of
/// the graphics card than in one piece.
const KINDS: [(Codec, Cut); 3] = [(Codec::Hevc, Cut::Halves), (Codec::Hevc, Cut::Whole), (Codec::H264, Cut::Whole)];

/// True for a video that keeps an NVIDIA card busy for less than a tenth of its
/// time, even in H.264. HEVC would save a quarter of that, but even in halves it
/// takes a quarter more of the memory of the card.
fn is_little_work(size: Size, (frames, seconds): (u32, u32)) -> bool {
    /// What the screen of a laptop needs with 60 frames per second.
    const LITTLE: u64 = 1920 * 1200 * 60;
    size.width as u64 * size.height as u64 * frames as u64 <= LITTLE * seconds as u64
}

/// True if the graphics cards that will play the wallpaper have less to do with
/// HEVC. Those are the ones that the screens are plugged into, and they need not
/// be the one that encodes.
fn hevc_is_lighter() -> bool {
    let adapters = gpu::adapters().unwrap_or_default();
    let mut players = adapters.iter().filter(|adapter| !adapter.screens.is_empty()).peekable();
    players.peek().is_some() && players.all(likes_hevc)
}

/// An NVIDIA card needs less time for it, from 2018 on little more than half.
/// An Intel chip gains next to nothing for 10 MB more. AMD is not measured yet.
fn likes_hevc(adapter: &Adapter) -> bool {
    // Some older cards only pretend: they decode HEVC with the part that games
    // need. The ones that also know 10 bits per color have a real block for it.
    let has_block_for_it = |gpu: Gpu| {
        gpu.has_profile(D3D11_DECODER_PROFILE_HEVC_VLD_MAIN10)
            && gpu.video_decoder(D3D11_DECODER_PROFILE_HEVC_VLD_MAIN, pack::LARGEST).is_ok()
    };
    adapter.is_nvidia && adapter.open().is_ok_and(has_block_for_it)
}

fn open(video: &File, worker: &Worker) -> Result<Source, Failure> {
    let video = video.try_clone().map_err(|error| failure_of(error.into()))?;
    Source::open(video, worker).map_err(|error| cannot_read(&error))
}

/// Makes a light copy with this many pixels.
fn convert(
    worker: &Worker,
    kind: (Codec, Cut),
    (video, pack, cover): (&File, &File, &File),
    size: Size,
) -> Result<(), Failure> {
    let disk = |error: std::io::Error| failure_of(error.into());
    let mut pack = pack.try_clone().map_err(disk)?;
    // There may be half a pack from an earlier attempt.
    pack.set_len(0).and_then(|()| pack.rewind()).map_err(disk)?;

    let source = open(video, worker)?;
    let frame_rate = calm_frame_rate(source.frame_rate);
    let frames = source.deliver(size, source.frame_rate).map_err(|error| cannot_read(&error))?;
    let mut encoder = Encoder::new(worker, kind, &frames, size, frame_rate).map_err(|error| {
        log::line(&format!("no encoder for {size:?}: {error}"));
        Failure::NoEncoder
    })?;
    let mut digester = Digester::new(pack, kind, size, source.size);
    let mut digest_finished_pictures = |encoder: &Encoder| {
        let mut finished = std::iter::from_fn(|| encoder.next_output());
        finished.try_for_each(|parts| digester.picture(&parts)).map_err(failure_of)
    };

    let frame_length = length_of_a_frame(source.frame_rate);
    let mut cover = CoverPicker::new(cover);
    let mut timeline = Timeline::new(frame_length);
    let mut thinner = FrameThinner::default();
    let mut progress = Progress { duration: source.duration, percent: -1 };
    let mut end = 0;
    while let Some((frame, time)) = source.next(size).map_err(|error| damaged(&error))? {
        let time = timeline.place(time);
        end = time + frame_length;
        progress.report(time);
        if thinner.keeps(time) {
            cover.look(&frame, size, time);
            encoder.encode(&frame, time).map_err(|error| damaged(&error))?;
            digest_finished_pictures(&encoder)?;
        }
    }
    encoder.finish().map_err(|error| damaged(&error))?;
    digest_finished_pictures(&encoder)?;
    let header = digester.finish(end).map_err(failure_of)?;
    log::line(&format!("ready: {header:?}"));
    Ok(())
}

/// Tells how far we are, but only when the number changes.
struct Progress {
    duration: i64,
    percent: i64,
}

impl Progress {
    fn report(&mut self, time: i64) {
        let percent = time.saturating_mul(100).checked_div(self.duration).unwrap_or(0).clamp(0, 99);
        if percent != self.percent {
            self.percent = percent;
            news::tell(&percent.to_string());
        }
    }
}

/// The size of the light copy: big enough to fill every screen, but never
/// bigger than the video itself. Extra pixels would only cost memory.
fn fitting_size(video: Size, screens: &[Size]) -> Size {
    let (width, height) = (video.width as f64, video.height as f64);
    let needed = screens
        .iter()
        .map(|screen| (screen.width as f64 / width).max(screen.height as f64 / height))
        .fold(0.0, f64::max);
    let allowed = (pack::LARGEST.width as f64 / width).min(pack::LARGEST.height as f64 / height).min(1.0);
    let scale = if needed > 0.0 { needed.min(allowed) } else { allowed };
    let even = |length: f64| ((length * scale / 2.0).round() as u32 * 2).max(2);
    Size { width: even(width), height: even(height) }
}

fn cannot_read(error: &windows::core::Error) -> Failure {
    log::line(&format!("cannot read the video: {error}"));
    match error.code() {
        MF_E_TOPO_CODEC_NOT_FOUND | MF_E_INVALIDMEDIATYPE | MF_E_UNSUPPORTED_FORMAT => Failure::MissingCodec,
        _ => Failure::NotAVideo,
    }
}

fn damaged(error: &windows::core::Error) -> Failure {
    log::line(&format!("stopped in the middle of the video: {error}"));
    Failure::Damaged
}

fn failure_of(trouble: Trouble) -> Failure {
    log::line(&format!("cannot write the pack: {trouble}"));
    match trouble {
        Trouble::Refused(_) => Failure::NoEncoder,
        Trouble::Disk(_) => Failure::DiskFull,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn size(width: u32, height: u32) -> Size {
        Size { width, height }
    }

    #[test]
    fn a_big_video_shrinks_to_the_biggest_screen() {
        assert_eq!(fitting_size(size(3840, 2160), &[size(1920, 1080), size(2560, 1440)]), size(2560, 1440));
    }

    #[test]
    fn a_small_video_is_never_enlarged() {
        assert_eq!(fitting_size(size(1280, 720), &[size(2560, 1440)]), size(1280, 720));
    }

    #[test]
    fn a_portrait_screen_needs_the_full_height() {
        assert_eq!(fitting_size(size(3840, 2160), &[size(1080, 1920)]), size(3414, 1920));
    }

    #[test]
    fn huge_videos_fit_the_video_block() {
        assert_eq!(fitting_size(size(7680, 4320), &[size(7680, 4320)]), size(4096, 2304));
    }

    #[test]
    fn strange_shapes_still_have_a_size() {
        assert_eq!(fitting_size(size(16, 4_000_000), &[size(2560, 1440)]), size(2, 2304));
        assert_eq!(fitting_size(size(u32::MAX, u32::MAX), &[]), size(2304, 2304));
    }

    #[test]
    fn only_a_lot_of_work_is_worth_the_memory_for_hevc() {
        let is_little = |width, height, frames: u32| is_little_work(size(width, height), (frames * 1000, 1001));
        assert!(is_little(1920, 1080, 60) && is_little(1920, 1200, 60));
        assert!(is_little(2560, 1440, 30) && !is_little(2560, 1440, 60));
        assert!(!is_little(3840, 2160, 24));
        assert!(is_little(4096, 144, 60), "and the video block plays nothing smaller than this in HEVC");
        assert!(!is_little_work(size(4096, 2304), (u32::MAX, 1)), "no number is too big");
    }

    #[test]
    fn a_task_survives_the_command_line() {
        let open = || File::open(std::env::current_exe().unwrap()).unwrap();
        let screens = vec![size(2560, 1440), size(1080, 1920)];
        let task = Task { video: open(), pack: open(), cover: open(), news: open(), screens };
        let arguments: Vec<OsString> = task.to_arguments().split(' ').map(OsString::from).collect();
        assert_eq!(arguments[4..], ["2560x1440", "1080x1920"]);
        let copy = std::mem::ManuallyDrop::new(Task::from_arguments(&arguments).unwrap());
        assert_eq!((copy.handles(), &copy.screens), (task.handles(), &task.screens));
        assert!(Task::from_arguments(&arguments[..3]).is_none());
    }

    #[test]
    fn every_failure_survives_as_an_exit_code() {
        use Failure::*;
        for failure in [NotAVideo, MissingCodec, Damaged, DiskFull, NoEncoder, NoSandbox] {
            assert_eq!(Failure::from_exit_code(failure as u32), Some(failure));
        }
        assert_eq!(Failure::from_exit_code(0), None);
        assert_eq!(Failure::from_exit_code(0xC000_0005), Some(Damaged), "it crashed");
    }
}
