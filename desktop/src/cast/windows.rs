//! Windows recording: GDI reads the screen, WASAPI the sound, and Media
//! Foundation encodes both. One thread owns all of it.
use super::{
    mixer::{Mixer, RATE},
    Area, Sound, Target,
};
use crate::native;
use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{channel, Sender},
        Arc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows::{
    core::{Result, HSTRING},
    Win32::{
        Foundation::ERROR_NOT_FOUND,
        Media::{Audio::*, MediaFoundation::*},
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
        },
    },
};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::*,
    System::{LibraryLoader::LoadLibraryW, Performance::*},
    UI::WindowsAndMessaging::*,
};

/// Media Foundation counts in units of 100 ns.
const SECOND: i64 = 10_000_000;
const FRAMES: u32 = 30;
/// The largest picture that every H.264 encoder of Windows accepts.
const LARGEST: (u32, u32) = (4096, 2304);
/// A press that moves no further than this is a click.
const SLIP: i32 = 4;
/// Sound may arrive this late.
const DELAY: i64 = SECOND / 5;

pub fn ready() -> std::result::Result<(), String> {
    // Delay-loaded, because Windows N lacks them.
    let present = [
        windows_sys::w!("mfplat.dll"),
        windows_sys::w!("mfreadwrite.dll"),
    ]
    .into_iter()
    .all(|name| !unsafe { LoadLibraryW(name) }.is_null());
    present
        .then_some(())
        .ok_or_else(|| "录屏需要 Windows 的「媒体功能包」，请在系统的可选功能中安装".into())
}

/// Dragging selects an area. A click selects the monitor under the pointer.
pub fn select() -> std::result::Result<Option<Target>, String> {
    let Some((x, y, width, height)) = native::region()? else {
        return Ok(None);
    };
    let middle = POINT {
        x: x + width / 2,
        y: y + height / 2,
    };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` announces its size and outlives the call.
    if unsafe {
        GetMonitorInfoW(
            MonitorFromPoint(middle, MONITOR_DEFAULTTONEAREST),
            &mut info,
        )
    } == 0
    {
        return Err("无法读取显示器".into());
    }
    let RECT {
        left,
        top,
        right,
        bottom,
    } = info.rcMonitor;
    let screen = Area {
        x: left,
        y: top,
        width: (right - left) as u32,
        height: (bottom - top) as u32,
    };
    let area = if width <= SLIP && height <= SLIP {
        screen
    } else {
        Area {
            x,
            y,
            width: width as u32,
            height: height as u32,
        }
    };
    Ok(Some(Target { area, screen }))
}

pub fn reveal(path: &Path) -> std::result::Result<(), String> {
    use std::os::windows::process::CommandExt;
    // Explorer parses this itself and expects the quotes only around the path.
    std::process::Command::new("explorer.exe")
        .raw_arg(format!("/select,\"{}\"", path.display()))
        .spawn()
        .map(drop)
        .map_err(|_| "无法打开文件夹".into())
}

pub struct Recorder {
    stop: Arc<AtomicBool>,
    thread: JoinHandle<std::result::Result<(), String>>,
}

impl Recorder {
    pub fn start(target: &Target, sound: Sound, path: &Path) -> std::result::Result<Self, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let (ready, started) = channel();
        let (area, path, asked) = (target.area, path.to_owned(), stop.clone());
        let thread = thread::spawn(move || record(area, sound, &path, &asked, ready));
        // The sender is dropped without a message if the recording cannot start.
        if started.recv().is_err() {
            return Err(thread
                .join()
                .ok()
                .and_then(std::result::Result::err)
                .unwrap_or_else(|| "录屏意外中断".into()));
        }
        Ok(Self { stop, thread })
    }

    pub fn running(&mut self) -> bool {
        !self.thread.is_finished()
    }

    pub fn finish(self) -> std::result::Result<(), String> {
        self.stop.store(true, Ordering::Relaxed);
        self.thread
            .join()
            .unwrap_or_else(|_| Err("录屏意外中断".into()))
    }
}

fn record(
    area: Area,
    sound: Sound,
    path: &Path,
    stop: &AtomicBool,
    ready: Sender<()>,
) -> std::result::Result<(), String> {
    // SAFETY: both are balanced below, after everything they own is dropped.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED)
            .ok()
            .map_err(failed("无法准备录屏"))?;
        MFStartup(MF_VERSION, MFSTARTUP_FULL).map_err(failed("无法启动系统编码器"))?;
    }
    let result = (|| {
        let clock = Clock::new();
        let mut sources = Vec::new();
        for (on, flow) in [(sound.system, eRender), (sound.microphone, eCapture)] {
            if on {
                sources.push(Source::open(flow).map_err(|e| {
                    let message = match (e.code() == ERROR_NOT_FOUND.to_hresult(), flow == eRender)
                    {
                        (true, true) => {
                            return "没有找到播放声音的设备。请接上耳机或扬声器，或在设置中关闭录屏的系统声音。"
                                .into()
                        }
                        (true, false) => {
                            return "没有找到麦克风。请接上麦克风，或在设置中关闭录屏的麦克风。".into()
                        }
                        (false, true) => "无法录制系统声音",
                        (false, false) => "无法使用麦克风，请检查隐私设置中的麦克风权限",
                    };
                    failed(message)(e)
                })?);
            }
        }
        let mut screen = Screen::new(area).ok_or("无法读取屏幕")?;
        let writer = Writer::new(path, screen.size, !sources.is_empty())
            .map_err(failed("无法启动系统编码器"))?;
        let _outline = Outline::new(area);
        let _ = ready.send(());
        let recorded = follow(&mut screen, &sources, &writer, &clock, stop);
        // The file is closed even after an error, so what was recorded can be played.
        let closed = writer.close().map_err(failed("无法保存录屏"));
        recorded.and(closed)
    })();
    unsafe {
        let _ = MFShutdown();
        CoUninitialize();
    }
    result
}

fn failed(what: &'static str) -> impl Fn(windows::core::Error) -> String {
    move |e| format!("{what}：{e}")
}

/// Records until `stop` is set.
fn follow(
    screen: &mut Screen,
    sources: &[Source],
    writer: &Writer,
    clock: &Clock,
    stop: &AtomicBool,
) -> std::result::Result<(), String> {
    let interval = Duration::from_secs(1) / FRAMES;
    let mut mixer = Mixer::new(sources.len());
    let mut written = 0;
    let start = clock.now();
    let started = Instant::now();
    for frame in 0u32.. {
        let due = interval * frame;
        thread::sleep(due.saturating_sub(started.elapsed()));
        // After a delay, wait for the next frame instead of catching up.
        if started.elapsed() > due + interval {
            continue;
        }
        let last = stop.load(Ordering::Relaxed);
        let now = clock.now() - start;
        screen.read();
        writer
            .picture(screen, now)
            .map_err(failed("录屏写入失败，请检查磁盘空间"))?;
        for (track, source) in sources.iter().enumerate() {
            source
                .drain(&mut mixer, track, start)
                .map_err(failed("声音设备已断开，录屏已停止"))?;
        }
        if !sources.is_empty() {
            let until = if last { now } else { now - DELAY };
            let samples = mixer.pull(until.max(0) * i64::from(RATE) / SECOND);
            if !samples.is_empty() {
                writer
                    .sound(&samples, written)
                    .map_err(failed("录屏写入失败，请检查磁盘空间"))?;
                written += samples.len() as i64;
            }
        }
        if last {
            break;
        }
    }
    Ok(())
}

/// The performance counter, which WASAPI also stamps its packets with.
struct Clock(i64);

impl Clock {
    fn new() -> Self {
        let mut frequency = 0;
        unsafe { QueryPerformanceFrequency(&mut frequency) };
        Self(frequency.max(1))
    }

    fn now(&self) -> i64 {
        let mut ticks = 0;
        unsafe { QueryPerformanceCounter(&mut ticks) };
        (i128::from(ticks) * i128::from(SECOND) / i128::from(self.0)) as i64
    }
}

/// A playback device that is listened to, or a microphone.
struct Source {
    client: IAudioClient,
    capture: IAudioCaptureClient,
}

impl Source {
    fn open(flow: EDataFlow) -> Result<Self> {
        const FLOAT: u16 = 3;
        let format = WAVEFORMATEX {
            wFormatTag: FLOAT,
            nChannels: 2,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * 8,
            nBlockAlign: 8,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        let listen = if flow == eRender {
            AUDCLNT_STREAMFLAGS_LOOPBACK
        } else {
            0
        };
        unsafe {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = devices.GetDefaultAudioEndpoint(flow, eConsole)?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                listen
                    | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                    | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                2 * SECOND,
                0,
                &format,
                None,
            )?;
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Self { client, capture })
        }
    }

    fn drain(&self, mixer: &mut Mixer, track: usize, start: i64) -> Result<()> {
        unsafe {
            while self.capture.GetNextPacketSize()? > 0 {
                let (mut data, mut count, mut flags, mut time) = (std::ptr::null_mut(), 0, 0, 0u64);
                self.capture
                    .GetBuffer(&mut data, &mut count, &mut flags, None, Some(&mut time))?;
                let has = |flag: _AUDCLNT_BUFFERFLAGS| flags & flag.0 as u32 != 0;
                let at = if has(AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR) {
                    None
                } else {
                    Some((time as i64 - start) * i64::from(RATE) / SECOND)
                };
                if has(AUDCLNT_BUFFERFLAGS_SILENT) || data.is_null() {
                    mixer.push(track, at, std::iter::repeat_n([0.; 2], count as usize));
                } else {
                    // The format above is two 32-bit floats per frame.
                    let frames =
                        std::slice::from_raw_parts(data.cast::<[f32; 2]>(), count as usize);
                    mixer.push(track, at, frames.iter().copied());
                }
                self.capture.ReleaseBuffer(count)?;
            }
        }
        Ok(())
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        let _ = unsafe { self.client.Stop() };
    }
}

/// Copies the recorded area, with the pointer, into memory.
struct Screen {
    area: Area,
    size: (u32, u32),
    source: HDC,
    copy: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    pixels: *mut u8,
}

impl Screen {
    fn new(area: Area) -> Option<Self> {
        let scale = (f64::from(LARGEST.0) / f64::from(area.width))
            .min(f64::from(LARGEST.1) / f64::from(area.height))
            .min(1.);
        // Encoders need even sizes.
        let even = |length: u32| ((f64::from(length) * scale) as u32).max(2) & !1;
        let size = (even(area.width), even(area.height));
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = size.0 as i32;
        // Rows from top to bottom.
        info.bmiHeader.biHeight = -(size.1 as i32);
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        unsafe {
            let source = GetDC(std::ptr::null_mut());
            let copy = CreateCompatibleDC(source);
            let mut pixels = std::ptr::null_mut();
            let bitmap = CreateDIBSection(
                copy,
                &info,
                DIB_RGB_COLORS,
                &mut pixels,
                std::ptr::null_mut(),
                0,
            );
            let screen = Self {
                area,
                size,
                source,
                copy,
                bitmap,
                previous: SelectObject(copy, bitmap),
                pixels: pixels.cast(),
            };
            SetStretchBltMode(copy, HALFTONE);
            (!source.is_null() && !copy.is_null() && !screen.pixels.is_null()).then_some(screen)
        }
    }

    fn read(&mut self) {
        let (width, height) = (self.size.0 as i32, self.size.1 as i32);
        let Area { x, y, .. } = self.area;
        let whole = self.area.width - self.size.0 < 2 && self.area.height - self.size.1 < 2;
        let copied = unsafe {
            if whole {
                BitBlt(self.copy, 0, 0, width, height, self.source, x, y, SRCCOPY)
            } else {
                StretchBlt(
                    self.copy,
                    0,
                    0,
                    width,
                    height,
                    self.source,
                    x,
                    y,
                    self.area.width as i32,
                    self.area.height as i32,
                    SRCCOPY,
                )
            }
        };
        // The desktop cannot be read while a password prompt covers it. The
        // previous picture stays until it is back.
        if copied != 0 {
            self.pointer();
        }
        unsafe { GdiFlush() };
    }

    fn pointer(&self) {
        unsafe {
            let mut info = CURSORINFO {
                cbSize: size_of::<CURSORINFO>() as u32,
                ..Default::default()
            };
            if GetCursorInfo(&mut info) == 0 || info.flags != CURSOR_SHOWING {
                return;
            }
            let mut icon = ICONINFO::default();
            if GetIconInfo(info.hCursor, &mut icon) == 0 {
                return;
            }
            for bitmap in [icon.hbmMask, icon.hbmColor] {
                if !bitmap.is_null() {
                    DeleteObject(bitmap);
                }
            }
            let place = |at: i32, origin: i32, full: u32, scaled: u32| {
                (i64::from(at - origin) * i64::from(scaled) / i64::from(full)) as i32
            };
            let Area {
                x,
                y,
                width,
                height,
            } = self.area;
            DrawIconEx(
                self.copy,
                place(info.ptScreenPos.x, x, width, self.size.0) - icon.xHotspot as i32,
                place(info.ptScreenPos.y, y, height, self.size.1) - icon.yHotspot as i32,
                info.hCursor,
                0,
                0,
                0,
                std::ptr::null_mut(),
                DI_NORMAL,
            );
        }
    }

    fn bytes(&self) -> &[u8] {
        // SAFETY: the bitmap has four bytes per pixel and lives as long as `self`.
        unsafe {
            std::slice::from_raw_parts(self.pixels, self.size.0 as usize * self.size.1 as usize * 4)
        }
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.copy, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.copy);
            ReleaseDC(std::ptr::null_mut(), self.source);
        }
    }
}

/// A frame around the area, outside the picture.
struct Outline(HWND);

impl Outline {
    fn new(area: Area) -> Self {
        const LINE: i32 = 2;
        const BLACK: u32 = 4;
        let (width, height) = (area.width as i32, area.height as i32);
        let (outer_width, outer_height) = (width + 2 * LINE, height + 2 * LINE);
        unsafe {
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST
                    | WS_EX_TOOLWINDOW
                    | WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_NOACTIVATE,
                windows_sys::w!("STATIC"),
                std::ptr::null(),
                WS_POPUP | BLACK,
                area.x - LINE,
                area.y - LINE,
                outer_width,
                outer_height,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            );
            if !hwnd.is_null() {
                SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
                let frame = CreateRectRgn(0, 0, outer_width, outer_height);
                let hole = CreateRectRgn(LINE, LINE, LINE + width, LINE + height);
                CombineRgn(frame, frame, hole, RGN_DIFF);
                DeleteObject(hole);
                if SetWindowRgn(hwnd, frame, 0) == 0 {
                    DeleteObject(frame);
                }
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                UpdateWindow(hwnd);
            }
            Self(hwnd)
        }
    }
}

impl Drop for Outline {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { DestroyWindow(self.0) };
        }
    }
}

struct Writer {
    writer: IMFSinkWriter,
    size: (u32, u32),
    picture: u32,
    sound: u32,
}

fn pair(high: u32, low: u32) -> u64 {
    u64::from(high) << 32 | u64::from(low)
}

impl Writer {
    fn new(path: &Path, size: (u32, u32), sound: bool) -> Result<Self> {
        unsafe {
            let mut options = None;
            MFCreateAttributes(&mut options, 1)?;
            if let Some(options) = &options {
                options.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
            }
            let writer = MFCreateSinkWriterFromURL(&HSTRING::from(path), None, options.as_ref())?;

            let video = |format: &windows::core::GUID| -> Result<IMFMediaType> {
                let kind = MFCreateMediaType()?;
                kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                kind.SetGUID(&MF_MT_SUBTYPE, format)?;
                kind.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
                kind.SetUINT64(&MF_MT_FRAME_SIZE, pair(size.0, size.1))?;
                kind.SetUINT64(&MF_MT_FRAME_RATE, pair(FRAMES, 1))?;
                kind.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
                Ok(kind)
            };
            let encoded = video(&MFVideoFormat_H264)?;
            // About 6 Mbit/s for 1080p, enough for sharp text.
            let bits = (u64::from(size.0) * u64::from(size.1) * 3).clamp(1_000_000, 40_000_000);
            encoded.SetUINT32(&MF_MT_AVG_BITRATE, bits as u32)?;
            let picture = writer.AddStream(&encoded)?;
            let raw = video(&MFVideoFormat_RGB32)?;
            // Positive: rows from top to bottom.
            raw.SetUINT32(&MF_MT_DEFAULT_STRIDE, size.0 * 4)?;
            writer.SetInputMediaType(picture, &raw, None)?;

            let mut track = 0;
            if sound {
                let audio = |format: &windows::core::GUID| -> Result<IMFMediaType> {
                    let kind = MFCreateMediaType()?;
                    kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
                    kind.SetGUID(&MF_MT_SUBTYPE, format)?;
                    kind.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                    kind.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE)?;
                    kind.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
                    Ok(kind)
                };
                let encoded = audio(&MFAudioFormat_AAC)?;
                encoded.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 20_000)?;
                track = writer.AddStream(&encoded)?;
                let raw = audio(&MFAudioFormat_PCM)?;
                raw.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
                raw.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, RATE * 4)?;
                writer.SetInputMediaType(track, &raw, None)?;
            }
            writer.BeginWriting()?;
            Ok(Self {
                writer,
                size,
                picture,
                sound: track,
            })
        }
    }

    fn picture(&self, screen: &Screen, time: i64) -> Result<()> {
        debug_assert_eq!(self.size, screen.size);
        self.write(
            self.picture,
            screen.bytes(),
            time,
            SECOND / i64::from(FRAMES),
        )
    }

    /// `position` counts the frames written before.
    fn sound(&self, frames: &[[i16; 2]], position: i64) -> Result<()> {
        let time = |frames: i64| frames * SECOND / i64::from(RATE);
        // SAFETY: two 16-bit samples have no padding.
        let bytes =
            unsafe { std::slice::from_raw_parts(frames.as_ptr().cast(), size_of_val(frames)) };
        let length = time(position + frames.len() as i64) - time(position);
        self.write(self.sound, bytes, time(position), length)
    }

    fn write(&self, stream: u32, bytes: &[u8], time: i64, length: i64) -> Result<()> {
        unsafe {
            let buffer = MFCreateMemoryBuffer(bytes.len() as u32)?;
            let mut data = std::ptr::null_mut();
            buffer.Lock(&mut data, None, None)?;
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), data, bytes.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(bytes.len() as u32)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(time)?;
            sample.SetSampleDuration(length)?;
            self.writer.WriteSample(stream, &sample)
        }
    }

    fn close(self) -> Result<()> {
        unsafe { self.writer.Finalize() }
    }
}
