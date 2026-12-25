//! The Media Foundation part: read any video Windows can read, and encode it
//! again the way our player likes it.

use super::scissors::Scissors;
use super::stream;
use super::time::{length_of_a_frame, sane_frame_rate};
use crate::pack::{Codec, Cut, Part};
use crate::picture::Nv12;
use crate::platform::geometry::Size;
use crate::platform::gpu;
use std::collections::VecDeque;
use std::fmt;
use std::fs::File;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use windows::Win32::Foundation::{E_NOTIMPL, E_POINTER};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::*;
use windows::core::{Error, GUID, Interface, Ref, Result, implement};

const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
const EVERYTHING: u32 = MF_SOURCE_READER_ALL_STREAMS.0 as u32;
const THE_FILE: u32 = MF_SOURCE_READER_MEDIASOURCE.0 as u32;

/// Who does the work of decoding, resizing and encoding.
pub enum Worker {
    /// The graphics card, many times faster.
    Gpu(IMFDXGIDeviceManager),
    /// The processor, with the codecs that come with Windows. Slower, but the
    /// same on every computer.
    Cpu,
}

impl fmt::Debug for Worker {
    fn fmt(&self, text: &mut fmt::Formatter) -> fmt::Result {
        text.write_str(if let Self::Gpu(_) = self { "the graphics card" } else { "the processor" })
    }
}

/// Must be called once before anything else in this file.
pub fn start() -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        MFStartup(MF_VERSION, MFSTARTUP_LITE)
    }
}

impl Worker {
    pub fn gpu() -> Result<Self> {
        let adapters = gpu::adapters()?;
        // The last one is the strongest. Converting is short, so speed wins.
        let gpu = adapters.iter().rev().find_map(|adapter| adapter.open().ok()).ok_or_else(Error::empty)?;
        gpu.allow_many_threads()?;
        let (mut token, mut manager) = (0, None);
        unsafe { MFCreateDXGIDeviceManager(&mut token, &mut manager)? };
        let manager = manager.ok_or_else(Error::empty)?;
        unsafe { manager.ResetDevice(&gpu.device, token)? };
        Ok(Self::Gpu(manager))
    }
}

/// The user's video.
pub struct Source {
    reader: IMFSourceReader,
    /// Width and height as a person sees it.
    pub size: Size,
    /// Frames per second as a fraction.
    pub frame_rate: (u32, u32),
    /// In 100 ns, 0 if the file does not say.
    pub duration: i64,
}

impl Source {
    pub fn open(file: File, worker: &Worker) -> Result<Self> {
        unsafe {
            let wishes = attributes(4)?;
            wishes.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
            wishes.SetUINT32(&MF_SOURCE_READER_DISABLE_CAMERA_PLUGINS, 1)?;
            if let Worker::Gpu(manager) = worker {
                wishes.SetUnknown(&MF_SOURCE_READER_D3D_MANAGER, manager)?;
                wishes.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
            }
            let reader = MFCreateSourceReaderFromByteStream(&stream::open(file)?, &wishes)?;
            // The sound is never even read.
            reader.SetStreamSelection(EVERYTHING, false)?;
            reader.SetStreamSelection(VIDEO, true)?;

            let native = reader.GetNativeMediaType(VIDEO, 0)?;
            let size = upright_size(&native).ok_or_else(Error::empty)?;
            let frame_rate = sane_frame_rate(pair(&native, &MF_MT_FRAME_RATE));
            let duration = reader
                .GetPresentationAttribute(THE_FILE, &MF_PD_DURATION)
                .ok()
                .and_then(|value| u64::try_from(&value).ok())
                .unwrap_or(0) as i64;
            Ok(Self { reader, size, frame_rate, duration })
        }
    }

    /// Chooses the size the frames are delivered in and returns their type.
    pub fn deliver(&self, size: Size, frame_rate: (u32, u32)) -> Result<IMFMediaType> {
        unsafe {
            let frames = video_type(&MFVideoFormat_NV12, size, frame_rate)?;
            self.reader.SetCurrentMediaType(VIDEO, None, &frames)?;
            self.leave_gaps_alone()?;
            self.reader.GetCurrentMediaType(VIDEO)
        }
    }

    /// Where two frames are far apart, the video processor of Windows fills the
    /// gap with copies. A single wrong time in a file can be years away, and
    /// then it would never finish and fill the whole disk.
    unsafe fn leave_gaps_alone(&self) -> Result<()> {
        unsafe {
            let reader: IMFSourceReaderEx = self.reader.cast()?;
            for index in 0.. {
                let (mut category, mut transform) = (GUID::default(), None);
                let is_last = reader.GetTransformForStream(VIDEO, index, Some(&mut category), &mut transform).is_err();
                let Some(transform) = transform.filter(|_| !is_last) else { break };
                if category == MFT_CATEGORY_VIDEO_PROCESSOR {
                    transform.GetAttributes()?.SetUINT32(&MF_XVP_DISABLE_FRC, 1)?;
                }
            }
        }
        Ok(())
    }

    /// The next frame and its time, or `None` at the end of the video. `size`
    /// is the one that [`deliver`](Self::deliver) has asked for.
    pub fn next(&self, size: Size) -> Result<Option<(IMFSample, i64)>> {
        const FAILED: u32 = MF_SOURCE_READERF_ERROR.0 as u32;
        const FINISHED: u32 = MF_SOURCE_READERF_ENDOFSTREAM.0 as u32;
        loop {
            let (mut flags, mut time, mut sample) = (0, 0, None);
            unsafe { self.reader.ReadSample(VIDEO, 0, None, Some(&mut flags), Some(&mut time), Some(&mut sample))? };
            if flags & FAILED != 0 {
                return Err(MF_E_INVALID_STREAM_DATA.into());
            }
            if let Some(sample) = sample {
                // The encoder of a graphics card would simply read on.
                let is_whole = unsafe { sample.GetTotalLength()? } as usize >= bytes_of(size);
                return if is_whole { Ok(Some((sample, time))) } else { Err(MF_E_BUFFERTOOSMALL.into()) };
            }
            if flags & FINISHED != 0 {
                return Ok(None);
            }
        }
    }
}

/// One byte of brightness per pixel, and half as much for the color.
pub fn bytes_of(size: Size) -> usize {
    size.width as usize * size.height as usize * 3 / 2
}

/// Turns pictures into H.264 or HEVC and collects the result in memory.
///
/// Media Foundation only ever sees a steady beat. If it knew the real times, it
/// would hold back frames that seem to come too early, some of them for ever.
pub struct Encoder {
    /// Every part of the picture becomes a video of its own.
    streams: Vec<(Part, Stream)>,
    /// `None` if there is nothing to cut.
    scissors: Option<Scissors>,
    beat: i64,
    /// The real time of every picture so far.
    times: Vec<i64>,
}

/// One encoded frame, with its time in 100 ns.
pub type Encoded = (Vec<u8>, i64);

impl Encoder {
    /// `frames` is what [`Source::deliver`] returned.
    pub fn new(
        worker: &Worker,
        (codec, cut): (Codec, Cut),
        frames: &IMFMediaType,
        size: Size,
        frame_rate: (u32, u32),
    ) -> Result<Self> {
        let piece = Size { height: cut.lines(size.height), ..size };
        let (frames, scissors) = match (cut, worker) {
            (Cut::Whole, _) => (frames.clone(), None),
            (Cut::Halves, Worker::Gpu(manager)) => {
                let frames = unsafe { video_type(&MFVideoFormat_NV12, piece, frame_rate)? };
                let scissors = Scissors::new(manager, &frames, piece)?;
                (frames, Some(scissors))
            }
            (Cut::Halves, Worker::Cpu) => return Err(E_NOTIMPL.into()),
        };
        let start = |part| Ok((part, Stream::start(worker, codec, &frames, piece, frame_rate)?));
        let streams = cut.parts(size.height).into_iter().map(start).collect::<Result<_>>()?;
        Ok(Self { streams, scissors, beat: length_of_a_frame(frame_rate), times: Vec::new() })
    }

    pub fn encode(&mut self, picture: &IMFSample, time: i64) -> Result<()> {
        let beat = self.times.len() as i64 * self.beat;
        self.times.push(time);
        for (part, stream) in &self.streams {
            let frame = match &self.scissors {
                Some(scissors) => scissors.cut(picture, part)?,
                None => picture.clone(),
            };
            unsafe {
                frame.SetSampleTime(beat)?;
                frame.SetSampleDuration(self.beat)?;
                stream.writer.WriteSample(0, &frame)?;
            }
        }
        Ok(())
    }

    /// Waits until every picture has been encoded.
    pub fn finish(&self) -> Result<()> {
        self.streams.iter().try_for_each(|(_, stream)| unsafe { stream.writer.Finalize() })
    }

    /// The next picture that is encoded with all of its parts.
    pub fn next_output(&self) -> Option<Vec<Encoded>> {
        let mut outputs: Vec<_> = self.streams.iter().map(|(_, stream)| stream.output()).collect();
        if outputs.iter().any(|output| output.is_empty()) {
            return None;
        }
        let parts = outputs.iter_mut().filter_map(|output| output.pop_front());
        Some(parts.map(|(encoded, time)| (encoded, self.real_time(time))).collect())
    }

    fn real_time(&self, time: i64) -> i64 {
        let number = (time + self.beat / 2) / self.beat;
        self.times.get(number as usize).or(self.times.last()).copied().unwrap_or_default()
    }
}

/// An encoder of Windows, and what it has finished.
struct Stream {
    writer: IMFSinkWriter,
    output: Output,
}

type Output = Arc<Mutex<VecDeque<Encoded>>>;

impl Stream {
    fn start(worker: &Worker, codec: Codec, frames: &IMFMediaType, size: Size, frame_rate: (u32, u32)) -> Result<Self> {
        let (format, profile) = match codec {
            Codec::H264 => (&MFVideoFormat_H264, eAVEncH264VProfile_High.0),
            Codec::Hevc => (&MFVideoFormat_HEVC, eAVEncH265VProfile_Main_420_8.0),
        };
        unsafe {
            let encoded = video_type(format, size, frame_rate)?;
            encoded.SetUINT32(&MF_MT_MPEG2_PROFILE, profile as u32)?;
            encoded.SetUINT32(&MF_MT_AVG_BITRATE, 20_000_000)?;

            let output = Output::default();
            let sink = MFCreateSampleGrabberSinkActivate(&encoded, &collector(&output))?;
            sink.SetUINT32(&MF_SAMPLEGRABBERSINK_IGNORE_CLOCK, 1)?;
            let sink: IMFMediaSink = sink.ActivateObject()?;

            let wishes = attributes(3)?;
            if let Worker::Gpu(manager) = worker {
                wishes.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
                wishes.SetUnknown(&MF_SINK_WRITER_D3D_MANAGER, manager)?;
            }
            let writer = MFCreateSinkWriterFromMediaSink(&sink, &wishes)?;
            writer.SetInputMediaType(0, frames, &encoder_settings(frame_rate)?)?;
            // The processor would need hours for a long video.
            if codec == Codec::Hevc && !is_done_by_the_card(&writer)? {
                return Err(Error::new(MF_E_TOPO_CODEC_NOT_FOUND, "the graphics card has none"));
            }
            writer.BeginWriting()?;
            Ok(Self { writer, output })
        }
    }

    fn output(&self) -> MutexGuard<'_, VecDeque<Encoded>> {
        self.output.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Where the graphics card has no encoder, Windows quietly takes one that uses
/// the processor.
unsafe fn is_done_by_the_card(writer: &IMFSinkWriter) -> Result<bool> {
    let writer: IMFSinkWriterEx = writer.cast()?;
    let mut index = 0;
    loop {
        let (mut category, mut transform) = (GUID::default(), None);
        unsafe { writer.GetTransformForStream(0, index, Some(&mut category), &mut transform)? };
        if let Some(encoder) = transform.filter(|_| category == MFT_CATEGORY_VIDEO_ENCODER) {
            let facts = unsafe { encoder.GetAttributes()? };
            return Ok(unsafe { facts.GetItem(&MFT_ENUM_HARDWARE_URL_Attribute, None) }.is_ok());
        }
        index += 1;
    }
}

/// The settings that make a stream light to play.
fn encoder_settings(frame_rate: (u32, u32)) -> Result<IMFAttributes> {
    /// Of 100. With 92 the files are half as big again, and even in dark smoke the
    /// picture gets closer to the original by only 0.03 of 255 steps.
    const QUALITY: u32 = 78;
    let frames_per_second = frame_rate.0.div_ceil(frame_rate.1);
    let settings = unsafe { attributes(8)? };
    unsafe {
        settings.SetUINT32(&CODECAPI_AVEncCommonRateControlMode, eAVEncCommonRateControlMode_Quality.0 as u32)?;
        settings.SetUINT32(&CODECAPI_AVEncCommonQuality, QUALITY)?;
        settings.SetUINT32(&CODECAPI_AVEncMPVGOPSize, 2 * frames_per_second)?;
        settings.SetUINT32(&CODECAPI_AVEncMPVDefaultBPictureCount, 0)?;
        settings.SetUINT32(&CODECAPI_AVEncVideoMaxNumRefFrame, 1)?;
        settings.SetUINT32(&CODECAPI_AVEncH264CABACEnable, 1)?;
    }
    Ok(settings)
}

/// Progressive HD video with square pixels.
unsafe fn video_type(format: &GUID, size: Size, frame_rate: (u32, u32)) -> Result<IMFMediaType> {
    unsafe {
        let media = MFCreateMediaType()?;
        media.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        media.SetGUID(&MF_MT_SUBTYPE, format)?;
        media.SetUINT64(&MF_MT_FRAME_SIZE, both(size.width, size.height))?;
        media.SetUINT64(&MF_MT_FRAME_RATE, both(frame_rate.0, frame_rate.1))?;
        media.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, both(1, 1))?;
        media.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        media.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
        media.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
        media.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
        media.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
        Ok(media)
    }
}

pub unsafe fn attributes(count: u32) -> Result<IMFAttributes> {
    let mut attributes = None;
    unsafe { MFCreateAttributes(&mut attributes, count)? };
    attributes.ok_or_else(Error::empty)
}

/// Lets `use_them` look at the pixels of a frame, wherever they are stored.
pub fn pixels<T>(frame: &IMFSample, size: Size, use_them: impl FnOnce(&Nv12) -> T) -> Result<T> {
    let height = size.height as usize;
    unsafe {
        let buffer = frame.ConvertToContiguousBuffer()?;
        let (mut data, mut length) = (std::ptr::null_mut(), 0);
        buffer.Lock(&mut data, None, Some(&mut length))?;
        // Brightness takes `height` rows, color half as many.
        let pitch = length as usize / (height + height / 2);
        let bytes = if data.is_null() { &[] } else { std::slice::from_raw_parts(data, length as usize) };
        let result = Nv12::new(bytes, pitch, height, size).map(|frame| use_them(&frame));
        buffer.Unlock()?;
        result.ok_or_else(Error::empty)
    }
}

/// The size of the picture as a person sees it. Phones store portrait videos
/// lying on their side, and old formats have pixels that are not square.
fn upright_size(native: &IMFMediaType) -> Option<Size> {
    /// Pixels up to twice as wide as high do exist, for example on DVDs.
    fn is_sane((width, height): &(u32, u32)) -> bool {
        let (width, height) = (*width as u64, *height as u64);
        width > 0 && height > 0 && width <= height * 4 && height <= width * 4
    }
    let (width, height) = pair(native, &MF_MT_FRAME_SIZE).filter(|(w, h)| *w >= 16 && *h >= 16)?;
    let (pixel_width, pixel_height) = pair(native, &MF_MT_PIXEL_ASPECT_RATIO).filter(is_sane).unwrap_or((1, 1));
    let width = u32::try_from(width as u64 * pixel_width as u64 / pixel_height as u64).ok()?;
    let is_on_its_side = unsafe { native.GetUINT32(&MF_MT_VIDEO_ROTATION) }.is_ok_and(|angle| angle % 180 == 90);
    Some(if is_on_its_side { Size { width: height, height: width } } else { Size { width, height } })
}

/// Media Foundation stores two numbers in one.
fn both(high: u32, low: u32) -> u64 {
    (high as u64) << 32 | low as u64
}

fn pair(media: &IMFMediaType, key: &GUID) -> Option<(u32, u32)> {
    let value = unsafe { media.GetUINT64(key) }.ok()?;
    Some(((value >> 32) as u32, value as u32))
}

/// Receives the encoded frames from Media Foundation.
#[implement(IMFSampleGrabberSinkCallback)]
struct Collector {
    output: Output,
}

fn collector(output: &Output) -> IMFSampleGrabberSinkCallback {
    Collector { output: output.clone() }.into()
}

impl IMFSampleGrabberSinkCallback_Impl for Collector_Impl {
    fn OnSetPresentationClock(&self, _: Ref<IMFPresentationClock>) -> Result<()> {
        Ok(())
    }

    fn OnProcessSample(&self, _: *const GUID, _: u32, time: i64, _: i64, data: *const u8, size: u32) -> Result<()> {
        if data.is_null() {
            return Err(E_POINTER.into());
        }
        // SAFETY: Media Foundation promises `size` readable bytes for this call.
        let encoded = unsafe { std::slice::from_raw_parts(data, size as usize) }.to_vec();
        self.output.lock().unwrap_or_else(PoisonError::into_inner).push_back((encoded, time));
        Ok(())
    }

    fn OnShutdown(&self) -> Result<()> {
        Ok(())
    }
}

impl IMFClockStateSink_Impl for Collector_Impl {
    fn OnClockStart(&self, _: i64, _: i64) -> Result<()> {
        Ok(())
    }

    fn OnClockStop(&self, _: i64) -> Result<()> {
        Ok(())
    }

    fn OnClockPause(&self, _: i64) -> Result<()> {
        Ok(())
    }

    fn OnClockRestart(&self, _: i64) -> Result<()> {
        Ok(())
    }

    fn OnClockSetRate(&self, _: i64, _: f32) -> Result<()> {
        Ok(())
    }
}
