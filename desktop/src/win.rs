use arboard::{Clipboard, ImageData, SetExtWindows};
use clipnest::history::{encode, Content};
use std::ptr::{null, null_mut};
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::DataExchange::*,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

pub fn change() -> i64 {
    unsafe { GetClipboardSequenceNumber().into() }
}
fn excluded() -> bool {
    unsafe {
        // File drops, password manager exclusions, and explicit cloud/history policies.
        if IsClipboardFormatAvailable(15) != 0 {
            return true;
        }
        [
            "ExcludeClipboardContentFromMonitorProcessing",
            "CanIncludeInClipboardHistory",
            "CanUploadToCloudClipboard",
            "Clipboard Viewer Ignore",
        ]
        .iter()
        .any(|s| {
            let name: Vec<_> = s.encode_utf16().chain([0]).collect();
            let id = RegisterClipboardFormatW(name.as_ptr());
            id != 0 && IsClipboardFormatAvailable(id) != 0
        })
    }
}
pub fn read() -> Option<Content> {
    if excluded() {
        return None;
    }
    let mut clipboard = Clipboard::new().ok()?;
    if let Ok(pic) = clipboard.get_image() {
        if pic.width.checked_mul(pic.height)? > 24_000_000 {
            return None;
        }
        let rgba = image::RgbaImage::from_raw(
            pic.width as u32,
            pic.height as u32,
            pic.bytes.into_owned(),
        )?;
        return Some(Content::Png(encode(&rgba.into()).ok()?));
    }
    clipboard.get_text().ok().map(Content::Text)
}
pub fn write(value: &Content) -> bool {
    let Ok(mut c) = Clipboard::new() else {
        return false;
    };
    let setter = c.set().exclude_from_monitoring();
    match value {
        Content::Text(s) => setter.text(s.clone()).is_ok(),
        Content::Png(bytes) => {
            let Ok(pic) = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
            else {
                return false;
            };
            setter
                .image(ImageData {
                    width: pic.width() as usize,
                    height: pic.height() as usize,
                    bytes: pic.into_rgba8().into_raw().into(),
                })
                .is_ok()
        }
    }
}
pub fn ocr(data: &[u8]) -> String {
    use windows::{
        Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
        Media::Ocr::OcrEngine,
        Storage::Streams::DataWriter,
    };
    let Ok(img) = image::load_from_memory_with_format(data, image::ImageFormat::Png) else {
        return String::new();
    };
    let gray = img.thumbnail(2400, 2400).to_luma8();
    if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
        return String::new();
    }
    let recognize = || -> windows::core::Result<String> {
        let writer = DataWriter::new()?;
        writer.WriteBytes(gray.as_raw())?;
        let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
            &writer.DetachBuffer()?,
            BitmapPixelFormat::Gray8,
            gray.width() as i32,
            gray.height() as i32,
        )?;
        let engine = OcrEngine::TryCreateFromUserProfileLanguages()?;
        // The text of the whole result has no line breaks.
        let mut lines = Vec::new();
        for line in engine.RecognizeAsync(&bitmap)?.get()?.Lines()? {
            lines.push(line.Text()?.to_string());
        }
        Ok(lines.join("\n"))
    };
    let text = recognize().unwrap_or_default();
    unsafe { RoUninitialize() };
    text
}

pub fn capture() -> Result<Option<Vec<u8>>, String> {
    let Some((left, top, width, height)) = region()?.filter(|r| r.2 > 1 && r.3 > 1) else {
        return Ok(None);
    };
    if i64::from(width) * i64::from(height) > 24_000_000 {
        return Err("请缩小截图区域".into());
    }
    std::thread::sleep(std::time::Duration::from_millis(100));
    unsafe { pixels(left, top, width, height) }.map(Some)
}

/// Asks for a rectangle: left, top, width and height. A click leaves it empty.
// The overlay is owned by this worker thread. It never reads pixels before mouse-up.
pub fn region() -> Result<Option<(i32, i32, i32, i32)>, String> {
    unsafe {
        let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let w = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let h = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        let class = windows_sys::w!("STATIC");
        const BLACK_NOTIFY: u32 = 0x04 | 0x100;
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            class,
            null(),
            WS_POPUP | BLACK_NOTIFY,
            x,
            y,
            w,
            h,
            null_mut(),
            null_mut(),
            null_mut(),
            null(),
        );
        if hwnd.is_null() {
            return Err("无法打开选区".into());
        }
        if SetLayeredWindowAttributes(hwnd, 0, 78, LWA_ALPHA) == 0 {
            DestroyWindow(hwnd);
            return Err("无法显示选区".into());
        }
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        SetFocus(hwnd);
        let mut start: Option<POINT> = None;
        let mut msg = MSG::default();
        let selection = loop {
            if GetMessageW(&mut msg, null_mut(), 0, 0) <= 0 {
                break None;
            }
            match msg.message {
                WM_RBUTTONDOWN | WM_CLOSE | WM_QUIT | WM_KILLFOCUS => break None,
                WM_KEYDOWN if msg.wParam == VK_ESCAPE as usize => break None,
                WM_SETCURSOR => {
                    SetCursor(LoadCursorW(null_mut(), IDC_CROSS));
                    continue;
                }
                WM_LBUTTONDOWN => {
                    start = Some(msg.pt);
                    SetCapture(hwnd);
                    continue;
                }
                WM_MOUSEMOVE | WM_LBUTTONUP if start.is_some() => {
                    let a = start.unwrap();
                    let b = msg.pt;
                    let left = a.x.min(b.x);
                    let top = a.y.min(b.y);
                    let width = (a.x - b.x).abs();
                    let height = (a.y - b.y).abs();
                    if msg.message == WM_LBUTTONUP {
                        break Some((left, top, width, height));
                    }
                    let outer = CreateRectRgn(0, 0, w, h);
                    let hole = CreateRectRgn(left - x, top - y, left - x + width, top - y + height);
                    CombineRgn(outer, outer, hole, RGN_DIFF);
                    DeleteObject(hole);
                    if SetWindowRgn(hwnd, outer, 1) == 0 {
                        DeleteObject(outer);
                    }
                    continue;
                }
                _ => {}
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        };
        ReleaseCapture();
        DestroyWindow(hwnd);
        Ok(selection)
    }
}

unsafe fn pixels(x: i32, y: i32, w: i32, h: i32) -> Result<Vec<u8>, String> {
    let screen = GetDC(null_mut());
    if screen.is_null() {
        return Err("无法访问显示器".into());
    }
    let dc = CreateCompatibleDC(screen);
    let bitmap = CreateCompatibleBitmap(screen, w, h);
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let mut ok = false;
    if !dc.is_null() && !bitmap.is_null() {
        let old = SelectObject(dc, bitmap);
        let copied = BitBlt(dc, 0, 0, w, h, screen, x, y, SRCCOPY | CAPTUREBLT);
        SelectObject(dc, old);
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        ok = copied != 0
            && GetDIBits(
                dc,
                bitmap,
                0,
                h as u32,
                buf.as_mut_ptr().cast(),
                &mut info,
                DIB_RGB_COLORS,
            ) == h;
    }
    if !bitmap.is_null() {
        DeleteObject(bitmap);
    }
    if !dc.is_null() {
        DeleteDC(dc);
    }
    ReleaseDC(null_mut(), screen);
    if !ok {
        return Err("截取选区失败".into());
    }
    for pixel in buf.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
        pixel[3] = 255;
    }
    let image = image::RgbaImage::from_raw(w as u32, h as u32, buf).ok_or("图像尺寸无效")?;
    encode(&image.into())
}
