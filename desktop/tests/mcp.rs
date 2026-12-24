use clipnest::{
    history::{Content, History},
    memory::FILE,
};
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
};

#[test]
fn stdio_tools_respect_live_consent() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join(FILE);
    let executable = std::env::var_os("CLIPNEST_TEST_SERVER")
        .unwrap_or_else(|| env!("CARGO_BIN_EXE_clipnest-mcp").into());
    let mut child = Command::new(executable)
        .arg("--data-dir")
        .arg(root.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut send = |message: Value| {
        writeln!(input, "{message}").unwrap();
        if message.get("id").is_none() {
            return Value::Null;
        }
        let mut reply = String::new();
        output.read_line(&mut reply).unwrap();
        assert!(
            !reply.contains("NEVER_SHARE") && !reply.contains("base64"),
            "{reply}"
        );
        serde_json::from_str(&reply).unwrap()
    };
    let init = send(
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"isolated-test","version":"1"}}}),
    );
    assert!(
        init["result"]["capabilities"]["tools"].is_object(),
        "{init}"
    );
    send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
    let tools = send(json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}));
    let tools = tools["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 5);
    assert!(tools
        .iter()
        .all(|tool| tool["annotations"]["readOnlyHint"] == true));
    let mut id = 2;
    let mut call = |name: &str, args: Value| {
        id += 1;
        let response = send(
            json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":args}}),
        );
        if response.get("error").is_some() || response["result"]["isError"] == true {
            return None;
        }
        Some(
            serde_json::from_str::<Value>(
                response["result"]["content"][0]["text"].as_str().unwrap(),
            )
            .unwrap(),
        )
    };
    assert!(call("list_recent", json!({})).is_none());
    assert!(!path.exists());
    let mut h = History::default();
    h.persist(&path, true).unwrap();
    h.set_recording(true, || 1).unwrap();
    for s in ["NEVER_SHARE", "pine text"] {
        h.insert(Content::Text(s.into()), false).unwrap();
    }
    h.insert(
        Content::Png(include_bytes!("../fixtures/sample.png").to_vec()),
        true,
    )
    .unwrap();
    h.finish(3, "pine OCR".into()).unwrap();
    h.favorite(1, true).unwrap();
    h.favorite(2, true).unwrap();
    assert!(call("list_recent", json!({})).is_none());
    h.allow_mcp(true).unwrap();
    assert_eq!(call("list_recent", json!({})), Some(json!([])));
    h.share(2, true).unwrap();
    h.share(3, true).unwrap();
    assert_eq!(
        call("list_recent", json!({}))
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(call("list_favorites", json!({})).unwrap()[0]["id"], 2);
    assert_eq!(
        call("get_clip", json!({"id":3})).unwrap()["text"],
        "pine OCR"
    );
    assert!(call("get_clip", json!({"id":1})).is_none());
    assert_eq!(
        call("search_clips", json!({"query":"PINE"}))
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        call("search_screenshots", json!({"query":"pine"}))
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(call("search_clips", json!({"query":"  "})).is_none());
    assert!(call("list_recent", json!({"include_private":true})).is_none());
    h.share(2, false).unwrap();
    assert!(call("get_clip", json!({"id":2})).is_none());
    if let Some(model_dir) = std::env::var_os("CLIPNEST_TEST_MODEL") {
        use clipnest::embedding::{Encoder, DIRECTORY};
        let source = std::path::Path::new(&model_dir);
        let dir = root.path().join(DIRECTORY);
        std::fs::create_dir(&dir).unwrap();
        for name in ["model.safetensors", "config.json", "tokenizer.json"] {
            std::fs::copy(source.join(name), dir.join(name)).unwrap();
        }
        let encoder = Encoder::load(&dir).unwrap();
        h.allow_semantic(true).unwrap();
        h.insert(
            Content::Text("PostgreSQL 服务的主机、端口和用户配置".into()),
            false,
        )
        .unwrap();
        let (id, body) = h.pending().unwrap().unwrap();
        let query = json!({"query":"如何连接数据库"});
        h.vector(id, &body, &encoder.encode(&body, false).unwrap())
            .unwrap();
        assert_eq!(call("search_clips", query.clone()), Some(json!([])));
        h.share(id, true).unwrap();
        assert_eq!(call("search_clips", query.clone()).unwrap()[0]["id"], id);
        assert_eq!(call("search_screenshots", query.clone()), Some(json!([])));
        h.share(id, false).unwrap();
        assert_eq!(call("search_clips", query), Some(json!([])));
        eprintln!("PASS: MCP semantic search with real model and live revocation");
    }
    h.allow_mcp(false).unwrap();
    assert!(call("list_recent", json!({})).is_none());
    drop(input);
    assert!(child.wait().unwrap().success());
}
