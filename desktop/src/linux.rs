// X11 preview. GTK observes owner changes; no timer process reads clipboard data while paused.
use clipnest::history::Content;
use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    sync::atomic::{AtomicI64, Ordering},
};
static SERIAL: AtomicI64 = AtomicI64::new(0);
pub fn init() {
    let board = gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD);
    board.connect_owner_change(|_, _| {
        SERIAL.fetch_add(1, Ordering::SeqCst);
    });
}
pub fn change() -> i64 {
    SERIAL.load(Ordering::SeqCst)
}
fn get(target: &str, limit: u64) -> Option<Vec<u8>> {
    let mut child = Command::new("/usr/bin/timeout")
        .args([
            "3",
            "/usr/bin/xclip",
            "-selection",
            "clipboard",
            "-o",
            "-t",
            target,
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut data = Vec::new();
    let result = child.stdout.take()?.take(limit + 1).read_to_end(&mut data);
    let status = child.wait().ok()?;
    (result.is_ok() && status.success() && data.len() as u64 <= limit).then_some(data)
}
pub fn read() -> Option<Content> {
    let formats = String::from_utf8(get("TARGETS", 64 << 10)?).ok()?;
    if [
        "x-kde-passwordManagerHint",
        "x-kde-passwordmanagerhint",
        "text/uri-list",
        "x-special/gnome-copied-files",
    ]
    .iter()
    .any(|s| formats.contains(s))
    {
        return None;
    }
    if formats.contains("image/png") {
        return get("image/png", 64 << 20).map(Content::Png);
    }
    String::from_utf8(get("UTF8_STRING", 1 << 20)?)
        .ok()
        .map(Content::Text)
}
pub fn write(content: &Content) -> bool {
    let target = match content {
        Content::Text(_) => "UTF8_STRING",
        Content::Png(_) => "image/png",
    };
    let Ok(mut child) = Command::new("/usr/bin/xclip")
        .args(["-selection", "clipboard", "-i", "-t", target])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let sent = child
        .stdin
        .take()
        .is_some_and(|mut s| s.write_all(content.bytes()).is_ok());
    child.wait().is_ok_and(|s| s.success()) && sent
}
pub fn capture() -> Result<Option<Vec<u8>>, String> {
    let output = Command::new("/usr/bin/maim")
        .args(["-s", "-u", "-f", "png"])
        .output()
        .map_err(|_| "请安装 maim 并使用 X11 桌面")?;
    if !output.status.success() {
        return if String::from_utf8_lossy(&output.stderr)
            .to_lowercase()
            .contains("cancel")
        {
            Ok(None)
        } else {
            Err("选区已取消或截图失败".into())
        };
    }
    Ok(Some(output.stdout))
}
pub fn ocr(data: &[u8]) -> String {
    let Ok(mut child) = Command::new("/usr/bin/tesseract")
        .args(["stdin", "stdout", "-l", "chi_sim+eng"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return String::new();
    };
    if let Some(mut input) = child.stdin.take() {
        let _ = input.write_all(data);
    }
    child
        .wait_with_output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default()
}
