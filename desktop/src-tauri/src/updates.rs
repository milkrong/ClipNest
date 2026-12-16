use semver::Version;
use serde::Deserialize;
use std::time::Duration;

#[derive(Deserialize)]
struct Release {
    version: String,
}

fn newer_version(body: &[u8], current: &str) -> anyhow::Result<Option<String>> {
    let release: Release = serde_json::from_slice(body)?;
    let latest = Version::parse(&release.version)?;
    anyhow::ensure!(
        latest.pre.is_empty() && latest.build.is_empty(),
        "expected stable version"
    );
    Ok((latest > Version::parse(current)?).then_some(release.version))
}

fn fetch_version() -> anyhow::Result<Vec<u8>> {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(12)))
        .max_redirects(0)
        .build();
    let mut response = ureq::Agent::new_with_config(config)
        .get("https://clipnest.cattenbox.com/version.json")
        .call()?;
    anyhow::ensure!(response.status() == 200, "version unavailable");
    Ok(response
        .body_mut()
        .with_config()
        .limit(1024)
        .read_to_vec()?)
}

#[tauri::command]
pub async fn check_update() -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let body = fetch_version().map_err(|_| "无法连接下载站，请检查网络后重试")?;
        newer_version(&body, env!("CARGO_PKG_VERSION"))
            .map_err(|_| "版本信息异常，请稍后重试".to_string())
    })
    .await
    .map_err(|_| "检查更新失败，请重试")?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_stable_versions_numerically() {
        let body = br#"{"version":"0.4.10"}"#;
        assert_eq!(
            newer_version(body, "0.4.9").unwrap().as_deref(),
            Some("0.4.10")
        );
        assert_eq!(newer_version(body, "0.4.10").unwrap(), None);
        assert_eq!(newer_version(body, "0.5.0").unwrap(), None);
    }

    #[test]
    fn refuses_previews_and_invalid_responses() {
        for value in ["0.5.0-beta.1", "0.4.2+build", "latest", "0.4", ""] {
            let body = serde_json::json!({"version": value}).to_string();
            assert!(newer_version(body.as_bytes(), "0.4.1").is_err());
        }
        assert!(newer_version(b"<html>", "0.4.1").is_err());
    }

    #[test]
    #[ignore = "checks the deployed release feed"]
    fn deployed_release() -> anyhow::Result<()> {
        let body = fetch_version()?;
        let release: Release = serde_json::from_slice(&body)?;
        assert_eq!(release.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(newer_version(&body, &release.version)?, None);
        assert_eq!(newer_version(&body, "0.4.0")?, Some(release.version));
        Ok(())
    }
}
