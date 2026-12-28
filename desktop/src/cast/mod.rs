//! Screen recording: one recording at a time, saved as a file outside the history.
#[cfg(any(test, not(target_os = "linux")))]
mod mixer;
mod output;
#[cfg_attr(target_os = "linux", path = "linux.rs")]
#[cfg_attr(target_os = "macos", path = "macos.rs")]
#[cfg_attr(windows, path = "windows.rs")]
mod platform;

use crate::{
    editor::Capture,
    state::{Core, Event, Model},
};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::{
        mpsc::{channel, RecvTimeoutError, Sender},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

/// Encoders work on blocks, so tiny selections are more likely a slip.
const SMALLEST: u32 = 32;

/// A rectangle in screen pixels, or in points on macOS. The origin is the top
/// left corner of the primary display.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// What to record, and the display it is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub area: Area,
    pub screen: Area,
}

/// Sounds mixed into the recording. Both are off until they are chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sound {
    pub system: bool,
    pub microphone: bool,
}

impl Sound {
    pub fn is_silent(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Default)]
pub enum Cast {
    #[default]
    Idle,
    Selecting,
    Starting,
    Running {
        since: Instant,
        target: Target,
        stop: Sender<()>,
    },
    Saving,
}

/// The part of [`Cast`] that the interface shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Idle,
    Running {
        since: Instant,
        target: Target,
    },
    Saving,
}

impl Cast {
    pub fn status(&self) -> Status {
        match self {
            Self::Idle | Self::Selecting | Self::Starting => Status::Idle,
            Self::Running { since, target, .. } => Status::Running {
                since: *since,
                target: *target,
            },
            Self::Saving => Status::Saving,
        }
    }
}

/// A finished recording, shown until it is dismissed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved {
    pub path: PathBuf,
    pub length: Duration,
    pub bytes: u64,
}

pub fn folder() -> Option<PathBuf> {
    Some(
        dirs::video_dir()
            .or_else(|| Some(dirs::home_dir()?.join("Videos")))?
            .join("ClipNest"),
    )
}

/// Minutes and seconds, with hours once there are any.
pub fn clock(length: Duration) -> String {
    let seconds = length.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

/// A file size as file managers show it.
pub fn size(bytes: u64) -> String {
    match bytes as f64 / 1e6 {
        mb if mb >= 1. => format!("{mb:.1} MB"),
        mb => format!("{:.0} KB", (mb * 1e3).max(1.)),
    }
}

/// Where a control of `size` goes: outside the recorded area if there is room.
/// `hidden` tells whether recordings leave the control out, so it may overlap.
pub fn beside(target: &Target, size: (u32, u32), gap: i32, hidden: bool) -> Option<(i32, i32)> {
    let Target { area, screen } = target;
    let (width, height) = (size.0 as i32, size.1 as i32);
    let bottom = area.y + area.height as i32;
    let floor = screen.y + screen.height as i32;
    let y = if bottom + gap + height <= floor {
        bottom + gap
    } else if area.y - gap - height >= screen.y {
        area.y - gap - height
    } else if hidden {
        bottom - gap - height
    } else {
        return None;
    };
    let x = area.x + (area.width as i32 - width) / 2;
    let right = screen.x + screen.width as i32 - width;
    Some((x.min(right).max(screen.x), y))
}

/// Whether the platform leaves this app's own windows out of recordings.
pub const HIDES_OWN_WINDOWS: bool = !cfg!(target_os = "linux");

impl Model {
    /// Returns false when there is nothing to stop.
    fn stop_cast(&mut self) -> bool {
        match &self.cast {
            Cast::Running { stop, .. } => {
                let _ = stop.send(());
                self.cast = Cast::Saving;
                true
            }
            Cast::Saving => true,
            Cast::Idle | Cast::Selecting | Cast::Starting => false,
        }
    }
}

impl Core {
    /// Stops a running recording, or reserves the selection for a new one. The
    /// caller hides the panel before [`Core::run_cast`] when this returns true.
    pub fn begin_cast(&self) -> bool {
        let mut m = self.lock();
        if m.stop_cast() {
            drop(m);
            self.update();
            return false;
        }
        if !matches!(m.cast, Cast::Idle) || m.quitting {
            return false;
        }
        let ready = if m.demo {
            Err("演示模式不会录制屏幕".to_owned())
        } else {
            platform::ready()
        };
        let ready = ready.map(|_| matches!(m.capture, Capture::Idle));
        match ready {
            Ok(true) => {
                m.capture = Capture::Selecting;
                m.cast = Cast::Selecting;
                m.notice.clear();
                m.saved = None;
                return true;
            }
            // A selection is open, or a screenshot still waits for confirmation.
            Ok(false) if m.capture.draft().is_none() => return false,
            Ok(false) => {}
            Err(e) => m.notice = e,
        }
        drop(m);
        self.send(Event::Show);
        self.update();
        false
    }

    /// Asks for an area and records it until [`Core::begin_cast`] is called again.
    pub fn run_cast(self: &Arc<Self>) {
        let core = self.clone();
        thread::spawn(move || {
            // The panel needs a moment to leave the screen.
            thread::sleep(Duration::from_millis(100));
            core.record_selection(platform::select(), |target| core.record(target));
        });
    }

    fn record_selection(
        &self,
        selected: Result<Option<Target>, String>,
        record: impl FnOnce(Target) -> Result<Saved, String>,
    ) {
        let result = selected.and_then(|target| {
            let target = match target {
                Some(target) => target,
                None => return Ok(None),
            };
            let mut m = self.lock();
            if m.quitting {
                return Ok(None);
            }
            // Reserve both shortcuts until the recorder has a stop handle.
            m.cast = Cast::Starting;
            drop(m);
            record(target).map(Some)
        });
        let mut m = self.lock();
        if matches!(m.cast, Cast::Selecting | Cast::Starting) {
            m.capture = Capture::Idle;
        }
        m.cast = Cast::Idle;
        let reveal = !matches!(result, Ok(None));
        match result {
            Ok(saved) => m.saved = saved,
            Err(e) => m.notice = e,
        }
        let quitting = m.quitting;
        drop(m);
        if quitting {
            self.send(Event::Quit);
        } else if reveal {
            self.send(Event::Show);
        }
        self.update();
    }

    fn started(&self, since: Instant, target: Target, stop: Sender<()>) {
        let mut m = self.lock();
        m.capture = Capture::Idle;
        m.cast = Cast::Running {
            since,
            target,
            stop,
        };
        if m.quitting {
            m.stop_cast();
        }
        drop(m);
        self.update();
    }

    fn record(&self, target: Target) -> Result<Saved, String> {
        if target.area.width < SMALLEST || target.area.height < SMALLEST {
            return Err("录屏选区太小，请重新框选".into());
        }
        let sound = self.lock().prefs.sound;
        let output = output::Output::new()?;
        let path = output.path();
        let mut recorder = platform::Recorder::start(&target, sound, &path)?;
        let (stop, stopped) = channel();
        let since = Instant::now();
        self.started(since, target, stop);
        while stopped.recv_timeout(Duration::from_millis(200)) == Err(RecvTimeoutError::Timeout)
            && recorder.running()
        {}
        let length = since.elapsed();
        self.lock().cast = Cast::Saving;
        self.update();
        let result = recorder.finish();
        // A failed Linux mux may leave valuable raw tracks and a partial MP4.
        #[cfg(target_os = "linux")]
        if let Err(error) = &result {
            if platform::has_tracks(&path) {
                return Err(format!(
                    "{error}。原始文件保留在 {}",
                    output.keep().display()
                ));
            }
        }
        let bytes = path.metadata().map(|m| m.len()).unwrap_or_default();
        // What a failure right at the start leaves behind is no recording.
        if bytes == 0 || result.is_err() && length < Duration::from_secs(1) {
            return Err(result
                .err()
                .unwrap_or_else(|| "录屏没有写入任何画面，请重试".into()));
        }
        if let Err(e) = result {
            self.lock().notice = e;
        }
        Ok(Saved {
            path: output.publish()?,
            length,
            bytes,
        })
    }

    /// Lets a running recording finish its file. It then asks to quit again.
    pub fn quit_after_cast(&self) -> bool {
        let mut m = self.lock();
        let wait = matches!(m.cast, Cast::Starting) || m.stop_cast();
        m.quitting = wait || matches!(m.cast, Cast::Selecting);
        wait
    }
}

/// Shows the file in the system's file manager.
pub fn reveal(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    return crate::state::open_external(path.parent().unwrap_or(path));
    #[cfg(not(target_os = "linux"))]
    platform::reveal(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn selecting() -> Arc<Core> {
        let (events, _) = futures_channel::mpsc::unbounded();
        Core::new(
            Model {
                cast: Cast::Selecting,
                capture: Capture::Selecting,
                ..Default::default()
            },
            events,
            None,
        )
    }

    #[test]
    fn a_pending_start_excludes_a_second_recording() {
        let core = selecting();
        let target = at(0, 0, 400, 300);
        core.record_selection(Ok(Some(target)), |selected| {
            assert!(matches!(core.lock().cast, Cast::Starting));
            assert!(!core.begin_capture());
            assert!(!core.begin_cast());
            let (stop, stopped) = channel();
            core.started(Instant::now(), selected, stop);
            assert!(!core.begin_cast());
            assert!(stopped.try_recv().is_ok());
            Err("test stop".into())
        });
        assert!(matches!(core.lock().cast, Cast::Idle));
        assert!(core.begin_capture());
    }

    #[test]
    fn quitting_during_start_stops_the_recorder_as_soon_as_it_is_ready() {
        let core = selecting();
        core.record_selection(Ok(Some(at(0, 0, 400, 300))), |target| {
            assert!(core.quit_after_cast());
            let (stop, stopped) = channel();
            core.started(Instant::now(), target, stop);
            assert!(stopped.try_recv().is_ok());
            Err("test quit".into())
        });
        assert!(!core.quit_after_cast());
    }

    #[test]
    fn cancelled_selection_and_failed_start_release_both_slots() {
        for selected in [Ok(None), Err("cancel".into()), Ok(Some(at(0, 0, 400, 300)))] {
            let core = selecting();
            core.record_selection(selected, |_| Err("permission denied".into()));
            assert!(matches!(core.lock().cast, Cast::Idle));
            assert!(core.begin_capture());
        }
    }

    const SCREEN: Area = Area {
        x: 100,
        y: 0,
        width: 1000,
        height: 800,
    };

    fn at(x: i32, y: i32, width: u32, height: u32) -> Target {
        Target {
            area: Area {
                x,
                y,
                width,
                height,
            },
            screen: SCREEN,
        }
    }

    #[test]
    fn the_control_stays_on_screen_and_out_of_the_picture() {
        let place = |target: Target, hidden| beside(&target, (200, 40), 10, hidden);
        assert_eq!(place(at(300, 100, 400, 300), false), Some((400, 410)));
        // No room below, then no room on either side of the middle.
        assert_eq!(place(at(300, 100, 400, 690), false), Some((400, 50)));
        assert_eq!(place(at(100, 100, 50, 50), false), Some((100, 160)));
        assert_eq!(place(at(1050, 100, 50, 50), false), Some((900, 160)));
        let full = at(100, 0, 1000, 800);
        assert_eq!(place(full, false), None);
        assert_eq!(place(full, true), Some((500, 750)));
    }

    #[test]
    fn lengths_read_like_a_clock() {
        assert_eq!(clock(Duration::from_millis(9_900)), "00:09");
        assert_eq!(clock(Duration::from_secs(3_725)), "1:02:05");
        assert_eq!(size(12), "1 KB");
        assert_eq!(size(3_440_000), "3.4 MB");
    }

    /// Set `CLIPNEST_TEST_SOUND=1` to include the sound of the system.
    #[test]
    #[ignore = "Records a corner of the real screen into CLIPNEST_TEST_CAST"]
    fn records_the_screen() {
        let path = PathBuf::from(std::env::var_os("CLIPNEST_TEST_CAST").expect("an MP4 path"));
        let sound = Sound {
            system: std::env::var_os("CLIPNEST_TEST_SOUND").is_some(),
            microphone: std::env::var_os("CLIPNEST_TEST_MICROPHONE").is_some(),
        };
        let area = Area {
            x: 0,
            y: 0,
            width: 401,
            height: 301,
        };
        let target = Target { area, screen: area };
        platform::ready().unwrap();
        let mut recorder = platform::Recorder::start(&target, sound, &path).unwrap();
        for _ in 0..15 {
            thread::sleep(Duration::from_millis(200));
            assert!(recorder.running(), "{:?}", recorder.finish());
        }
        recorder.finish().unwrap();
        assert!(path.metadata().unwrap().len() > 1000);
    }
}
