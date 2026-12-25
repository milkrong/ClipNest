//! Translation on this computer with the models of Firefox.
use super::{text, Direction};
use clipnest::download::{self, Part};
use fxtranslate::engine::Engine;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

const ROOT: &str =
    "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models";
/// The model stays in memory this long after its last use.
const IDLE: Duration = Duration::from_secs(60);

const TO_CHINESE: [Part; 3] = [
    Part {
        name: "srcvocab.enzh.spm",
        remote: "ea98c52c-58dc-45d5-af23-38f2b029d020.spm",
        len: 806952,
        digest: "bd9b65504acc6d9726dd281f7defc2adb7c2c22d0688fe2f84697de25197c8c5",
    },
    Part {
        name: "trgvocab.enzh.spm",
        remote: "bddbda68-d4d2-4317-a0a1-119caa47525e.spm",
        len: 772004,
        digest: "aded6993c36e440284d11cec3f6b8aef9c0e43188a772d80be342a713adf223d",
    },
    Part {
        name: "model.enzh.intgemm.alphas.bin",
        remote: "a7ff7d5e-e67e-406c-a34b-a7edea35b10e.bin",
        len: 43849787,
        digest: "4e5accc141373565ddc8fa1565bceaa8d0c3482a82cab8131c719ebcc6c2157c",
    },
];
const TO_ENGLISH: [Part; 2] = [
    Part {
        name: "vocab.zhen.spm",
        remote: "17ff5d42-6d4c-42f8-ad3c-b8042b5bafa7.spm",
        len: 1359697,
        digest: "dff594318ab7d8b7b60b844ab98ebe6b932ae8045fab15235404c787715965b3",
    },
    Part {
        name: "model.zhen.intgemm.alphas.bin",
        remote: "715efbde-c974-4696-981a-83c0c5f82ad5.bin",
        len: 43977787,
        digest: "5cd149601802fc8a18124a1c1306144dbbedc058630c4ddb2d53aa76fa9c7c06",
    },
];

/// The folder of all models below the app's data folder.
pub fn folder(root: &Path) -> PathBuf {
    root.join("translation")
}

fn files(root: &Path, direction: Direction) -> (PathBuf, &'static [Part]) {
    match direction {
        Direction::ToChinese => (folder(root).join("en-zh-2.2"), &TO_CHINESE),
        Direction::ToEnglish => (folder(root).join("zh-en-2.1"), &TO_ENGLISH),
    }
}

pub fn present(root: &Path, direction: Direction) -> bool {
    let (dir, parts) = files(root, direction);
    download::present(&dir, parts)
}

pub fn install(root: &Path, direction: Direction) -> Result<(), String> {
    let (dir, parts) = files(root, direction);
    download::install(&dir, ROOT, parts).map_err(|e| e.to_string())
}

struct Loaded {
    direction: Direction,
    engine: Arc<Engine>,
    used: Instant,
}

/// The model of the last translation.
#[derive(Clone, Default)]
pub struct Offline(Arc<Mutex<Option<Loaded>>>);

impl Offline {
    fn engine(&self, root: &Path, direction: Direction) -> Result<Arc<Engine>, String> {
        let mut slot = self.0.lock().unwrap();
        if let Some(loaded) = slot.as_mut().filter(|l| l.direction == direction) {
            loaded.used = Instant::now();
            return Ok(loaded.engine.clone());
        }
        // Frees the other direction first.
        *slot = None;
        let (dir, parts) = files(root, direction);
        let path = |part: &Part| dir.join(part.name);
        let (source, target, model) = (
            path(&parts[0]),
            path(&parts[parts.len() - 2]),
            path(&parts[parts.len() - 1]),
        );
        let engine = Engine::load_mmapped(&model, &source, &target)
            .map_err(|_| "无法加载翻译模型，请在设置中打开模型目录，删除后重新下载")?;
        let engine = Arc::new(engine);
        *slot = Some(Loaded {
            direction,
            engine: engine.clone(),
            used: Instant::now(),
        });
        drop(slot);
        self.release_when_idle();
        Ok(engine)
    }

    fn release_when_idle(&self) {
        let slot = self.0.clone();
        thread::spawn(move || loop {
            thread::sleep(IDLE / 4);
            let mut slot = slot.lock().unwrap();
            match slot.as_ref() {
                Some(loaded) if loaded.used.elapsed() < IDLE => {}
                _ => {
                    *slot = None;
                    return;
                }
            }
        });
    }

    /// Translates every paragraph, several at a time.
    pub fn translate(
        &self,
        root: &Path,
        direction: Direction,
        paragraphs: &[String],
    ) -> Result<String, String> {
        let engine = self.engine(root, direction)?;
        let workers = thread::available_parallelism()
            .map_or(1, |n| n.get().min(4))
            .min(paragraphs.len().max(1));
        let next = Mutex::new(paragraphs.iter().enumerate());
        let done = Mutex::new(vec![String::new(); paragraphs.len()]);
        thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| loop {
                    let Some((at, paragraph)) = next.lock().unwrap().next() else {
                        return;
                    };
                    let (mark, paragraph) = text::item(paragraph);
                    let result = match direction {
                        Direction::ToChinese => {
                            text::chinese_punctuation(&engine.translate_long(paragraph))
                        }
                        Direction::ToEnglish => {
                            engine.translate_long(&text::space_sentences(paragraph))
                        }
                    };
                    done.lock().unwrap()[at] = format!("{mark}{result}");
                });
            }
        });
        Ok(done.into_inner().unwrap().join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "Downloads about 90 MB of models"]
    fn downloads_and_translates_both_ways() {
        let root = tempfile::tempdir().unwrap();
        let offline = Offline::default();
        for (direction, source, expected) in [
            (Direction::ToChinese, "Save changes", "保存"),
            (Direction::ToEnglish, "无法保存文件。请重试。", "again"),
        ] {
            assert!(!present(root.path(), direction));
            install(root.path(), direction).unwrap();
            assert!(present(root.path(), direction));
            let result = offline
                .translate(root.path(), direction, &[source.into(), source.into()])
                .unwrap();
            assert!(result.contains(expected), "{result}");
            assert_eq!(result.lines().count(), 2);
        }
    }
}
