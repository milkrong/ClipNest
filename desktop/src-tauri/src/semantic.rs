use crate::{update, Shared};
use clipnest::embedding::{self, Cache, DIRECTORY};
use std::{thread, time::Duration};
use tauri::{AppHandle, Manager};

pub fn install(app: AppHandle) -> Result<(), String> {
    let dir = {
        let state = app.state::<Shared>();
        let mut m = state.lock().unwrap();
        if m.installing || !m.history.persistent() || m.history.semantic() {
            return Err("请先开启本地保存，或等待模型加载".into());
        }
        let dir = m.root.as_ref().ok_or("演示模式不可用")?.join(DIRECTORY);
        m.notice.clear();
        m.installing = true;
        dir
    };
    update(&app);
    thread::spawn(move || {
        let result = embedding::install(&dir)
            .map_err(|_| "模型下载或校验失败，请检查网络或按说明离线安装".to_owned());
        let state = app.state::<Shared>();
        let mut m = state.lock().unwrap();
        m.installing = false;
        if let Err(e) = result.and_then(|_| m.history.allow_semantic(true)) {
            m.notice = e;
        }
        drop(m);
        update(&app);
    });
    Ok(())
}

pub fn worker(app: AppHandle) {
    thread::spawn(move || {
        let state = app.state::<Shared>();
        let cache = app.state::<Cache>();
        let Some(dir) = state
            .lock()
            .unwrap()
            .root
            .as_ref()
            .map(|p| p.join(DIRECTORY))
        else {
            return;
        };
        loop {
            thread::sleep(Duration::from_millis(350));
            let next = {
                let m = state.lock().unwrap();
                if !m.history.semantic() {
                    drop(m);
                    cache.release();
                    continue;
                }
                m.history.pending()
            };
            let job = match next {
                Ok(None) => continue,
                Ok(Some((id, body))) => cache
                    .encode(&dir, &body, false)
                    .map(|vector| (id, body, vector)),
                Err(err) => Err(err),
            };
            let mut m = state.lock().unwrap();
            if !m.history.semantic() {
                continue;
            }
            let result = job.and_then(|(id, body, vector)| m.history.vector(id, &body, &vector));
            if result.is_err() {
                m.notice = "语义索引失败，请检查存储空间和模型文件，关键词搜索仍可用".into();
                if let Err(e) = m.history.allow_semantic(false) {
                    m.notice = e;
                    drop(m);
                    update(&app);
                    thread::sleep(Duration::from_secs(30));
                    continue;
                }
            }
            drop(m);
            update(&app);
        }
    });
}

#[tauri::command]
pub async fn ranked(app: AppHandle, query: String) -> Result<Vec<u64>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let query = query.trim();
        if query.is_empty() || query.chars().count() > 512 {
            return Err("请输入 1 至 512 个字符".into());
        }
        let state = app.state::<Shared>();
        let dir = {
            let m = state.lock().unwrap();
            if !m.history.semantic() {
                return Err("请先开启语义检索".into());
            }
            m.root.as_ref().ok_or("演示模式不可用")?.join(DIRECTORY)
        };
        let vector = app
            .state::<Cache>()
            .encode(&dir, query, true)
            .map_err(|_| "无法加载模型，可关闭并重新开启语义检索以修复")?;
        let result = state.lock().unwrap().history.ranked_ids(query, &vector);
        result.map_err(|_| "语义检索不可用".to_string())
    })
    .await
    .map_err(|_| "语义检索任务失败")?
}
