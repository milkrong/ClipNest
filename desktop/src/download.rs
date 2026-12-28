//! Model files from pinned addresses, checked against known digests.
use anyhow::{ensure, Context, Result};
use sha2::{Digest, Sha256};
use std::{fs, io::Read, path::Path};

pub struct Part {
    pub name: &'static str,
    /// The part of the address after the common root.
    pub remote: &'static str,
    pub len: u64,
    pub digest: &'static str,
}

impl Part {
    pub fn read(&self, dir: &Path) -> Result<Vec<u8>> {
        verified(fs::File::open(dir.join(self.name))?, self.len, self.digest)
    }
}

pub fn present(dir: &Path, parts: &[Part]) -> bool {
    parts.iter().all(|part| {
        dir.join(part.name)
            .metadata()
            .is_ok_and(|m| m.len() == part.len)
    })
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

/// Called only from an explicit download action. No user content is sent.
pub fn install(dir: &Path, root: &str, parts: &[Part]) -> Result<()> {
    fs::create_dir_all(dir).context("无法创建模型目录，请检查路径和写入权限")?;
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(300)))
        .build();
    let agent = ureq::Agent::new_with_config(config);
    for part in parts {
        if part.read(dir).is_ok() {
            continue;
        }
        let name = part.name;
        let response = agent
            .get(format!("{root}/{}", part.remote))
            .call()
            .with_context(|| format!("{name} 下载失败，请检查网络后重试"))?;
        let bytes = verified(response.into_body().into_reader(), part.len, part.digest).map_err(
            |error| {
                if error.is::<std::io::Error>() {
                    error.context(format!("{name} 下载中断，请重试"))
                } else {
                    error.context(format!("{name} 校验失败，请检查文件版本和完整性"))
                }
            },
        )?;
        fs::write(dir.join(name), bytes)
            .with_context(|| format!("{name} 写入失败，请检查磁盘空间和目录权限"))?;
    }
    Ok(())
}
