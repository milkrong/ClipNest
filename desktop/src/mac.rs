use clipnest::history::Content;
use std::{
    ffi::c_void,
    sync::mpsc::{channel, Sender},
    sync::Mutex,
};
type ResultShot = Result<Option<Vec<u8>>, String>;
static PENDING: Mutex<Option<Sender<ResultShot>>> = Mutex::new(None);
extern "C" {
    fn cn_change() -> isize;
    fn cn_read(image: *mut bool, count: *mut usize) -> *mut c_void;
    fn cn_write(p: *const u8, len: usize, image: bool) -> bool;
    fn cn_ocr(p: *const u8, len: usize, count: *mut usize) -> *mut c_void;
    fn cn_capture(done: extern "C" fn(i32, *mut c_void, usize));
    fn cn_free(p: *mut c_void);
}
// Swift exports malloc-owned buffers. Copy before releasing exactly once.
pub unsafe fn take(p: *mut c_void, n: usize) -> Option<Vec<u8>> {
    if p.is_null() {
        return None;
    }
    let data = std::slice::from_raw_parts(p.cast(), n).to_vec();
    cn_free(p);
    Some(data)
}
pub fn change() -> i64 {
    unsafe { cn_change() as i64 }
}
pub fn read() -> Option<Content> {
    let (mut image, mut count) = (false, 0);
    let data = unsafe { take(cn_read(&mut image, &mut count), count) }?;
    if image {
        Some(Content::Png(data))
    } else {
        String::from_utf8(data).ok().map(Content::Text)
    }
}
pub fn write(v: &Content) -> bool {
    let data = v.bytes();
    unsafe { cn_write(data.as_ptr(), data.len(), matches!(v, Content::Png(_))) }
}
pub fn ocr(data: &[u8]) -> String {
    let mut n = 0;
    unsafe { take(cn_ocr(data.as_ptr(), data.len(), &mut n), n) }
        .and_then(|d| String::from_utf8(d).ok())
        .unwrap_or_default()
}
extern "C" fn done(code: i32, p: *mut c_void, n: usize) {
    let bytes = unsafe { take(p, n) };
    let outcome = if code < 0 {
        Err(String::from_utf8_lossy(&bytes.unwrap_or_default()).into_owned())
    } else {
        Ok(bytes)
    };
    if let Ok(mut holder) = PENDING.lock() {
        if let Some(sender) = holder.take() {
            let _ = sender.send(outcome);
        }
    }
}
pub fn capture() -> ResultShot {
    let (tx, rx) = channel();
    *PENDING.lock().unwrap() = Some(tx);
    unsafe { cn_capture(done) };
    rx.recv().map_err(|_| "选区截图中断")?
}
