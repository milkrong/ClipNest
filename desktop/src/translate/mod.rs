//! Translating recognized text between Chinese and English.
mod offline;
mod online;
mod text;

pub use offline::{folder, Offline};
pub use online::Online;

use crate::{
    native,
    state::{Core, Event, Model},
};
use std::{path::PathBuf, sync::Arc, thread};

/// Longer texts are cut, so a slip cannot start minutes of work.
pub const LIMIT: usize = 20_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    ToChinese,
    ToEnglish,
}

impl Direction {
    pub const ALL: [Self; 2] = [Self::ToChinese, Self::ToEnglish];

    pub const fn label(self) -> &'static str {
        match self {
            Self::ToChinese => "英译中",
            Self::ToEnglish => "中译英",
        }
    }

    pub const fn reversed(self) -> Self {
        match self {
            Self::ToChinese => Self::ToEnglish,
            Self::ToEnglish => Self::ToChinese,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Progress {
    /// Recognizing the text of a new screenshot.
    Reading,
    /// The offline model has to be downloaded, which the user decides.
    Missing,
    Downloading,
    Working,
    Done(String),
    Failed(String),
}

/// The text on the translation page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Translation {
    /// Changes when another text is opened.
    pub page: u64,
    /// Changes with every attempt. Results of earlier ones are dropped.
    run: u64,
    pub source: String,
    /// The text was longer than `LIMIT`.
    pub cut: bool,
    pub direction: Direction,
    pub online: bool,
    pub progress: Progress,
}

impl Model {
    fn open_translation(&mut self, progress: Progress) -> u64 {
        self.translation_run += 1;
        self.translation = Some(Translation {
            page: self.translation_run,
            run: self.translation_run,
            source: String::new(),
            cut: false,
            direction: Direction::ToChinese,
            online: self.online.enabled,
            progress,
        });
        self.translation_run
    }

    /// Changing consent, credentials or the destination invalidates the run,
    /// even if the previous configuration is restored before OCR completes.
    pub fn replace_online(&mut self, online: Online) {
        if self.online == online {
            return;
        }
        self.online = online;
        if let Some(t) = self.translation.as_mut().filter(|t| t.online) {
            self.translation_run += 1;
            t.run = self.translation_run;
            if matches!(t.progress, Progress::Reading | Progress::Working) {
                t.progress =
                    Progress::Failed("在线翻译设置已更改，任务已取消。请重新选择原文。".into());
            }
        }
    }

    /// The translation, unless it was closed or started again since `run`.
    fn attempt(&mut self, run: u64) -> Option<&mut Translation> {
        self.translation.as_mut().filter(|t| t.run == run)
    }
}

impl Core {
    /// Recognizes and translates a new screenshot, which is not kept.
    pub fn translate_shot(self: &Arc<Self>, png: &[u8]) {
        let run = self.lock().open_translation(Progress::Reading);
        self.send(Event::Show);
        self.update();
        let source = if self.lock().demo {
            "Pine notes\nThe cover uses the title in bold and the body text at 16 points.".into()
        } else {
            native::ocr(png)
        };
        self.set_source(run, &source);
    }

    /// Opens the page for text that is already known.
    pub fn translate_text(self: &Arc<Self>, source: &str) {
        let run = self.lock().open_translation(Progress::Working);
        self.set_source(run, source);
    }

    fn set_source(self: &Arc<Self>, run: u64, source: &str) {
        let cut = source.chars().nth(LIMIT).is_some();
        let source: String = source.chars().take(LIMIT).collect();
        let source = text::paragraphs(&source).join("\n");
        self.start(Some(run), |translation| {
            if source.is_empty() {
                translation.progress =
                    Progress::Failed("没有识别到文字，请放大内容或重新框选".into());
            }
            translation.direction = text::detect(&source);
            translation.source = source;
            translation.cut = cut;
        });
    }

    /// Starts another attempt after `change`.
    pub fn translate_again(self: &Arc<Self>, change: impl FnOnce(&mut Translation)) {
        self.start(None, change);
    }

    /// Does nothing if `after` is given and no longer the current attempt.
    fn start(self: &Arc<Self>, after: Option<u64>, change: impl FnOnce(&mut Translation)) {
        let mut m = self.lock();
        let run = m.translation_run + 1;
        let root = m.root.clone();
        let demo = m.demo;
        let online = m.online.clone();
        let Some(translation) = m
            .translation
            .as_mut()
            .filter(|t| after.is_none_or(|after| t.run == after))
        else {
            return;
        };
        change(translation);
        translation.run = run;
        let empty = translation.source.is_empty();
        let missing = !translation.online
            && !demo
            && !root
                .as_ref()
                .is_some_and(|root| offline::present(root, translation.direction));
        if !empty {
            translation.progress = if missing {
                Progress::Missing
            } else {
                Progress::Working
            };
        }
        let job = translation.clone();
        m.translation_run = run;
        drop(m);
        self.update();
        if empty || missing {
            return;
        }
        let core = self.clone();
        thread::spawn(move || {
            let result = if demo {
                Ok("松林手记\n封面标题使用粗体，正文为 16 磅。".into())
            } else if job.online {
                core.translate_online(&online, &job)
            } else {
                core.translate_offline(root, &job)
            };
            core.report(
                run,
                match result {
                    Ok(text) => Progress::Done(text),
                    Err(e) => Progress::Failed(e),
                },
            );
        });
    }

    fn translate_online(&self, service: &Online, job: &Translation) -> Result<String, String> {
        service.translate(job.direction, &job.source, || {
            let m = self.lock();
            m.online.enabled
                && m.online == *service
                && m.translation.as_ref().is_some_and(|t| {
                    t.run == job.run && t.online && t.progress == Progress::Working
                })
        })
    }

    fn translate_offline(
        &self,
        root: Option<PathBuf>,
        job: &Translation,
    ) -> Result<String, String> {
        let root = root.ok_or("本次会话无模型目录")?;
        let paragraphs: Vec<String> = job.source.lines().map(str::to_owned).collect();
        self.offline.translate(&root, job.direction, &paragraphs)
    }

    fn report(&self, run: u64, progress: Progress) {
        if let Some(translation) = self.lock().attempt(run) {
            translation.progress = progress;
        }
        self.update();
    }

    /// Downloads the model of the open translation, then translates.
    pub fn download_model(self: &Arc<Self>) -> Result<(), String> {
        let mut m = self.lock();
        let root = m.root.clone().ok_or("本次会话无模型目录")?;
        let translation = m.translation.as_mut().ok_or("译文已关闭")?;
        if translation.progress == Progress::Downloading {
            return Ok(());
        }
        translation.progress = Progress::Downloading;
        let (run, direction) = (translation.run, translation.direction);
        drop(m);
        self.update();
        let core = self.clone();
        thread::spawn(move || {
            let result = {
                // One download at a time. A second one finds the files complete.
                let _turn = core.downloading.lock().unwrap();
                offline::install(&root, direction)
            };
            match result {
                Err(e) => core.report(run, Progress::Failed(e)),
                Ok(()) => {
                    core.start(Some(run), |_| {});
                    // Settings show which models are here.
                    core.update();
                }
            }
        });
        Ok(())
    }

    pub fn save_online(&self, online: Online) -> Result<(), String> {
        let mut m = self.lock();
        let mut online = online.with_key_of(&m.online).checked()?;
        online.enabled = m.online.enabled;
        if !m.demo {
            online.save(&m.online_path())?;
        }
        m.replace_online(online);
        drop(m);
        self.update();
        Ok(())
    }
}

/// Which offline models are on this computer.
pub fn installed(root: Option<&PathBuf>) -> [(Direction, bool); 2] {
    Direction::ALL.map(|d| (d, root.is_some_and(|root| offline::present(root, d))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Action;
    use std::{
        net::TcpListener,
        time::{Duration, Instant},
    };

    #[test]
    fn a_queued_request_is_still_cancelled_after_consent_is_restored() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let service = Online {
            enabled: true,
            url: format!("http://{}/v1", listener.local_addr().unwrap()),
            model: "test".into(),
            key: String::new(),
        };
        let mut model = Model {
            online: service.clone(),
            ..Default::default()
        };
        let run = model.open_translation(Progress::Working);
        let job = model.attempt(run).unwrap();
        job.source = "queued text".into();
        let job = job.clone();
        model.replace_online(Online {
            enabled: false,
            ..service.clone()
        });
        model.replace_online(service.clone());
        let (events, _) = futures_channel::mpsc::unbounded();
        let core = Core::new(model, events, None);
        let result = core.translate_online(&service, &job);
        assert!(result.unwrap_err().contains("已取消"));
        assert!(listener.accept().is_err());
        core.report(run, Progress::Done("late reply".into()));
        assert!(matches!(
            core.lock().translation.as_ref().unwrap().progress,
            Progress::Failed(_)
        ));
    }

    #[test]
    fn pending_ocr_cannot_send_after_online_settings_change() {
        for change in ["disable", "replace", "re-enable"] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let dir = tempfile::tempdir().unwrap();
            let online = Online {
                enabled: true,
                url: format!("http://{}/v1", listener.local_addr().unwrap()),
                model: "test".into(),
                key: String::new(),
            };
            let model = Model {
                path: dir.path().join("startup.json"),
                online: online.clone(),
                ..Default::default()
            };
            let (events, _) = futures_channel::mpsc::unbounded();
            let core = Core::new(model, events, None);
            let run = core.lock().open_translation(Progress::Reading);
            if change == "replace" {
                core.save_online(Online {
                    url: format!("{}/other", online.url),
                    ..online
                })
                .unwrap();
            } else {
                core.perform(Action::Online(false)).unwrap();
                if change == "re-enable" {
                    core.perform(Action::Online(true)).unwrap();
                }
            }
            core.set_source(run, "private test text");
            let start = Instant::now();
            while Arc::strong_count(&core) > 1 {
                assert!(listener.accept().is_err(), "{change}: unexpected request");
                assert!(start.elapsed() < Duration::from_secs(5));
                thread::sleep(Duration::from_millis(5));
            }
            assert!(listener.accept().is_err(), "{change}");
            assert!(matches!(
                core.lock().translation.as_ref().unwrap().progress,
                Progress::Failed(_)
            ));
        }
    }
}
