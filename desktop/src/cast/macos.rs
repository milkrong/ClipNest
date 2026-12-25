//! macOS recording. ScreenCaptureKit and AVFoundation do the work in Cast.swift.
use super::{
    mixer::{Frame, Mixer},
    Area, Sound, Target,
};
use crate::native::take;
use std::{
    ffi::c_void,
    os::unix::ffi::OsStrExt,
    path::Path,
    sync::{
        mpsc::{channel, Receiver, Sender},
        Mutex,
    },
};

/// A code and its data, as Cast.swift describes them.
type Note = (i32, Vec<u8>);
type Callback = extern "C" fn(i32, *mut c_void, usize);

extern "C" {
    fn cn_cast_select(done: Callback);
    fn cn_cast_start(
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        system: bool,
        microphone: bool,
        path: *const u8,
        count: usize,
        note: Callback,
    );
    fn cn_cast_stop();
    fn cn_reveal(path: *const u8, count: usize);
}

/// Only one selection or recording runs at a time.
static NOTES: Mutex<Option<Sender<Note>>> = Mutex::new(None);

fn listen() -> Receiver<Note> {
    let (sender, receiver) = channel();
    *NOTES.lock().unwrap() = Some(sender);
    receiver
}

extern "C" fn note(code: i32, data: *mut c_void, count: usize) {
    let data = unsafe { take(data, count) }.unwrap_or_default();
    if let Some(sender) = NOTES.lock().unwrap().as_ref() {
        let _ = sender.send((code, data));
    }
}

fn message(data: Vec<u8>) -> String {
    String::from_utf8_lossy(&data).into_owned()
}

pub fn ready() -> Result<(), String> {
    Ok(())
}

pub fn select() -> Result<Option<Target>, String> {
    let notes = listen();
    unsafe { cn_cast_select(note) };
    let (code, data) = notes.recv().map_err(|_| "录屏选区中断")?;
    match code {
        1 => {
            let numbers: Vec<i32> = data
                .chunks_exact(4)
                .map(|n| i32::from_ne_bytes(n.try_into().unwrap()))
                .collect();
            let area = |n: &[i32]| Area {
                x: n[0],
                y: n[1],
                width: n[2].max(0) as u32,
                height: n[3].max(0) as u32,
            };
            if numbers.len() != 8 {
                return Err("无法读取选区".into());
            }
            Ok(Some(Target {
                area: area(&numbers[..4]),
                screen: area(&numbers[4..]),
            }))
        }
        0 => Ok(None),
        _ => Err(message(data)),
    }
}

pub fn reveal(path: &Path) -> Result<(), String> {
    let path = path.as_os_str().as_bytes();
    unsafe { cn_reveal(path.as_ptr(), path.len()) };
    Ok(())
}

pub struct Recorder {
    notes: Receiver<Note>,
    ended: Option<Result<(), String>>,
}

impl Recorder {
    pub fn start(target: &Target, sound: Sound, path: &Path) -> Result<Self, String> {
        let notes = listen();
        let area = target.area;
        let path = path.as_os_str().as_bytes();
        // Swift copies the path before it returns.
        unsafe {
            cn_cast_start(
                area.x,
                area.y,
                area.width as i32,
                area.height as i32,
                sound.system,
                sound.microphone,
                path.as_ptr(),
                path.len(),
                note,
            );
        }
        match notes.recv().map_err(|_| "录屏意外中断")? {
            (1, _) => Ok(Self { notes, ended: None }),
            (_, data) => Err(message(data)),
        }
    }

    fn close(note: Note) -> Result<(), String> {
        match note {
            (0, _) => Ok(()),
            (_, data) => Err(message(data)),
        }
    }

    pub fn running(&mut self) -> bool {
        if let Ok(note) = self.notes.try_recv() {
            self.ended = Some(Self::close(note));
        }
        self.ended.is_none()
    }

    pub fn finish(mut self) -> Result<(), String> {
        if let Some(ended) = self.ended.take() {
            return ended;
        }
        unsafe { cn_cast_stop() };
        Self::close(self.notes.recv().map_err(|_| "录屏意外中断")?)
    }
}

// Cast.swift owns the mixer and uses it from one queue.
#[no_mangle]
extern "C" fn cn_mixer_new(tracks: usize) -> *mut Mixer {
    Box::into_raw(Box::new(Mixer::new(tracks)))
}

#[no_mangle]
unsafe extern "C" fn cn_mixer_free(mixer: *mut Mixer) {
    drop(Box::from_raw(mixer));
}

#[no_mangle]
unsafe extern "C" fn cn_mixer_push(
    mixer: *mut Mixer,
    track: usize,
    at: i64,
    left: *const f32,
    right: *const f32,
    count: usize,
) {
    let left = std::slice::from_raw_parts(left, count);
    let right = std::slice::from_raw_parts(right, count);
    let frames = left.iter().zip(right).map(|(l, r)| -> Frame { [*l, *r] });
    (*mixer).push(track, Some(at), frames);
}

#[no_mangle]
unsafe extern "C" fn cn_mixer_pull(mixer: *mut Mixer, until: i64, out: *mut i16, count: usize) {
    let mixed = (*mixer).pull(until);
    let out = std::slice::from_raw_parts_mut(out.cast::<[i16; 2]>(), count);
    let length = mixed.len().min(count);
    out[..length].copy_from_slice(&mixed[..length]);
}
