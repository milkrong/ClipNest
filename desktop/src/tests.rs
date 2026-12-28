#[cfg(any(target_os = "linux", all(target_os = "macos", feature = "smoke")))]
use crate::native;
use crate::state::{Model, Preferences};
use clipnest::{
    history::{self, Content, History},
    memory,
};
use std::cell::Cell;
fn line(s: &str) -> Content {
    Content::Text(s.into())
}
fn sample() -> Content {
    Content::Png(include_bytes!("../fixtures/sample.png").to_vec())
}
fn enabled() -> History {
    let mut h = History::default();
    h.set_recording(true, || 7).unwrap();
    h
}

#[test]
fn paused_never_reads_and_resume_skips_existing() {
    let mut h = History::default();
    assert!(!h.poll(|| panic!(), || panic!()).unwrap());
    h.set_recording(true, || 42).unwrap();
    assert!(!h.poll(|| 42, || panic!()).unwrap());
    assert!(h.poll(|| 43, || Some(line("新内容"))).unwrap());
    h.set_recording(false, || panic!()).unwrap();
    assert!(!h.insert(sample(), true).unwrap());
    assert_eq!(h.items.len(), 1);
}
#[test]
fn denied_stops_observing() {
    let mut h = enabled();
    assert!(h.poll(|| -1, || panic!()).is_err());
    assert_eq!(h.seen, None);
    assert!(h.set_recording(true, || -1).is_err());
}
#[test]
fn changes_during_read_are_discarded() {
    let mut h = enabled();
    let counter = Cell::new(8);
    assert!(!h
        .poll(
            || counter.get(),
            || {
                counter.set(9);
                Some(line("stale"))
            }
        )
        .unwrap());
    assert!(h.poll(|| 9, || Some(line("latest"))).unwrap());
    assert_eq!(h.items.len(), 1);
}
#[test]
fn duplicate_moves_to_top_and_limit_applies() {
    let mut h = enabled();
    for n in 0..51 {
        h.insert(line(&n.to_string()), false).unwrap();
    }
    h.insert(line("1"), false).unwrap();
    assert_eq!(h.items.len(), 50);
    assert_eq!(h.items[0].text.as_deref(), Some("1"));
    assert!(!h.items.iter().any(|e| e.text.as_deref() == Some("0")));
}
#[test]
fn oversized_and_invalid_input_is_rejected() {
    let mut h = enabled();
    for v in [
        line(" \n"),
        line(&"x".repeat((1 << 20) + 1)),
        Content::Png(vec![5; 20]),
    ] {
        assert!(h.insert(v, false).is_err())
    }
    assert!(h.items.is_empty());
}
#[test]
fn shot_can_be_copied_as_original_or_ocr() {
    let mut h = enabled();
    h.insert(sample(), false).unwrap();
    h.insert(sample(), true).unwrap();
    assert_eq!(h.items[0].kind, "shot");
    let id = h.items[0].id;
    assert!(h.finish(id, "Pine".into()).unwrap());
    assert_eq!(*h.items[0].payload(false).unwrap(), sample());
    assert_eq!(*h.items[0].payload(true).unwrap(), line("Pine"));
    h.items.clear();
    h.insert(line("next"), false).unwrap();
    assert!(!h.finish(id, "late".into()).unwrap());
}
#[test]
fn memory_saves_only_a_switch() {
    let mut m = Model {
        demo: true,
        ..Default::default()
    };
    m.prefs.restore = Some(true);
    m.start();
    assert!(m.history.seen.is_some());
    m.history.insert(line("private"), false).unwrap();
    m.toggle().unwrap();
    assert_eq!(
        serde_json::to_string(&m.prefs).unwrap(),
        r#"{"restore":false}"#
    );
    m.start();
    assert!(m.history.seen.is_none());
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "Only run under a dedicated Xvfb in a container"]
fn x11_roundtrip() {
    assert_eq!(std::env::var("CLIPNEST_TEST_XVFB").as_deref(), Ok("1"));
    for v in [line("Synthetic · 测试"), sample()] {
        assert!(native::write(&v));
        std::thread::sleep(std::time::Duration::from_millis(180));
        assert_eq!(native::read(), Some(v));
    }
    assert!(native::ocr(sample().bytes())
        .to_lowercase()
        .contains("pine"));
}

#[cfg(all(target_os = "macos", feature = "smoke"))]
#[test]
#[ignore = "Needs a logged-in macOS session"]
fn pasteboard_roundtrip() {
    for v in [line("Synthetic · 测试"), sample()] {
        assert!(native::write(&v));
        assert_eq!(native::read(), Some(v));
    }
}

#[test]
fn persistence_off_revokes_but_keeps_session() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join(memory::FILE);
    let mut h = enabled();
    h.insert(sample(), true).unwrap();
    h.finish(1, "Pine OCR".into()).unwrap();
    h.persist(&file, true).unwrap();
    h.allow_mcp(true).unwrap();
    h.share(1, true).unwrap();
    h.allow_semantic(true).unwrap();
    let restored = History::restore(&file).unwrap();
    assert_eq!(restored.items[0].payload(false).as_deref(), Some(&sample()));
    assert!(restored.mcp() && restored.semantic() && restored.items[0].shared);
    drop(restored);
    h.persist(&file, false).unwrap();
    assert_eq!(h.items.len(), 1);
    assert!(!h.items[0].shared && !h.semantic() && !h.mcp());
    assert!(!memory::Reader::open(&file).unwrap().enabled().unwrap());
    assert!(History::restore(&file).unwrap().items.is_empty());
    h.persist(&file, true).unwrap();
    assert!(!h.mcp());
}
#[test]
fn favorites_survive_automatic_eviction() {
    let mut h = enabled();
    h.insert(line("first"), false).unwrap();
    h.favorite(1, true).unwrap();
    for n in 0..55 {
        h.insert(line(&n.to_string()), false).unwrap();
    }
    assert_eq!(h.items.last().unwrap().id, 1);
    assert_eq!(h.items.len(), 50);
}

#[test]
fn captures_wait_for_confirmation_even_when_recording() {
    let mut m = Model {
        demo: true,
        history: enabled(),
        ..Default::default()
    };
    m.receive_shot(sample()).unwrap();
    let first = m.capture.draft().unwrap().id;
    assert!(m.history.items.is_empty());
    m.cancel_edit(first).unwrap();
    assert!(m.history.items.is_empty());
    m.receive_shot(sample()).unwrap();
    let second = m.capture.draft().unwrap().id;
    assert!(m.finish_edit(first, None).is_err());
    assert!(m.finish_edit(second, Some(vec![1, 2, 3])).is_err());
    assert!(m.history.items.is_empty());
    m.finish_edit(second, None).unwrap();
    assert!(m.capture.draft().is_none());
    assert_eq!(m.history.items.len(), 1);
    assert_eq!(m.history.items[0].kind, "shot");
    assert!(m.finish_edit(second, None).is_err());
}

#[test]
fn edits_preserve_original_and_do_not_inherit_ocr_or_sharing() {
    let mut m = Model {
        demo: true,
        history: enabled(),
        ..Default::default()
    };
    m.history.insert(line("not an image"), false).unwrap();
    assert!(m.edit_history(1).is_err());
    m.history.insert(sample(), false).unwrap();
    m.history.finish(2, "original".into()).unwrap();
    m.history.items[0].shared = true;
    m.edit_history(2).unwrap();
    let id = m.capture.draft().unwrap().id;
    assert!(m.edit_history(2).is_err());
    let png = history::encode(&image::DynamicImage::new_rgba8(90, 40)).unwrap();
    m.finish_edit(id, Some(png)).unwrap();
    let items = &m.history.items;
    assert_eq!(items.len(), 3);
    assert_eq!(items[0].info, "90 × 40");
    assert_eq!(items[0].kind, "image");
    assert!(items[0].text.is_none() && !items[0].shared);
    assert_eq!(items[1].text.as_deref(), Some("original"));
    assert_eq!(items[1].content.as_ref(), &sample());
}

#[test]
fn pause_and_direct_copy_are_independent() {
    let mut m = Model {
        demo: true,
        ..Default::default()
    };
    m.receive_shot(sample()).unwrap();
    let id = m.capture.draft().unwrap().id;
    m.finish_edit(id, None).unwrap();
    assert!(m.history.items.is_empty());
    m.prefs.quick_copy = true;
    m.toggle().unwrap();
    m.receive_shot(sample()).unwrap();
    assert!(m.capture.draft().is_none());
    assert_eq!(m.history.items.len(), 1);
    let old: Preferences = serde_json::from_str(r#"{"restore":true}"#).unwrap();
    assert!(!old.quick_copy && old.restore == Some(true));
}
