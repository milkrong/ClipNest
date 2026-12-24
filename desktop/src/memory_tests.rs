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

#[test]
fn semantic_access_and_late_jobs() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(FILE);
    let mut h = History::default();
    h.set_recording(true, || 0).unwrap();
    h.persist(&file, true).unwrap();
    h.allow_semantic(true).unwrap();
    h.allow_mcp(true).unwrap();
    let mut a = vec![0u8; 2048];
    a[..4].copy_from_slice(&1f32.to_le_bytes());
    let mut b = vec![0u8; 2048];
    b[4..8].copy_from_slice(&1f32.to_le_bytes());
    for (i, s) in ["口令", "苹果", "饼干"].into_iter().enumerate() {
        h.insert(Content::Text(s.into()), false).unwrap();
        let (id, body) = h.pending().unwrap().unwrap();
        if i > 0 {
            h.share(id, true).unwrap();
        }
        h.vector(id, &body, if i == 2 { &b } else { &a }).unwrap();
    }
    let reader = Reader::open(&file).unwrap();
    assert_eq!(
        reader.search("水果", false, 5, Some(&a)).unwrap()[0].text,
        "苹果"
    );
    assert_eq!(reader.search("苹果", false, 5, None).unwrap().len(), 1);
    assert!(reader.search("口令", false, 5, None).unwrap().is_empty());
    assert!(reader.search("水果", true, 5, Some(&a)).unwrap().is_empty());
    assert_eq!(h.ranked_ids("水果", &a).unwrap().len(), 2);
    h.clear().unwrap();
    h.vector(2, "苹果", &a).unwrap();
    assert!(reader
        .search("水果", false, 5, Some(&a))
        .unwrap()
        .is_empty());
}

#[test]
#[ignore = "需要本地 BGE 测试模型"]
fn real_chinese_retrieval() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join(FILE);
    let model = crate::embedding::Encoder::load(Path::new(&std::env::var("CLIPNEST_TEST_MODEL")?))?;
    let mut h = History::default();
    h.set_recording(true, || 0).unwrap();
    h.persist(&file, true).unwrap();
    h.allow_semantic(true).unwrap();
    h.allow_mcp(true).unwrap();
    let target = "PostgreSQL 服务的主机、端口和用户配置";
    for text in [target, "草莓蛋糕做法", "周末去哪里爬山"] {
        h.insert(Content::Text(text.into()), false).unwrap();
        let (id, body) = h.pending()?.unwrap();
        h.share(id, true).unwrap();
        h.vector(id, &body, &model.encode(&body, false)?)?;
    }
    let q = "如何连接数据库";
    let reader = Reader::open(&file)?;
    assert!(reader.search(q, false, 5, None)?.is_empty());
    let hits = reader.search(q, false, 5, Some(&model.encode(q, true)?))?;
    eprintln!("语义命中 {hits:?}");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits.first().map(|h| h.text.as_str()), Some(target));
    Ok(())
}
