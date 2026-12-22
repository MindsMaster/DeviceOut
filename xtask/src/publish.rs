use std::fs;
use std::path::Path;

use anyhow::{bail, Context, Result};

use deviceout_update::Feed;

use crate::package::{checksums, setup_name, zip_name, OUT_DIR, SUMS_NAME};

const HOST: &str = "https://repo.azuramc.cc/repository";
const REPO: &str = "raw-releases";
const FEED_NAME: &str = "latest.json";
const SIG_NAME: &str = "latest.json.sig";

pub fn sign() -> Result<()> {
    nih_plug_xtask::chdir_workspace_root()?;
    let dir = Path::new(OUT_DIR);
    write_feed(dir, env!("CARGO_PKG_VERSION"), &load_sign_key()?)?;
    println!("已签名 {}", dir.join(FEED_NAME).display());
    Ok(())
}

pub fn upload(args: &[String]) -> Result<()> {
    nih_plug_xtask::chdir_workspace_root()?;
    let version = env!("CARGO_PKG_VERSION");
    let dir = Path::new(OUT_DIR);
    let feed = check_release(dir, version)?;
    let (user, pass) = creds()?;
    println!("DeviceOut {version} 可以上传，安装包 {}", feed.sha256);
    if args.iter().any(|a| a == "--check") {
        return Ok(());
    }

    let setup = setup_name(version);
    for (name, kind) in [
        (setup.as_str(), "application/octet-stream"),
        (SIG_NAME, "application/octet-stream"),
        (FEED_NAME, "application/json"),
    ] {
        put(REPO, name, &dir.join(name), kind, &user, &pass)?;
    }
    Ok(())
}

fn check_sums(dir: &Path, version: &str) -> Result<()> {
    let (setup, zip) = (dir.join(setup_name(version)), dir.join(zip_name(version)));
    let path = dir.join(SUMS_NAME);
    let listed = fs::read_to_string(&path).with_context(|| format!("读 {}", path.display()))?;
    let actual = checksums(&[&setup, &zip])?;
    if listed != actual {
        bail!("安装包或压缩包和 {SUMS_NAME} 对不上：\n{actual}");
    }
    Ok(())
}

fn write_feed(dir: &Path, version: &str, key: &[u8; 32]) -> Result<()> {
    check_sums(dir, version)?;
    let setup = setup_name(version);
    let feed = Feed {
        version: version.to_string(),
        sha256: deviceout_update::sha256_file(&dir.join(&setup)).context("sha256 setup")?,
        url: format!("{HOST}/raw-public/deviceout/{setup}"),
    };
    let bytes = serde_json::to_vec_pretty(&feed)?;
    deviceout_update::parse_feed(&bytes).map_err(|e| anyhow::anyhow!(e))?;
    let sig = deviceout_update::sign(key, &bytes);
    if !deviceout_update::verify(&bytes, &sig) {
        bail!("签名密钥和插件内置的公钥不配对");
    }
    fs::write(dir.join(FEED_NAME), &bytes)?;
    fs::write(dir.join(SIG_NAME), sig)?;
    Ok(())
}

fn check_release(dir: &Path, version: &str) -> Result<Feed> {
    let bytes = fs::read(dir.join(FEED_NAME)).context("读 latest.json，先跑 cargo xtask sign")?;
    let sig = fs::read(dir.join(SIG_NAME)).context("读 latest.json.sig")?;
    if !deviceout_update::verify(&bytes, &sig) {
        bail!("latest.json 的签名无效");
    }
    check_feed(dir, version, &bytes)
}

fn check_feed(dir: &Path, version: &str, bytes: &[u8]) -> Result<Feed> {
    check_sums(dir, version)?;
    let feed = deviceout_update::parse_feed(bytes).map_err(|e| anyhow::anyhow!(e))?;
    if feed.version != version {
        bail!("latest.json 是 {}，当前版本是 {version}", feed.version);
    }
    let setup = deviceout_update::sha256_file(&dir.join(setup_name(version)))?;
    if feed.sha256 != setup {
        bail!("latest.json 里的哈希和安装包不一致");
    }
    Ok(feed)
}

fn load_sign_key() -> Result<[u8; 32]> {
    let raw = if let Ok(v) = std::env::var("DEVICEOUT_SIGN_KEY") {
        v
    } else {
        fs::read_to_string("packaging/keys/primary.hex")
            .context("缺少 DEVICEOUT_SIGN_KEY 或 packaging/keys/primary.hex")?
    };
    let bytes = deviceout_update::parse_hex(raw.trim()).context("sign key 不是 hex")?;
    <[u8; 32]>::try_from(bytes)
        .ok()
        .context("sign key 必须是 32 字节")
}

fn put(repo: &str, name: &str, file: &Path, ct: &str, user: &str, pass: &str) -> Result<()> {
    let url = format!("{HOST}/{repo}/deviceout/{name}");
    let bytes = fs::read(file).with_context(|| format!("读 {}", file.display()))?;
    let resp = ureq::put(&url)
        .header("Content-Type", ct)
        .header("Authorization", basic_auth(user, pass))
        .send(&bytes);
    match resp {
        Ok(r) => {
            println!("  PUT {} {}", r.status(), url);
            Ok(())
        }
        Err(ureq::Error::StatusCode(code)) => bail!("PUT {code} {url}"),
        Err(e) => Err(e.into()),
    }
}

fn basic_auth(user: &str, pass: &str) -> String {
    format!("Basic {}", b64(&format!("{user}:{pass}")))
}

fn b64(input: &str) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes = input.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    while i < bytes.len() {
        let b0 = bytes[i];
        let b1 = if i + 1 < bytes.len() { bytes[i + 1] } else { 0 };
        let b2 = if i + 2 < bytes.len() { bytes[i + 2] } else { 0 };
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 3) << 4) | (b1 >> 4)) as usize] as char);
        if i + 1 < bytes.len() {
            out.push(TABLE[(((b1 & 15) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if i + 2 < bytes.len() {
            out.push(TABLE[(b2 & 63) as usize] as char);
        } else {
            out.push('=');
        }
        i += 3;
    }
    out
}

fn creds() -> Result<(String, String)> {
    if let (Ok(u), Ok(p)) = (
        std::env::var("AZURA_REPO_USERNAME"),
        std::env::var("AZURA_REPO_PASSWORD"),
    ) {
        if !u.is_empty() && !p.is_empty() {
            return Ok((u, p));
        }
    }
    let gradle_home = std::env::var_os("GRADLE_USER_HOME")
        .map(std::path::PathBuf::from)
        .or_else(dirs_home)
        .map(|h| h.join("gradle.properties"));
    if let Some(path) = gradle_home {
        if let Ok(text) = fs::read_to_string(&path) {
            let mut user = None;
            let mut pass = None;
            for line in text.lines() {
                let t = line.trim();
                if t.starts_with('#') || t.is_empty() {
                    continue;
                }
                if let Some((k, v)) = t.split_once('=') {
                    match k.trim() {
                        "azuraRepoUsername" => user = Some(v.trim().to_string()),
                        "azuraRepoPassword" => pass = Some(v.trim().to_string()),
                        _ => {}
                    }
                }
            }
            if let (Some(u), Some(p)) = (user, pass) {
                return Ok((u, p));
            }
        }
    }
    bail!(
        "缺少仓库凭证。设置 AZURA_REPO_USERNAME / AZURA_REPO_PASSWORD，\
         或在 GRADLE_USER_HOME/gradle.properties 写入 azuraRepoUsername / azuraRepoPassword"
    )
}

fn dirs_home() -> Option<std::path::PathBuf> {
    std::env::var_os("USERPROFILE").map(|p| std::path::PathBuf::from(p).join(".gradle"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const VERSION: &str = "9.9.9";

    struct Release(PathBuf);

    impl Release {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            let (setup, zip) = (dir.join(setup_name(VERSION)), dir.join(zip_name(VERSION)));
            fs::write(&setup, b"setup").unwrap();
            fs::write(&zip, b"zip").unwrap();
            fs::write(dir.join(SUMS_NAME), checksums(&[&setup, &zip]).unwrap()).unwrap();
            Self(dir)
        }

        fn feed(&self, version: &str, sha256: &str) -> Vec<u8> {
            let url = "https://example.com/x.exe";
            format!(r#"{{"version":"{version}","sha256":"{sha256}","url":"{url}"}}"#).into_bytes()
        }
    }

    impl Drop for Release {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_feed_must_describe_the_installer_beside_it() {
        let release = Release::new("deviceout-feed");
        let sha = deviceout_update::sha256_file(&release.0.join(setup_name(VERSION))).unwrap();
        let check = |bytes: &[u8]| check_feed(&release.0, VERSION, bytes);
        assert!(check(&release.feed(VERSION, &sha)).is_ok());
        assert!(check(&release.feed("9.9.8", &sha)).is_err());
        assert!(check(&release.feed(VERSION, &"0".repeat(64))).is_err());
    }

    #[test]
    fn a_repackaged_file_no_longer_matches_the_checksums() {
        for name in [setup_name(VERSION), zip_name(VERSION)] {
            let release = Release::new("deviceout-repackaged");
            assert!(check_sums(&release.0, VERSION).is_ok());
            fs::write(release.0.join(&name), b"again").unwrap();
            assert!(check_sums(&release.0, VERSION).is_err(), "{name}");
        }
    }

    #[test]
    fn a_key_the_plugin_does_not_trust_signs_nothing() {
        let release = Release::new("deviceout-key");
        assert!(write_feed(&release.0, VERSION, &[7; 32]).is_err());
        assert!(!release.0.join(FEED_NAME).exists());
    }

    #[test]
    fn an_unsigned_feed_is_not_uploaded() {
        let release = Release::new("deviceout-unsigned");
        let sha = deviceout_update::sha256_file(&release.0.join(setup_name(VERSION))).unwrap();
        fs::write(release.0.join(FEED_NAME), release.feed(VERSION, &sha)).unwrap();
        fs::write(release.0.join(SIG_NAME), [0; 64]).unwrap();
        assert!(check_release(&release.0, VERSION).is_err());
    }
}
