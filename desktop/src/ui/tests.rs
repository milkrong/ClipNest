//! Drives the real panel in a headless window with sample data.
use super::{editor::Editor, Panel};
use crate::{
    cast::{Area, Cast, Saved, Target},
    edit::Edit,
    state::{self, Action, Core, Event, Shared},
    translate::{Direction, Online, Progress, Translation},
};
use clipnest::history::{self, Content};
use futures_channel::mpsc::{unbounded, UnboundedReceiver};
use gpui_kit::{
    component::Root,
    point, px, size,
    test::{TestEventExt as _, TestWindowExt as _},
    App, AppContext as _, Entity, MouseButton, TestAppContext, VisualTestContext, Window,
};
use std::{
    sync::mpsc::channel,
    time::{Duration, Instant},
};

const SAMPLE: &[u8] = include_bytes!("../../fixtures/sample.png");
const FULL: (u32, u32) = (1640, 776);

/// A shortcut with Command on macOS and Control elsewhere.
fn secondary(key: &str) -> String {
    let modifier = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    format!("{modifier}-{key}")
}

struct Fixture<'a> {
    core: Shared,
    events: UnboundedReceiver<Event>,
    panel: Entity<Panel>,
    cx: &'a mut VisualTestContext,
}

impl<'a> Fixture<'a> {
    fn new(cx: &'a mut TestAppContext, prepare: impl FnOnce(&mut state::Model)) -> Self {
        let mut model = state::demo().unwrap();
        prepare(&mut model);
        let (sender, events) = unbounded();
        let core = Core::new(model, sender, None);
        cx.update(|cx| {
            gpui_kit::init(cx);
            super::init(cx);
        });
        let mut panel = None;
        let shared = core.clone();
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| Panel::new(shared, window, cx));
            panel = Some(view.clone());
            Root::new(view, window, cx)
        });
        cx.simulate_resize(size(px(600.), px(370.)));
        let mut fixture = Self {
            core,
            events,
            panel: panel.unwrap(),
            cx,
        };
        fixture.settle();
        fixture
    }

    /// Finishes background work and delivers events as the shell would.
    fn settle(&mut self) -> Vec<Event> {
        let mut seen = Vec::new();
        loop {
            self.cx.run_until_parked();
            let mut changed = false;
            while let Ok(event) = self.events.try_recv() {
                changed |= event == Event::Changed;
                seen.push(event);
            }
            if !changed {
                break;
            }
            let panel = self.panel.clone();
            self.with(|window, cx| panel.update(cx, |panel, cx| panel.reload(window, cx)));
        }
        self.with(|window, cx| window.render_frame(cx));
        seen
    }

    fn with<R>(&mut self, run: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        self.cx.update(run)
    }

    fn click(&mut self, id: &'static str) -> Vec<Event> {
        self.with(|window, cx| window.click(id, cx));
        self.settle()
    }

    fn press(&mut self, key: &str) -> Vec<Event> {
        self.with(|window, cx| window.press(key, cx));
        self.settle()
    }

    fn input(&mut self, text: &str) {
        self.with(|window, cx| window.input(text, cx));
        self.settle();
    }

    fn has(&mut self, id: &'static str) -> bool {
        self.with(|window, _| window.try_find(id).is_some())
    }

    fn checked(&mut self, id: &'static str) -> Option<bool> {
        self.with(|window, _| window.find(id).checked())
    }

    fn rows(&mut self) -> Vec<u64> {
        let ids: Vec<u64> = self
            .core
            .lock()
            .history
            .items
            .iter()
            .map(|e| e.id)
            .collect();
        self.with(|window, _| {
            ids.into_iter()
                .filter(|id| window.try_find(("row", *id)).is_some())
                .collect()
        })
    }

    fn current(&mut self) -> Option<u64> {
        let rows = self.rows();
        self.with(|window, _| {
            rows.into_iter()
                .find(|id| window.find(("row", *id)).selected() == Some(true))
        })
    }

    fn shoot(&mut self) {
        let shot = Content::Png(SAMPLE.to_vec());
        self.core.lock().receive_shot(shot).unwrap();
        self.core.update();
        self.settle();
    }

    fn editor(&mut self) -> Entity<Editor> {
        let panel = self.panel.clone();
        self.with(|_, cx| panel.read(cx).editor().expect("the editor is open"))
    }

    fn editing(&self) -> bool {
        self.core.lock().capture.draft().is_some()
    }

    /// Drags across the canvas between positions given as fractions of it.
    fn drag(&mut self, from: (f32, f32), to: (f32, f32)) {
        self.with(|window, cx| {
            let canvas = window.find("canvas").bounds();
            let at = |(x, y): (f32, f32)| {
                canvas.origin + point(canvas.size.width * x, canvas.size.height * y)
            };
            window.pointer_down(at(from), MouseButton::Left, cx);
            window.pointer_move(at(to), Some(MouseButton::Left), cx);
            window.pointer_up(at(to), MouseButton::Left, cx);
        });
        self.settle();
    }

    fn edits(&mut self) -> Vec<Edit> {
        let editor = self.editor();
        self.with(|_, cx| editor.read(cx).edits().to_vec())
    }

    fn visible(&mut self) -> (u32, u32) {
        let editor = self.editor();
        self.with(|_, cx| editor.read(cx).visible_area().pixels())
    }

    fn newest(&self) -> image::RgbaImage {
        let model = self.core.lock();
        history::decode(model.history.items[0].content.bytes())
            .unwrap()
            .into_rgba8()
    }
}

#[gpui_kit::test]
fn searches_filters_and_copies_from_the_keyboard(cx: &mut TestAppContext) {
    let mut ui = Fixture::new(cx, |_| {});
    assert_eq!(ui.rows().len(), 5);
    assert_eq!(ui.current(), Some(5));
    // Typing goes to the search field without clicking it first.
    ui.input("封面");
    assert_eq!(ui.rows(), [4]);
    ui.input("没有");
    assert!(ui.rows().is_empty() && ui.has("show-all"));
    assert_eq!(ui.press("escape"), []);
    assert_eq!(ui.rows().len(), 5);

    ui.press("down");
    ui.press("down");
    assert_eq!(ui.current(), Some(3));
    ui.press("up");
    assert_eq!(ui.current(), Some(4));
    assert_eq!(ui.press("enter"), [Event::Hide]);
    // Opening again starts from the top.
    assert_eq!(ui.current(), Some(5));
    assert_eq!(ui.press("escape"), [Event::Hide]);
}

#[gpui_kit::test]
fn double_click_copies_and_single_click_selects(cx: &mut TestAppContext) {
    let mut ui = Fixture::new(cx, |_| {});
    ui.with(|window, cx| window.click(("row", 2u64), cx));
    assert_eq!(ui.settle(), []);
    assert_eq!(ui.current(), Some(2));
    ui.with(|window, cx| window.double_click(("row", 2u64), cx));
    assert!(ui.settle().contains(&Event::Hide));
}

#[gpui_kit::test]
fn the_smallest_window_keeps_every_control_in_reach(cx: &mut TestAppContext) {
    let mut ui = Fixture::new(cx, |m| {
        m.history.finish(5, "Pine".into()).unwrap();
    });
    let room = size(px(460.), px(300.));
    ui.cx.simulate_resize(room);
    ui.settle();
    let fits = |ui: &mut Fixture, ids: &[&'static str]| {
        for id in ids {
            let bounds = ui.with(|window, _| window.find(*id).bounds());
            assert!(
                bounds.left() >= px(0.)
                    && bounds.right() <= room.width
                    && bounds.bottom() <= room.height,
                "{id} is outside the window: {bounds:?}"
            );
        }
    };
    fits(
        &mut ui,
        &[
            "全部",
            "收藏",
            "search",
            "capture",
            "cast",
            "settings",
            "favorite",
            "remove",
            "record",
            "edit",
            "copy-text",
            "copy",
        ],
    );
    assert!(ui.with(|window, _| window.find("picture").bounds().size.height) >= px(50.));
    ui.shoot();
    fits(
        &mut ui,
        &[
            "箭头", "裁切", "undo", "redo", "canvas", "zoom-in", "cancel", "finish",
        ],
    );
}

#[gpui_kit::test]
fn resizing_the_window_refits_the_canvas(cx: &mut TestAppContext) {
    let mut ui = Fixture::new(cx, |_| {});
    ui.shoot();
    let width = |ui: &mut Fixture| ui.with(|w, _| w.find("canvas").bounds().size.width);
    let before = width(&mut ui);
    for (room, smaller) in [((460., 300.), true), ((600., 370.), false)] {
        ui.cx.simulate_resize(size(px(room.0), px(room.1)));
        // The stage is measured in one frame and applied in the next.
        ui.with(|window, cx| {
            window.render_frame(cx);
            window.simulate_next_frame(cx);
        });
        ui.settle();
        assert_eq!(width(&mut ui) < before, smaller);
    }
    assert_eq!(width(&mut ui), before);
}

#[gpui_kit::test]
fn settings_change_state_and_clearing_asks_first(cx: &mut TestAppContext) {
    let mut ui = Fixture::new(cx, |_| {});
    ui.click("record");
    assert!(!ui.core.recording());
    ui.click("settings");
    ui.cx.simulate_resize(size(px(600.), px(1200.)));
    ui.settle();
    assert_eq!(ui.checked("edit-after-capture"), Some(true));
    ui.click("edit-after-capture");
    assert!(ui.core.lock().prefs.quick_copy);
    ui.click("system-sound");
    assert!(ui.core.lock().prefs.sound.system && !ui.core.lock().prefs.sound.microphone);
    ui.click("remember");
    assert_eq!(ui.core.lock().prefs.restore, Some(false));
    // Demo mode never offers login items or storage.
    assert_eq!(ui.with(|w, _| w.find("login").disabled()), Some(true));
    assert_eq!(ui.with(|w, _| w.find("persist").disabled()), Some(true));

    // The last row can be reached in a small window.
    ui.cx.simulate_resize(size(px(600.), px(370.)));
    ui.settle();
    ui.with(|window, cx| {
        let delta = gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-2000.)));
        window.scroll("edit-after-capture", delta, cx);
    });
    ui.settle();
    ui.click("clear");
    ui.press("escape");
    assert!(ui.has("persist"), "Escape returns to settings");
    assert_eq!(ui.core.lock().history.items.len(), 5);
    ui.click("clear");
    ui.click("confirm");
    assert!(ui.core.lock().history.items.is_empty());
    // With nothing recorded and recording paused, the panel offers to start.
    ui.click("start");
    assert!(ui.core.recording());
}

#[gpui_kit::test]
fn a_saved_recording_is_offered_until_dismissed(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("录屏.mp4");
    let mut ui = Fixture::new(cx, |_| {});
    assert_eq!(ui.click("cast"), [Event::Cast]);
    // Demo mode explains why nothing is recorded.
    assert!(!ui.core.begin_cast());
    assert!(ui.settle().contains(&Event::Show));
    assert!(ui.core.lock().notice.contains("演示模式"));
    ui.core.perform(Action::Dismiss).unwrap();

    ui.core.lock().saved = Some(Saved {
        path: path.clone(),
        length: Duration::from_secs(65),
        bytes: 3_440_000,
    });
    ui.core.update();
    ui.settle();
    assert!(ui.has("play-cast") && ui.has("reveal-cast"));
    // The file was moved in the meantime.
    ui.click("play-cast");
    let panel = ui.panel.clone();
    assert!(ui.with(|_, cx| panel.read(cx).error.contains("已移走")));
    ui.click("dismiss-cast");
    assert!(!ui.has("play-cast"));
    assert!(ui.core.lock().saved.is_none());
}

#[gpui_kit::test]
fn a_running_recording_can_be_stopped_and_delays_quitting(cx: &mut TestAppContext) {
    let mut ui = Fixture::new(cx, |_| {});
    let area = Area {
        x: 0,
        y: 0,
        width: 640,
        height: 480,
    };
    let running = |stop| Cast::Running {
        since: Instant::now(),
        target: Target { area, screen: area },
        stop,
    };
    let (stop, stopped) = channel();
    ui.core.lock().cast = running(stop);
    assert!(!ui.core.begin_cast(), "the same shortcut stops it");
    assert!(stopped.try_recv().is_ok());
    ui.settle();
    assert_eq!(ui.with(|w, _| w.find("cast").disabled()), Some(true));

    let (stop, stopped) = channel();
    ui.core.lock().cast = running(stop);
    assert!(ui.core.quit_after_cast());
    assert!(stopped.try_recv().is_ok());
    ui.core.lock().cast = Cast::Idle;
    assert!(!ui.core.quit_after_cast());
}

#[gpui_kit::test]
fn storage_help_and_sharing_need_explicit_steps(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("path with spaces");
    std::fs::create_dir(&dir).unwrap();
    let mut ui = Fixture::new(cx, |m| m.root = Some(dir.clone()));
    ui.cx.simulate_resize(size(px(600.), px(1200.)));
    ui.settle();
    ui.click("settings");
    assert!(!ui.has("mcp"));
    ui.click("persist");
    assert!(!ui.core.lock().history.persistent());
    ui.click("confirm");
    assert_eq!(ui.checked("persist"), Some(true));

    // The model, its files and the local folder are shown before any download.
    ui.click("model-help");
    let value = |ui: &mut Fixture, id: &'static str| {
        ui.with(|w, _| w.find(id).value().unwrap_or_default().to_owned())
    };
    let files = value(&mut ui, "model-files");
    for file in ["config.json", "tokenizer.json", "model.safetensors"] {
        assert!(files.contains(file));
    }
    let model = dir.join(clipnest::embedding::DIRECTORY);
    assert_eq!(value(&mut ui, "model-dir"), model.display().to_string());
    assert_eq!(
        value(&mut ui, "model-url"),
        clipnest::embedding::model_page()
    );

    ui.click("mcp");
    ui.click("back");
    ui.press("down");
    ui.click("favorite");
    let shared = |ui: &Fixture| ui.core.lock().history.items[1].shared;
    assert!(ui.core.lock().history.items[1].favorite && !shared(&ui));
    ui.click("share");
    assert!(!shared(&ui), "sharing asks first");
    ui.click("confirm");
    assert!(shared(&ui));
    ui.click("share");
    assert!(!shared(&ui), "revoking is immediate");

    ui.click("settings");
    ui.click("persist");
    ui.click("confirm");
    assert_eq!(ui.checked("persist"), Some(false));
    assert!(!ui.core.lock().history.mcp());
}

#[gpui_kit::test]
fn a_new_capture_waits_for_confirmation(cx: &mut TestAppContext) {
    let mut ui = Fixture::new(cx, |m| m.history.clear().unwrap());
    ui.shoot();
    assert!(ui.editing() && ui.core.lock().history.items.is_empty());
    // Enter copies the untouched original.
    ui.press("enter");
    assert!(!ui.editing());
    let saved = ui.core.lock().history.items[0].content.clone();
    assert_eq!(saved.bytes(), SAMPLE);

    ui.shoot();
    ui.press("escape");
    assert!(!ui.editing(), "nothing to lose, so nothing is asked");
    assert_eq!(ui.core.lock().history.items.len(), 1);
}

#[gpui_kit::test]
fn discarding_marks_asks_first(cx: &mut TestAppContext) {
    let mut ui = Fixture::new(cx, |_| {});
    ui.shoot();
    ui.drag((0.4, 0.3), (0.6, 0.2));
    ui.press("escape");
    assert!(ui.editing() && ui.has("keep"));
    // Enter takes the safe choice.
    ui.press("enter");
    ui.cx.executor().advance_clock(Duration::from_secs(1));
    ui.settle();
    assert_eq!(ui.edits().len(), 1);
    ui.click("cancel");
    ui.click("discard");
    assert!(!ui.editing());
    assert_eq!(ui.core.lock().history.items.len(), 5);
}

#[gpui_kit::test]
fn every_tool_reaches_the_exported_image(cx: &mut TestAppContext) {
    let mut ui = Fixture::new(cx, |m| m.history.clear().unwrap());
    ui.shoot();
    assert_eq!(ui.visible(), FULL);
    ui.click("矩形");
    ui.drag((0.045, 0.335), (0.70, 0.535));
    ui.click("箭头");
    ui.drag((0.81, 0.68), (0.72, 0.49));
    ui.click("画笔");
    ui.drag((0.08, 0.58), (0.3, 0.60));
    ui.click("椭圆");
    ui.drag((0.05, 0.10), (0.47, 0.25));
    ui.click("遮挡");
    ui.drag((0.05, 0.71), (0.36, 0.84));

    ui.click("文字");
    ui.click("大");
    ui.drag((0.66, 0.705), (0.66, 0.705));
    ui.input("标题加粗");
    assert_eq!(ui.edits().len(), 5, "the label is still pending");
    ui.press("enter");
    assert_eq!(ui.edits().len(), 6);

    // Marks stay in place when a zoomed crop is undone and redone.
    ui.click("zoom-in");
    ui.click("裁切");
    ui.drag((0.6, 0.5), (0.03, 0.03));
    ui.click("apply");
    let cropped = ui.visible();
    assert_ne!(cropped, FULL);
    ui.click("undo");
    assert_eq!(ui.visible(), FULL);
    ui.click("redo");
    assert_eq!(ui.visible(), cropped);
    ui.press(&secondary("z"));
    ui.press(&secondary("shift-z"));
    assert_eq!(ui.visible(), cropped);
    ui.press(&secondary("z"));

    ui.press(&secondary("enter"));
    assert!(!ui.editing());
    let image = ui.newest();
    assert_eq!(image.dimensions(), FULL);
    let pixel =
        |x: f32, y: f32| image.get_pixel((x * FULL.0 as f32) as u32, (y * FULL.1 as f32) as u32);
    assert_eq!(pixel(0.17, 0.8).0, [23, 25, 28, 255]);
    let red = |x: f32, y: f32, w: f32, h: f32| {
        let (x, y) = ((x * FULL.0 as f32) as u32, (y * FULL.1 as f32) as u32);
        let (w, h) = ((w * FULL.0 as f32) as u32, (h * FULL.1 as f32) as u32);
        image::imageops::crop_imm(&image, x, y, w, h)
            .to_image()
            .pixels()
            .any(|p| p.0[0] > 200 && p.0[1] < 100 && p.0[2] < 120)
    };
    assert!(red(0.02, 0.32, 0.7, 0.05), "rectangle");
    assert!(red(0.74, 0.5, 0.06, 0.15), "arrow");
    assert!(red(0.06, 0.57, 0.26, 0.05), "stroke");
    assert!(red(0.02, 0.08, 0.5, 0.2), "ellipse");
    assert!(red(0.66, 0.70, 0.3, 0.16), "label");
}

#[gpui_kit::test]
fn editing_history_adds_a_copy(cx: &mut TestAppContext) {
    let mut ui = Fixture::new(cx, |_| {});
    ui.click("edit");
    ui.click("裁切");
    ui.drag((0.25, 0.25), (0.75, 0.75));
    ui.press("enter");
    assert!(ui.editing(), "Enter applies the crop first");
    ui.press("enter");
    let model = ui.core.lock();
    assert_eq!(model.history.items.len(), 6);
    assert_ne!(model.history.items[0].info, "1640 × 776");
    assert_eq!(model.history.items[1].content.bytes(), SAMPLE);
}

/// Waits for a translation, which runs on its own thread.
fn translated(ui: &mut Fixture, done: impl Fn(&Progress) -> bool) -> Translation {
    let start = Instant::now();
    loop {
        ui.settle();
        // What the page shows, which follows the state shortly after.
        let panel = ui.panel.clone();
        let translation = ui.with(|_, cx| panel.read(cx).data.translation.clone());
        let translation = translation.unwrap();
        if done(&translation.progress) {
            return translation;
        }
        assert!(start.elapsed() < Duration::from_secs(10), "{translation:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[gpui_kit::test]
fn text_is_translated_and_copied(cx: &mut TestAppContext) {
    let mut ui = Fixture::new(cx, |_| {});
    let events = ui.click("translate-shot");
    assert!(events.contains(&Event::Translate));
    let count = ui.core.lock().history.items.len();
    ui.core.translate_shot(SAMPLE);
    translated(&mut ui, |p| matches!(p, Progress::Done(_)));
    assert_eq!(
        ui.core.lock().history.items.len(),
        count,
        "the screenshot is not kept"
    );
    assert_ne!(
        ui.with(|w, _| w.find("copy-translation").disabled()),
        Some(true)
    );
    ui.click("back");
    assert!(ui.core.lock().translation.is_none());

    // The first entry is a picture, the second one is text.
    ui.press("down");
    ui.click("translate");
    let first = translated(&mut ui, |p| matches!(p, Progress::Done(_)));
    assert_eq!(first.direction, Direction::ToEnglish);
    ui.click("reverse");
    let second = translated(&mut ui, |p| matches!(p, Progress::Done(_)));
    assert_eq!(second.direction, Direction::ToChinese);
    assert_eq!(second.source, first.source);
    let events = ui.press("enter");
    assert!(events.contains(&Event::Hide), "Enter copies and hides");
    ui.press("escape");
    assert!(!ui.has("reverse"));
}

#[gpui_kit::test]
fn a_model_is_downloaded_only_after_asking(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().to_owned();
    let mut ui = Fixture::new(cx, |m| {
        m.demo = false;
        m.path = dir.join("startup.json");
        m.root = Some(dir.clone());
    });
    ui.core.translate_text("Save changes?");
    let page = translated(&mut ui, |p| *p == Progress::Missing);
    assert!(!page.online);
    assert!(ui.has("download-translator"));
    assert_eq!(
        ui.with(|w, _| w.find("copy-translation").disabled()),
        Some(true)
    );
    assert!(!dir.join("translation").exists(), "nothing was fetched");
    ui.core.translate_text(" \n ");
    let empty = translated(&mut ui, |p| matches!(p, Progress::Failed(_)));
    assert!(empty.source.is_empty());
    assert!(!ui.has("retry"), "there is nothing to try again");
    ui.core.translate_text(&"word ".repeat(10_000));
    assert!(translated(&mut ui, |p| *p == Progress::Missing).cut);
}

#[gpui_kit::test]
fn the_online_service_is_opt_in(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().to_owned();
    let mut ui = Fixture::new(cx, |m| {
        m.demo = false;
        m.path = dir.join("startup.json");
        m.root = Some(dir.clone());
    });
    ui.cx.simulate_resize(size(px(600.), px(1400.)));
    ui.settle();
    ui.click("settings");
    assert_eq!(ui.with(|w, _| w.find("online").disabled()), Some(true));
    ui.click("service");
    let mut fill = |id: &'static str, text: &str| {
        ui.click(id);
        ui.input(text);
    };
    // Nothing listens on this port.
    fill("service-url", "http://127.0.0.1:9/v1");
    fill("service-model", "test-model");
    fill("service-key", "secret-key");
    ui.click("service-save");
    assert!(ui.core.lock().online.ready());
    assert!(!ui.core.lock().online.enabled, "saving does not turn it on");
    assert_eq!(ui.checked("online"), Some(false));
    let shown = format!("{:?}", ui.core.snapshot().service);
    assert_eq!(shown, r#"Some("127.0.0.1")"#);

    ui.core.translate_text("Hello");
    assert!(!translated(&mut ui, |p| *p == Progress::Missing).online);
    ui.click("back");
    ui.click("settings");
    ui.click("online");
    assert!(ui.core.lock().online.enabled);
    let stored = Online::load(&dir.join("translate.json"));
    assert!(stored.enabled && stored.key == "secret-key");

    // A failure asks what to do instead of changing the engine.
    ui.core.translate_text("Hello");
    let failed = translated(&mut ui, |p| matches!(p, Progress::Failed(_)));
    assert!(failed.online && ui.has("retry"));
    ui.click("use-offline");
    assert!(!translated(&mut ui, |p| *p == Progress::Missing).online);
}

#[gpui_kit::test]
fn reopening_restores_the_same_translation_until_copied(cx: &mut TestAppContext) {
    let mut ui = Fixture::new(cx, |_| {});
    ui.core.translate_text("hello");
    let mut result = translated(&mut ui, |p| matches!(p, Progress::Done(_)));
    let done = result.progress.clone();
    let panel = ui.panel.clone();
    for progress in [Progress::Working, Progress::Downloading, done] {
        result.progress = progress;
        ui.core.lock().translation = Some(result.clone());
        ui.with(|window, cx| panel.update(cx, |panel, cx| panel.opened(window, cx)));
        ui.settle();
        assert!(ui.has("copy-translation"));
        assert_eq!(ui.core.lock().translation.as_ref(), Some(&result));
    }
    ui.click("copy-translation");
    assert!(ui.core.lock().translation.is_none());
    ui.with(|window, cx| panel.update(cx, |panel, cx| panel.opened(window, cx)));
    ui.settle();
    assert!(!ui.has("copy-translation"));
}
