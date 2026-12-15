#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::{Content, History};
    #[test]
    fn restart_and_revoke() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("test.db");
        let mut h = History::default();
        h.set_recording(true, || 1).unwrap();
        h.insert(Content::Text("private".into()), false).unwrap();
        h.persist(&file, true).unwrap();
        h.insert(Content::Text("shared".into()), false).unwrap();
        let id = h.items[0].id;
        assert!(h.share(id, true).is_err());
        h.allow_mcp(true).unwrap();
        h.share(id, true).unwrap();
        h.favorite(id, true).unwrap();
        drop(h);
        let mut h = History::restore(&file).unwrap();
        assert_eq!(h.items.len(), 2);
        assert!(h.items[0].favorite);
        let reader = Reader::open(&file).unwrap();
        assert_eq!(reader.recent(false, 10).unwrap().len(), 1);
        assert!(reader.get(id - 1).is_err());
        assert_eq!(reader.get(id).unwrap().text, "shared");
        h.share(id, false).unwrap();
        assert!(reader.get(id).is_err());
        h.share(id, true).unwrap();
        h.allow_mcp(false).unwrap();
        assert!(reader.get(id).is_err());
        h.allow_mcp(true).unwrap();
        assert!(reader.recent(false, 10).unwrap().is_empty());
        h.clear().unwrap();
        assert!(History::restore(&file).unwrap().items.is_empty());
    }
}
