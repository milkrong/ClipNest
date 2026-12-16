use anyhow::{anyhow, ensure, Context, Result};
use candle_core::{DType, Device, IndexOp, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::models::bert::BertModel;
use sha2::{Digest, Sha256};
use std::{fs, io::Read, path::Path, sync::Mutex};
use tokenizers::{Tokenizer, TruncationParams};

pub const DIRECTORY: &str = "bge-small-zh-v1.5-7999e1d";
const ROOT: &str = "https://huggingface.co/BAAI/bge-small-zh-v1.5/resolve/7999e1d3359715c523056ef9478215996d62a620";
const PARTS: [(&str, u64, &str); 3] = [
    (
        "config.json",
        776,
        "3853a7979202c348751b753e36f579c41d8da7d36af617d3d907e1fc9b441f2a",
    ),
    (
        "tokenizer.json",
        439125,
        "48cea5d44424912a6fd1ea647bf4fe50b55ab8b1e5879c3275f80e339e8fae26",
    ),
    (
        "model.safetensors",
        95827648,
        "354763b9b1357bc9c44f62c6be2276321081ed2567773608c0d0785b61d5a026",
    ),
];
pub fn model_page() -> String {
    ROOT.replace("/resolve/", "/tree/")
}

pub fn present(dir: &Path) -> bool {
    PARTS
        .iter()
        .all(|(name, len, _)| dir.join(name).metadata().is_ok_and(|m| m.len() == *len))
}
fn verified(reader: impl Read, len: u64, digest: &str) -> Result<Vec<u8>> {
    let mut bytes = Vec::with_capacity(len as usize);
    reader.take(len + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() == len as usize && format!("{:x}", Sha256::digest(&bytes)) == digest,
        "模型校验失败"
    );
    Ok(bytes)
}
// Called only from the explicit download action. No query or clipboard data is sent.
pub fn install(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir).context("无法创建模型目录，请检查路径和写入权限")?;
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(300)))
        .build();
    let agent = ureq::Agent::new_with_config(config);
    for (name, len, digest) in PARTS {
        let file = dir.join(name);
        if fs::File::open(&file)
            .ok()
            .and_then(|f| verified(f, len, digest).ok())
            .is_some()
        {
            continue;
        }
        let response = agent
            .get(format!("{ROOT}/{name}"))
            .call()
            .with_context(|| format!("{name} 下载失败，请检查网络后重试"))?;
        let bytes = verified(response.into_body().into_reader(), len, digest).map_err(|error| {
            if error.is::<std::io::Error>() {
                error.context(format!("{name} 下载中断，请重试"))
            } else {
                error.context(format!("{name} 校验失败，请检查文件版本和完整性"))
            }
        })?;
        fs::write(file, bytes)
            .with_context(|| format!("{name} 写入失败，请检查磁盘空间和目录权限"))?;
    }
    Ok(())
}

pub struct Encoder {
    model: BertModel,
    tokenizer: Tokenizer,
}
impl Encoder {
    pub fn load(dir: &Path) -> Result<Self> {
        let read = |i: usize| {
            let (name, len, digest) = PARTS[i];
            verified(fs::File::open(dir.join(name))?, len, digest)
        };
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
