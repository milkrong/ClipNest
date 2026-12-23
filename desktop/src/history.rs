use base64::{engine::general_purpose::STANDARD, Engine};
use image::{ImageDecoder, ImageEncoder};
use std::{
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

pub const BUDGET: usize = 64 << 20;
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Content {
    Text(String),
    Png(Vec<u8>),
}
impl Content {
    pub fn bytes(&self) -> &[u8] {
        match self {
            Self::Text(s) => s.as_bytes(),
            Self::Png(d) => d,
        }
    }
    pub fn valid(&self) -> bool {
        match self {
            Self::Text(s) => s.len() <= 1 << 20 && !s.trim().is_empty(),
            Self::Png(d) => d.len() <= BUDGET && dimensions(d).is_some(),
        }
    }
}
fn dimensions(data: &[u8]) -> Option<(u32, u32)> {
    let reader =
        image::ImageReader::with_format(std::io::Cursor::new(data), image::ImageFormat::Png);
    let (w, h) = reader.into_dimensions().ok()?;
    (w > 0 && h > 0 && u64::from(w) * u64::from(h) <= 24_000_000).then_some((w, h))
}
pub fn encode(img: &image::DynamicImage) -> Result<Vec<u8>, String> {
    encode_tagged(img, None)
}
/// Encodes with the color profile that the pixels were captured in.
pub fn encode_tagged(
    img: &image::DynamicImage,
    profile: Option<Vec<u8>>,
) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut encoder = image::codecs::png::PngEncoder::new(&mut out);
    if let Some(profile) = profile {
        let _ = encoder.set_icc_profile(profile);
    }
    img.write_with_encoder(encoder)
        .map_err(|_| "无法转换图片")?;
    Ok(out)
}
pub fn color_profile(data: &[u8]) -> Option<Vec<u8>> {
    image::codecs::png::PngDecoder::new(std::io::Cursor::new(data))
        .ok()?
        .icc_profile()
        .ok()?
}
pub fn decode(data: &[u8]) -> Option<image::DynamicImage> {
    dimensions(data)?;
    image::load_from_memory_with_format(data, image::ImageFormat::Png).ok()
}
pub fn thumbnail(data: &[u8], edge: u32) -> Option<image::DynamicImage> {
    Some(decode(data)?.thumbnail(edge, edge))
}
const DATA_URL: &str = "data:image/png;base64,";
/// Thumbnails keep the data URL form that saved histories already use.
pub fn preview(data: &[u8], edge: u32) -> Option<String> {
    Some(format!(
        "{DATA_URL}{}",
        STANDARD.encode(encode(&thumbnail(data, edge)?).ok()?)
    ))
}
/// The PNG bytes inside a thumbnail made by [`preview`].
pub fn thumb_png(url: &str) -> Option<Vec<u8>> {
    STANDARD.decode(url.strip_prefix(DATA_URL)?).ok()
}
#[derive(Clone)]
pub struct Entry {
    pub id: u64,
    pub favorite: bool,
    pub shared: bool,
    pub kind: &'static str,
    pub time: u64,
    pub info: String,
    pub text: Option<String>,
    pub thumb: Option<String>,
    pub content: Arc<Content>,
}
impl Entry {
    pub fn payload(&self, ocr: bool) -> Option<Arc<Content>> {
        if ocr {
            self.text
                .as_ref()
                .filter(|s| !s.is_empty())
                .map(|s| Arc::new(Content::Text(s.clone())))
        } else {
            Some(self.content.clone())
        }
    }
}
#[derive(Default)]
pub struct History {
    pub items: Vec<Entry>,
    pub seen: Option<i64>,
    pub(crate) next: u64,
    pub(crate) store: Option<crate::memory::Store>,
}
impl History {
    pub fn set_recording(
        &mut self,
        enabled: bool,
        change: impl FnOnce() -> i64,
    ) -> Result<(), String> {
        self.seen = enabled.then(change).filter(|c| *c >= 0);
        if enabled && self.seen.is_none() {
            return Err("系统已拒绝剪贴板访问，请检查隐私设置".into());
        }
        Ok(())
    }
    pub fn poll(
        &mut self,
        change: impl Fn() -> i64,
        read: impl FnOnce() -> Option<Content>,
    ) -> Result<bool, String> {
        let Some(seen) = self.seen else {
            return Ok(false);
        };
        let now = change();
        if now < 0 {
            self.seen = None;
            return Err("剪贴板访问被拒，已暂停记录".into());
        }
        if seen == now {
            return Ok(false);
        }
        let data = read();
        if change() != now {
            return Ok(false);
        }
        self.seen = Some(now);
        if let Some(value) = data {
            self.insert(value, false)
        } else {
            Ok(false)
        }
    }
    pub fn insert(&mut self, value: Content, shot: bool) -> Result<bool, String> {
        if self.seen.is_none() {
            return Ok(false);
        }
        if !value.valid() {
            return Err("已跳过空白、过大或无法识别的内容".into());
        }
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        if let Some(index) = self.items.iter().position(|x| x.content.as_ref() == &value) {
            let mut items = self.items.clone();
            let mut old = items.remove(index);
            old.time = time;
            if shot {
                old.kind = "shot"
            }
            items.insert(0, old);
            self.commit(items)?;
            return Ok(true);
        }
        let (text, kind, info, thumb) = match &value {
            Content::Text(s) => (
                Some(s.clone()),
                "text",
                format!("{} 字", s.chars().count()),
                None,
            ),
            Content::Png(data) => {
                let (w, h) = dimensions(data).ok_or("无效图片")?;
                (
                    None,
                    if shot { "shot" } else { "image" },
                    format!("{w} × {h}"),
                    Some(preview(data, 108).ok_or("无效图片")?),
                )
            }
        };
        self.next += 1;
        let mut items = self.items.clone();
        items.insert(
            0,
            Entry {
                id: self.next,
                favorite: false,
                shared: false,
                kind,
                info,
                time,
                text,
                thumb,
                content: Arc::new(value),
            },
        );
        let mut bytes = items.iter().map(|e| e.content.bytes().len()).sum::<usize>();
        while items.len() > 50 || bytes > BUDGET {
            let index = items
                .iter()
                .rposition(|e| !e.favorite)
                .filter(|&i| i > 0)
                .ok_or("收藏已占满容量，请取消部分收藏")?;
            bytes -= items.remove(index).content.bytes().len();
        }
        self.commit(items)?;
        Ok(true)
    }
    pub fn finish(&mut self, id: u64, result: String) -> Result<bool, String> {
        let mut items = self.items.clone();
        if let Some(entry) = items.iter_mut().find(|e| e.id == id && e.text.is_none()) {
            entry.text = Some(result);
            self.commit(items)?;
            return Ok(true);
        }
        Ok(false)
    }
}
