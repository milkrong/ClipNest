use crate::{hide, update, Content, Model, Shared};
use serde::Serialize;
use std::sync::Arc;
use tauri::{
    ipc::{InvokeBody, Request, Response},
    AppHandle, Manager,
};

#[derive(Default)]
pub enum Capture {
    #[default]
    Idle,
    Selecting,
    Editing(Draft),
}

#[derive(Serialize, Clone)]
pub struct Draft {
    pub id: u64,
    pub from_history: bool,
    #[serde(skip)]
    source: Arc<Content>,
    #[serde(skip)]
    shot: bool,
}

impl Capture {
    pub fn draft(&self) -> Option<&Draft> {
        match self {
            Self::Editing(d) => Some(d),
            _ => None,
        }
    }

    fn matching(&self, id: u64) -> Result<&Draft, String> {
        self.draft()
            .filter(|d| d.id == id)
            .ok_or_else(|| "编辑已结束，请重新打开".into())
    }
}

impl Model {
    fn begin_edit(
        &mut self,
        source: Arc<Content>,
        shot: bool,
        from_history: bool,
    ) -> Result<(), String> {
        if !matches!(self.capture, Capture::Idle) {
            return Err("请先完成当前截图".into());
        }
        self.edit_id += 1;
        self.capture = Capture::Editing(Draft {
            id: self.edit_id,
            source,
            shot,
            from_history,
        });
        Ok(())
    }

    pub fn edit_history(&mut self, id: u64) -> Result<(), String> {
        let e = self
            .history
            .items
            .iter()
            .find(|e| e.id == id && matches!(*e.content, Content::Png(_)))
            .ok_or("图片已失效")?;
        self.begin_edit(e.content.clone(), e.kind == "shot", true)
    }

    pub fn receive_shot(&mut self, image: Content) -> Result<(), String> {
        if !image.valid() {
            return Err("图片过大，请缩小选区".into());
        }
        if self.prefs.quick_copy {
            self.write(&image)?;
            self.history.insert(image, true)?;
            Ok(())
        } else {
            self.begin_edit(Arc::new(image), true, false)
        }
    }

    pub fn cancel_edit(&mut self, id: u64) -> Result<(), String> {
        self.capture.matching(id)?;
        self.capture = Capture::Idle;
        Ok(())
    }

    pub fn finish_edit(&mut self, id: u64, edited: Option<Vec<u8>>) -> Result<(), String> {
        let draft = self.capture.matching(id)?.clone();
        let add = edited.is_some() || !draft.from_history;
        let output = edited
            .map(Content::Png)
            .unwrap_or_else(|| (*draft.source).clone());
        if !output.valid() {
            return Err("图片过大或无效，请裁切后重试".into());
        }
        self.write(&output)?;
        self.capture = Capture::Idle;
        if add {
            if let Err(e) = self.history.insert(output, draft.shot) {
                self.notice = format!("已复制，未加入历史：{e}");
            }
        }
        Ok(())
    }
}

#[tauri::command]
pub fn edit_source(state: tauri::State<'_, Shared>, id: u64) -> Result<Response, String> {
    let source = state.lock().unwrap().capture.matching(id)?.source.clone();
    Ok(Response::new(source.bytes().to_vec()))
}

#[tauri::command]
pub fn commit_edit(app: AppHandle, request: Request<'_>) -> Result<(), String> {
    let id = request
        .headers()
        .get("x-edit-id")
        .and_then(|h| h.to_str().ok())
        .and_then(|s| s.parse().ok())
        .ok_or("缺少编辑编号")?;
    let edited = match request.body() {
        InvokeBody::Raw(bytes) if !bytes.is_empty() && bytes.len() <= crate::history::BUDGET => {
            Some(bytes.clone())
        }
        InvokeBody::Json(value) if value["original"] == true => None,
        _ => return Err("无法导出图片，请裁切后重试".into()),
    };
    let state = app.state::<Shared>();
    let mut m = state.lock().unwrap();
    m.finish_edit(id, edited)?;
    let dismiss = !m.demo && m.notice.is_empty();
    drop(m);
    if dismiss {
        hide(&app);
        #[cfg(target_os = "macos")]
        let _ = app.hide();
    }
    update(&app);
    Ok(())
}
