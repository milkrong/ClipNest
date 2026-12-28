use crate::download::{self, Part};
use anyhow::{anyhow, ensure, Result};
use candle_core::{DType, Device, IndexOp, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::models::bert::BertModel;
use std::{path::Path, sync::Mutex};
use tokenizers::{Tokenizer, TruncationParams};

pub const DIRECTORY: &str = "bge-small-zh-v1.5-7999e1d";
const ROOT: &str = "https://huggingface.co/BAAI/bge-small-zh-v1.5/resolve/7999e1d3359715c523056ef9478215996d62a620";
const PARTS: [Part; 3] = [
    Part {
        name: "config.json",
        remote: "config.json",
        len: 776,
        digest: "3853a7979202c348751b753e36f579c41d8da7d36af617d3d907e1fc9b441f2a",
    },
    Part {
        name: "tokenizer.json",
        remote: "tokenizer.json",
        len: 439125,
        digest: "48cea5d44424912a6fd1ea647bf4fe50b55ab8b1e5879c3275f80e339e8fae26",
    },
    Part {
        name: "model.safetensors",
        remote: "model.safetensors",
        len: 95827648,
        digest: "354763b9b1357bc9c44f62c6be2276321081ed2567773608c0d0785b61d5a026",
    },
];
pub fn model_page() -> String {
    ROOT.replace("/resolve/", "/tree/")
}

pub fn present(dir: &Path) -> bool {
    download::present(dir, &PARTS)
}
// Called only from the explicit download action. No query or clipboard data is sent.
pub fn install(dir: &Path) -> Result<()> {
    download::install(dir, ROOT, &PARTS)
}

pub struct Encoder {
    model: BertModel,
    tokenizer: Tokenizer,
}
impl Encoder {
    pub fn load(dir: &Path) -> Result<Self> {
        let read = |i: usize| PARTS[i].read(dir);
        let config = serde_json::from_slice(&read(0)?)?;
        let mut tokenizer = Tokenizer::from_bytes(read(1)?).map_err(|e| anyhow!("{e}"))?;
        tokenizer
            .with_truncation(Some(TruncationParams {
                max_length: 512,
                ..Default::default()
            }))
            .map_err(|e| anyhow!("{e}"))?;
        let vb = VarBuilder::from_buffered_safetensors(read(2)?, DType::F32, &Device::Cpu)?;
        Ok(Self {
            model: BertModel::load(vb, &config)?,
            tokenizer,
        })
    }
    pub fn encode(&self, text: &str, query: bool) -> Result<Vec<u8>> {
        let mut input = if query {
            "为这个句子生成表示以用于检索相关文章：".to_owned()
        } else {
            String::new()
        };
        input.extend(text.chars().take(4096));
        let tokens = self
            .tokenizer
            .encode(input, true)
            .map_err(|e| anyhow!("{e}"))?;
        let ids = Tensor::new(tokens.get_ids(), &Device::Cpu)?.unsqueeze(0)?;
        let cls = self
            .model
            .forward(&ids, &ids.zeros_like()?, None)?
            .i((0, 0))?
            .to_vec1::<f32>()?;
        ensure!(
            cls.len() == 512 && cls.iter().all(|x| x.is_finite()),
            "无效向量"
        );
        Ok(cls.into_iter().flat_map(f32::to_le_bytes).collect())
    }
}
#[derive(Default)]
pub struct Cache(Mutex<Option<Encoder>>);
impl Cache {
    pub fn encode(&self, dir: &Path, text: &str, query: bool) -> Result<Vec<u8>> {
        let mut m = self.0.lock().map_err(|_| anyhow!("模型不可用"))?;
        if m.is_none() {
            *m = Some(Encoder::load(dir)?);
        }
        m.as_ref().unwrap().encode(text, query)
    }
    pub fn release(&self) {
        if let Ok(mut m) = self.0.lock() {
            *m = None;
        }
    }
}

#[test]
#[ignore = "联网下载并核验约 96 MB 模型"]
fn verify_download() -> Result<()> {
    let dir = tempfile::tempdir()?;
    install(dir.path())?;
    ensure!(present(dir.path()));
    ensure!(Encoder::load(dir.path())?.encode("模型测试", true)?.len() == 2048);
    Ok(())
}

#[test]
fn distinguishes_unwritable_model_directory() {
    let file = tempfile::NamedTempFile::new().unwrap();
    let error = install(file.path()).unwrap_err();
    assert!(error.to_string().contains("无法创建模型目录"), "{error}");
}
