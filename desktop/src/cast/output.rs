//! Encoders write only in a private directory, on the destination filesystem.
use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
};
use tempfile::{TempDir, TempPath};

pub(super) struct Output {
    staging: TempDir,
    name: String,
}

impl Output {
    pub fn new() -> Result<Self, String> {
        let dir = super::folder().ok_or("找不到视频文件夹")?;
        std::fs::create_dir_all(&dir).map_err(|_| format!("无法建立文件夹 {}", dir.display()))?;
        let name = chrono::Local::now()
            .format("录屏 %Y-%m-%d %H.%M.%S")
            .to_string();
        Self::in_folder(&dir, name)
    }

    fn in_folder(dir: &Path, name: String) -> Result<Self, String> {
        let mut builder = tempfile::Builder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(std::fs::Permissions::from_mode(0o700));
        }
        let staging = builder
            .prefix("ClipNest-")
            .tempdir_in(dir)
            .map_err(|_| format!("无法在 {} 创建录屏目录", dir.display()))?;
        Ok(Self { staging, name })
    }

    pub fn path(&self) -> PathBuf {
        self.staging.path().join("录屏.mp4")
    }

    /// Retain recoverable tracks or a finished video if saving failed.
    pub fn keep(self) -> PathBuf {
        self.staging.keep()
    }

    pub fn publish(self) -> Result<PathBuf, String> {
        let dir = self.staging.path().parent().unwrap();
        let mut file = TempPath::try_from_path(self.path()).map_err(|_| "录屏路径无效")?;
        for number in 1u64.. {
            let name = if number == 1 {
                format!("{}.mp4", self.name)
            } else {
                format!("{} ({number}).mp4", self.name)
            };
            let destination = dir.join(name);
            match file.persist_noclobber(&destination) {
                Ok(()) => return Ok(destination),
                Err(e) if e.error.kind() == ErrorKind::AlreadyExists => file = e.path,
                Err(mut e) => {
                    e.path.disable_cleanup(true);
                    return Err(format!(
                        "无法保存录屏，视频保留在 {}",
                        self.keep().display()
                    ));
                }
            }
        }
        unreachable!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn simultaneous_recordings_never_replace_an_existing_video() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("same.mp4");
        fs::write(&old, b"original").unwrap();
        let create = || Output::in_folder(dir.path(), "same".into()).unwrap();
        let first = create();
        let second = create();
        assert_ne!(first.path(), second.path());
        fs::write(first.path(), b"first").unwrap();
        fs::write(second.path(), b"second").unwrap();
        let first = first.publish().unwrap();
        let second = second.publish().unwrap();
        assert_eq!(first, dir.path().join("same (2).mp4"));
        assert_eq!(second, dir.path().join("same (3).mp4"));
        assert_eq!(fs::read(first).unwrap(), b"first");
        assert_eq!(fs::read(second).unwrap(), b"second");
        assert_eq!(fs::read(old).unwrap(), b"original");
    }

    #[test]
    fn an_aborted_recording_cleans_only_its_own_files() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("same.mp4");
        fs::write(&old, b"original").unwrap();
        let output = Output::in_folder(dir.path(), "same".into()).unwrap();
        let path = output.path();
        fs::write(&path, b"partial").unwrap();
        drop(output);
        assert!(!path.exists());
        assert_eq!(fs::read(old).unwrap(), b"original");
    }
}
