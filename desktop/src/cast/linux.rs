//! X11 recording. FFmpeg reads the screen and encodes.
use super::{Area, Sound, Target};
use std::{
    io::Read,
    os::unix::process::ExitStatusExt as _,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use x11rb::{
    connection::Connection,
    errors::{ConnectionError, ReplyOrIdError},
    protocol::{
        randr::ConnectionExt as _,
        xproto::{
            ConfigureWindowAux, ConnectionExt as _, CreateWindowAux, EventMask, GrabMode,
            GrabStatus, StackMode, WindowClass,
        },
        Event,
    },
    rust_connection::RustConnection,
};

const FFMPEG: &str = "/usr/bin/ffmpeg";
const RATE: &str = "30";

pub fn ready() -> Result<(), String> {
    if std::env::var_os("DISPLAY").is_none_or(|display| display.is_empty()) {
        return Err("录屏需要 X11 桌面".into());
    }
    if !Path::new(FFMPEG).exists() {
        return Err("录屏需要 FFmpeg，请先安装：sudo apt install ffmpeg".into());
    }
    Ok(())
}

/// Dragging selects an area. A click selects the monitor under the pointer.
/// Escape and the other mouse buttons cancel.
pub fn select() -> Result<Option<Target>, String> {
    let screens = screens().ok_or("无法读取显示器")?;
    let failed = |_| "无法打开选区，请重试".to_owned();
    let Some((from, to)) = drag().map_err(failed)? else {
        return Ok(None);
    };
    let screen = screens
        .iter()
        // The whole desktop comes first and contains every point.
        .rfind(|s| {
            (s.x..s.x + s.width as i32).contains(&to.0)
                && (s.y..s.y + s.height as i32).contains(&to.1)
        })
        .copied()
        .unwrap_or(screens[0]);
    let area = span(from, to);
    let clicked = area.width <= SLIP && area.height <= SLIP;
    Ok(Some(Target {
        area: if clicked { screen } else { area },
        screen,
    }))
}

/// A press that moves no further than this is a click.
const SLIP: u32 = 4;

type Point = (i32, i32);

fn span(a: Point, b: Point) -> Area {
    Area {
        x: a.0.min(b.0),
        y: a.1.min(b.1),
        width: a.0.abs_diff(b.0),
        height: a.1.abs_diff(b.1),
    }
}

/// Four thin windows around the selection. They need no compositor.
struct Outline<'a> {
    connection: &'a RustConnection,
    edges: [u32; 4],
}

impl<'a> Outline<'a> {
    const WIDTH: u32 = 2;

    fn new(connection: &'a RustConnection, root: u32) -> Result<Self, ReplyOrIdError> {
        let mut edges = [0; 4];
        for edge in &mut edges {
            *edge = connection.generate_id()?;
            connection.create_window(
                x11rb::COPY_DEPTH_FROM_PARENT,
                *edge,
                root,
                0,
                0,
                1,
                1,
                0,
                WindowClass::INPUT_OUTPUT,
                x11rb::COPY_FROM_PARENT,
                &CreateWindowAux::new()
                    .override_redirect(1)
                    .background_pixel(0x1a_b2_99),
            )?;
        }
        Ok(Self { connection, edges })
    }

    fn show(&self, area: Area) -> Result<(), ReplyOrIdError> {
        let line = Self::WIDTH;
        let (left, top) = (area.x - line as i32, area.y - line as i32);
        let (right, bottom) = (area.x + area.width as i32, area.y + area.height as i32);
        let (across, down) = (area.width + 2 * line, area.height + 2 * line);
        let sides = [
            (left, top, across, line),
            (left, bottom, across, line),
            (left, top, line, down),
            (right, top, line, down),
        ];
        for (edge, (x, y, width, height)) in self.edges.into_iter().zip(sides) {
            let place = ConfigureWindowAux::new()
                .x(x)
                .y(y)
                .width(width)
                .height(height)
                .stack_mode(StackMode::ABOVE);
            self.connection.configure_window(edge, &place)?;
            self.connection.map_window(edge)?;
        }
        self.connection.flush()?;
        Ok(())
    }
}

/// Follows one drag. Closing the connection releases the grabs and the outline.
fn drag() -> Result<Option<(Point, Point)>, ReplyOrIdError> {
    const CROSSHAIR: u16 = 34;
    const ESCAPE: u32 = 0xff1b;
    let (connection, screen) = x11rb::connect(None).map_err(|_| ConnectionError::UnknownError)?;
    let setup = connection.setup();
    let root = setup.roots[screen].root;
    let first = setup.min_keycode;
    let keys = connection
        .get_keyboard_mapping(first, setup.max_keycode - first + 1)?
        .reply()?;
    let escape = keys
        .keysyms
        .chunks(keys.keysyms_per_keycode.max(1).into())
        .position(|symbols| symbols.contains(&ESCAPE))
        .map(|at| first + at as u8);

    let (font, cursor) = (connection.generate_id()?, connection.generate_id()?);
    connection.open_font(font, b"cursor")?;
    let (glyph, mask, white) = (CROSSHAIR, CROSSHAIR + 1, u16::MAX);
    connection.create_glyph_cursor(
        cursor, font, font, glyph, mask, 0, 0, 0, white, white, white,
    )?;
    let events = EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::POINTER_MOTION;
    // The shortcut that got here holds the keyboard until it is released.
    let mut held = false;
    for _ in 0..40 {
        let pointer = connection
            .grab_pointer(
                false,
                root,
                events,
                GrabMode::ASYNC,
                GrabMode::ASYNC,
                x11rb::NONE,
                cursor,
                x11rb::CURRENT_TIME,
            )?
            .reply()?;
        let keyboard = connection
            .grab_keyboard(
                false,
                root,
                x11rb::CURRENT_TIME,
                GrabMode::ASYNC,
                GrabMode::ASYNC,
            )?
            .reply()?;
        held = pointer.status == GrabStatus::SUCCESS && keyboard.status == GrabStatus::SUCCESS;
        if held {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    if !held {
        return Err(ConnectionError::UnknownError.into());
    }
    let outline = Outline::new(&connection, root)?;
    let mut start = None;
    loop {
        match connection.wait_for_event()? {
            Event::KeyPress(key) if Some(key.detail) == escape => return Ok(None),
            Event::ButtonPress(press) if press.detail == 1 => {
                start = Some((press.root_x.into(), press.root_y.into()));
            }
            // The wheel is no answer.
            Event::ButtonPress(press) if press.detail <= 3 => return Ok(None),
            Event::MotionNotify(motion) => {
                if let Some(start) = start {
                    outline.show(span(start, (motion.root_x.into(), motion.root_y.into())))?;
                }
            }
            Event::ButtonRelease(release) if release.detail == 1 => {
                if let Some(start) = start {
                    return Ok(Some((
                        start,
                        (release.root_x.into(), release.root_y.into()),
                    )));
                }
            }
            _ => {}
        }
    }
}

/// The whole desktop, followed by each monitor.
fn screens() -> Option<Vec<Area>> {
    let (connection, screen) = x11rb::connect(None).ok()?;
    let root = connection.setup().roots.get(screen)?;
    let mut areas = vec![Area {
        x: 0,
        y: 0,
        width: root.width_in_pixels.into(),
        height: root.height_in_pixels.into(),
    }];
    let monitors = connection
        .randr_get_monitors(root.root, true)
        .ok()
        .and_then(|request| request.reply().ok());
    areas.extend(monitors.into_iter().flat_map(|r| r.monitors).map(|m| Area {
        x: m.x.into(),
        y: m.y.into(),
        width: m.width.into(),
        height: m.height.into(),
    }));
    Some(areas)
}

/// One FFmpeg process that captures one input into one file.
struct Track {
    process: Child,
    path: PathBuf,
}

impl Track {
    /// Every device opens at its own pace, but all of them stamp their data with
    /// the system clock. Counting from one moment keeps sound and picture together.
    fn start(input: &mut Command, path: PathBuf) -> Result<Self, String> {
        input
            .arg(&path)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        let process = input.spawn().map_err(|_| "无法启动 FFmpeg")?;
        Ok(Self { process, path })
    }

    fn running(&mut self) -> bool {
        matches!(self.process.try_wait(), Ok(None))
    }

    fn ask_to_stop(&mut self) {
        drop(self.process.stdin.take());
    }

    /// Returns what FFmpeg reported if it failed.
    fn wait(&mut self) -> Result<(), String> {
        let mut errors = String::new();
        if let Some(stream) = self.process.stderr.take() {
            // The end of this stream also means that the watcher is gone, so it
            // cannot signal a process that reuses the ID.
            let _ = stream.take(64 << 10).read_to_string(&mut errors);
        }
        match self.process.wait() {
            Ok(status) if status.success() || status.code() == Some(STOPPED) => Ok(()),
            // Stopped before FFmpeg was ready to handle it.
            Ok(status) if status.signal() == Some(SIGTERM) => Ok(()),
            _ => Err(errors
                .lines()
                .last()
                .unwrap_or("FFmpeg 意外退出")
                .to_owned()),
        }
    }
}

/// Stops FFmpeg when standard input closes. That happens on request, and also if
/// this app is killed, so a recording never outlives it.
const WATCHED: &str = r#"exec 3<&0
{ read -r _ <&3; kill -TERM $$; } &
exec "$@" 3<&- </dev/null"#;
/// The exit code of FFmpeg after it closed its files on a signal.
const STOPPED: i32 = 255;
const SIGTERM: i32 = 15;

fn capture() -> Command {
    let mut command = Command::new("/bin/sh");
    command
        .args(["-c", WATCHED, "clipnest", FFMPEG])
        .args(QUIET);
    command
}

const QUIET: [&str; 4] = ["-hide_banner", "-loglevel", "error", "-n"];

fn ffmpeg() -> Command {
    let mut command = Command::new(FFMPEG);
    command.args(QUIET);
    command
}

/// The picture and each sound are captured on their own, so a slow sound device
/// never costs frames. Matroska files stay playable if anything is cut off. They
/// are joined into an MP4 when the recording stops.
pub struct Recorder {
    picture: Track,
    sounds: Vec<Track>,
    path: PathBuf,
    started: Instant,
}

impl Recorder {
    pub fn start(target: &Target, sound: Sound, path: &Path) -> Result<Self, String> {
        let area = target.area;
        let display = std::env::var("DISPLAY").map_err(|_| "录屏需要 X11 桌面")?;
        let started = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64();
        let shift = format!("PTS-{started:.3}/TB");
        // PulseAudio names, which PipeWire understands too.
        let sources = [
            (sound.system, "@DEFAULT_MONITOR@", "系统声音.mka"),
            (sound.microphone, "@DEFAULT_SOURCE@", "麦克风.mka"),
        ];
        let mut picture = capture();
        picture
            .args(["-copyts", "-f", "x11grab", "-framerate", RATE])
            // An outline around the area, outside the picture.
            .args(["-draw_mouse", "1", "-show_region", "1", "-video_size"])
            // The common pixel format needs even sizes.
            .arg(format!("{}x{}", area.width & !1, area.height & !1))
            .arg("-i")
            .arg(format!("{display}+{},{}", area.x, area.y))
            .arg("-vf")
            .arg(format!("setpts={shift},fps={RATE}:start_time=0"))
            .args(["-c:v", "libx264", "-preset", "veryfast", "-crf", "23"])
            .args(["-pix_fmt", "yuv420p"]);
        let mut recorder = Self {
            picture: Track::start(&mut picture, path.with_extension("画面.mkv"))?,
            sounds: Vec::new(),
            path: path.to_owned(),
            started: Instant::now(),
        };
        for (_, source, name) in sources.into_iter().filter(|(on, ..)| *on) {
            let mut input = capture();
            input
                // Otherwise the server may hold back the first sound for up to 2 s.
                .env("PULSE_LATENCY_MSEC", "40")
                .args(["-copyts", "-f", "pulse", "-name", "ClipNest"])
                // Small packets that are not analyzed first start at once.
                .args(["-fragment_size", "3840", "-sample_rate", "48000"])
                .args(["-probesize", "32", "-analyzeduration", "0"])
                .args(["-i", source, "-af"])
                // Silence fills the time before the first sample and any gap.
                .arg(format!(
                    "asetpts={shift},aresample=48000:async=1:first_pts=0"
                ))
                .args(["-c:a", "aac", "-b:a", "160k", "-ac", "2"]);
            let track = Track::start(&mut input, path.with_extension(name))?;
            recorder.sounds.push(track);
        }
        Ok(recorder)
    }

    pub fn running(&mut self) -> bool {
        self.picture.running() && self.sounds.iter_mut().all(Track::running)
    }

    pub fn finish(mut self) -> Result<(), String> {
        // A device that sent nothing by now is broken rather than slow.
        let patient = self.started.elapsed() < Duration::from_secs(4);
        self.picture.ask_to_stop();
        self.sounds.iter_mut().for_each(Track::ask_to_stop);
        let picture = self.picture.wait();
        let sounds: Vec<_> = self
            .sounds
            .iter_mut()
            .map(|track| (track.wait(), track.path.clone()))
            .collect();
        picture.map_err(|e| format!("录屏失败：{e}"))?;
        let empty = |path: &Path| path.metadata().map_or(true, |m| m.len() == 0);
        let heard: Vec<_> = sounds
            .iter()
            .filter(|(result, path)| result.is_ok() && !empty(path))
            .map(|(_, path)| path.as_path())
            .collect();
        let silent = sounds
            .iter()
            .any(|(result, path)| result.is_err() || empty(path) && !patient)
            .then(|| "无法读取声音设备。请检查系统声音，或在设置中关闭录屏声音。".to_owned());
        let joined = if empty(&self.picture.path) {
            Err("录屏太短，没有录到画面".into())
        } else {
            join(&self.picture.path, &heard, &self.path)
        };
        let parts = sounds.iter().map(|(_, path)| path);
        for part in parts.chain([&self.picture.path]) {
            // What was recorded stays if it cannot be joined.
            if joined.is_ok() || empty(part) || empty(&self.picture.path) {
                let _ = std::fs::remove_file(part);
            }
        }
        match silent {
            Some(e) => Err(e),
            None => joined,
        }
    }
}

pub(super) fn has_tracks(path: &Path) -> bool {
    path.with_extension("画面.mkv")
        .metadata()
        .is_ok_and(|m| m.len() > 0)
}

/// Adds the sounds to the picture, which is copied as it is.
fn join(picture: &Path, sounds: &[&Path], path: &Path) -> Result<(), String> {
    if path.try_exists().unwrap_or(true) {
        return Err("录屏文件已存在或无法访问".into());
    }
    let mut command = ffmpeg();
    command.arg("-i").arg(picture);
    for sound in sounds {
        command.arg("-i").arg(sound);
    }
    command.args(["-map", "0:v", "-c:v", "copy"]);
    match sounds.len() {
        0 => {}
        1 => {
            command.args(["-map", "1:a", "-c:a", "copy"]);
        }
        _ => {
            command
                .arg("-filter_complex")
                .arg("[1:a][2:a]amix=inputs=2:duration=longest:normalize=0[sound]")
                .args(["-map", "[sound]", "-c:a", "aac", "-b:a", "160k"]);
        }
    }
    let output = command
        .args(["-movflags", "+faststart"])
        .arg(path)
        .stdin(Stdio::null())
        .output();
    match output {
        Ok(output) if output.status.success() => Ok(()),
        _ => Err("画面和声音未能合并".into()),
    }
}
