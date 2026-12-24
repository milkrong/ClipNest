use crate::{
    search::Query,
    state::{open_external, Core, Shared},
};
use clipnest::embedding::{self, DIRECTORY};
use std::{path::Path, thread, time::Duration};

pub fn install(core: &Shared) -> Result<(), String> {
    let dir = {
        let mut m = core.lock();
        if m.installing || !m.history.persistent() || m.history.semantic() {
            return Err("请先开启本地保存，或等待模型加载".into());
        }
        let dir = m.root.as_ref().ok_or("演示模式不可用")?.join(DIRECTORY);
        m.notice.clear();
        m.installing = true;
        dir
    };
    core.update();
    let core = core.clone();
    thread::spawn(move || {
        let result = embedding::install(&dir)
            .map_err(|error| format!("{error}。请查看设置中的「模型与离线安装」。"));
        let mut m = core.lock();
        m.installing = false;
        if let Err(e) = result.and_then(|_| m.history.allow_semantic(true)) {
            m.notice = e;
        }
        drop(m);
        core.update();
    });
    Ok(())
}

pub fn open_folder(root: &Path) -> Result<(), String> {
    let dir = root.join(DIRECTORY);
    std::fs::create_dir_all(&dir).map_err(|_| "无法创建模型目录，请检查路径和写入权限")?;
    open_external(&dir)
}

pub fn worker(core: &Shared) {
    let core = core.clone();
    thread::spawn(move || {
        let Some(dir) = core.lock().root.as_ref().map(|p| p.join(DIRECTORY)) else {
            return;
        };
        loop {
            thread::sleep(Duration::from_millis(350));
            let next = {
                let m = core.lock();
                if !m.history.semantic() {
                    drop(m);
                    core.cache.release();
                    continue;
                }
                m.history.pending()
            };
            let job = match next {
                Ok(None) => continue,
                Ok(Some((id, body))) => core
                    .cache
                    .encode(&dir, &body, false)
                    .map(|vector| (id, body, vector)),
                Err(err) => Err(err),
            };
            let mut m = core.lock();
            if !m.history.semantic() {
                continue;
            }
            let result = job.and_then(|(id, body, vector)| m.history.vector(id, &body, &vector));
            if result.is_err() {
                m.notice = "语义索引失败，请检查存储空间和模型文件，关键词搜索仍可用".into();
                if let Err(e) = m.history.allow_semantic(false) {
                    m.notice = e;
                    drop(m);
                    core.update();
                    thread::sleep(Duration::from_secs(30));
                    continue;
                }
            }
            drop(m);
            core.update();
        }
    });
}

pub fn ranked(core: &Core, query: &Query) -> Result<Vec<u64>, String> {
    let query = query.text();
    if query.chars().count() > 512 {
        return Err("请输入 1 至 512 个字符".into());
    }
    let dir = {
        let m = core.lock();
        if !m.history.semantic() {
            return Err("请先开启语义检索".into());
        }
        m.root.as_ref().ok_or("演示模式不可用")?.join(DIRECTORY)
    };
    let vector = core
        .cache
        .encode(&dir, query, true)
        .map_err(|_| "无法加载模型，可关闭并重新开启语义检索以修复")?;
    core.lock()
        .history
        .ranked_ids(query, &vector)
        .map_err(|_| "语义检索不可用".into())
}
