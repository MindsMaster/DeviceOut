use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Context, Result};

use deviceout_update::BUNDLE_NAME;

const ISS_RELATIVE: &str = "packaging/deviceout.iss";
const PACKAGE: &str = "deviceout-plugin";
const UPDATER: &str = "deviceout-updater";
pub(crate) const OUT_DIR: &str = "packaging/out";
pub(crate) const SUMS_NAME: &str = "SHA256SUMS.txt";

pub(crate) fn setup_name(version: &str) -> String {
    format!("DeviceOut-Setup-{version}.exe")
}

pub(crate) fn zip_name(version: &str) -> String {
    format!("DeviceOut-{version}-vst3.zip")
}

fn find_iscc() -> Option<PathBuf> {
    if let Ok(output) = Command::new("ISCC.exe").arg("/?").output() {
        if output.status.success() || !output.stdout.is_empty() {
            return Some(PathBuf::from("ISCC.exe"));
        }
    }

    let roots = [
        std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("Programs")),
        std::env::var_os("ProgramFiles(x86)").map(PathBuf::from),
        std::env::var_os("ProgramFiles").map(PathBuf::from),
    ];

    for root in roots.into_iter().flatten() {
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            if !entry
                .file_name()
                .to_string_lossy()
                .starts_with("Inno Setup")
            {
                continue;
            }
            let candidate = entry.path().join("ISCC.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn target_dir() -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("target"))
}

pub fn package(args: &[String]) -> Result<()> {
    nih_plug_xtask::chdir_workspace_root()?;

    let version = env!("CARGO_PKG_VERSION");
    if deviceout_update::release_version(version).is_none() {
        bail!("版本号必须是纯 major.minor.patch，当前为 {version}");
    }
    let skip_build = args.iter().any(|a| a == "--no-build");

    println!("DeviceOut {version} - 安装包");

    let iss = Path::new(ISS_RELATIVE);
    if !iss.is_file() {
        bail!("找不到 Inno 脚本：{}", iss.display());
    }

    if skip_build {
        println!("  跳过构建（--no-build）");
    } else {
        println!("  构建 {PACKAGE}（release）…");
        let build_args = vec!["--release".to_string()];
        let packages = vec![PACKAGE.to_string()];
        nih_plug_xtask::build(&packages, &build_args).context("构建失败")?;
        nih_plug_xtask::bundle(&target_dir(), PACKAGE, &build_args, false)
            .context("打包 .vst3 失败")?;

        println!("  构建 {UPDATER}（release）…");
        let status = Command::new("cargo")
            .args(["build", "-p", UPDATER, "--release", "--bin", UPDATER])
            .status()
            .context("启动 cargo build updater")?;
        if !status.success() {
            bail!("构建 {UPDATER} 失败");
        }
    }

    let bundle = target_dir().join("bundled").join(BUNDLE_NAME);
    if !bundle.is_dir() {
        bail!(
            "找不到 {}，先跑：cargo xtask bundle {PACKAGE} --release",
            bundle.display()
        );
    }

    let updater_exe = target_dir().join("release").join(format!("{UPDATER}.exe"));
    if !updater_exe.is_file() {
        bail!("找不到 {}，先构建 updater", updater_exe.display());
    }

    let Some(iscc) = find_iscc() else {
        bail!(
            "找不到 ISCC.exe。安装：winget install JRSoftware.InnoSetup\n\
             或 https://jrsoftware.org/isdl.php（需 6.3+）"
        );
    };
    println!("  Inno Setup: {}", iscc.display());

    let status = Command::new(&iscc)
        .arg(format!("/DMyAppVersion={version}"))
        .arg(iss)
        .status()
        .with_context(|| format!("启动 {} 失败", iscc.display()))?;

    if !status.success() {
        bail!("Inno Setup 编译失败（退出码 {:?}）", status.code());
    }

    let out_dir = Path::new(OUT_DIR);
    let setup = out_dir.join(setup_name(version));
    if !setup.is_file() {
        bail!("Inno 成功，但找不到产物：{}", setup.display());
    }
    let zip = out_dir.join(zip_name(version));
    write_zip(&bundle, &zip)?;
    let sums = checksums(&[&setup, &zip])?;
    fs::write(out_dir.join(SUMS_NAME), &sums)?;

    println!();
    for path in [&setup, &zip] {
        println!("{}（{} 字节）", path.display(), fs::metadata(path)?.len());
    }
    print!("{sums}");

    Ok(())
}

fn write_zip(bundle: &Path, zip: &Path) -> Result<()> {
    let root = std::env::var_os("SystemRoot").context("读不到 SystemRoot")?;
    // Git 自带的 GNU tar 不支持 zip 须用系统的 bsdtar
    let tar = PathBuf::from(root).join("System32").join("tar.exe");
    let parent = bundle.parent().context("bundle 没有上级目录")?;
    let status = Command::new(&tar)
        .args(["-a", "-c", "-f"])
        .arg(zip)
        .arg("-C")
        .arg(parent)
        .arg(BUNDLE_NAME)
        .status()
        .with_context(|| format!("启动 {} 失败", tar.display()))?;
    if !status.success() {
        bail!("压缩 .vst3 失败（退出码 {:?}）", status.code());
    }
    Ok(())
}

/// 格式与 sha256sum 的输出一致
pub(crate) fn checksums(files: &[&Path]) -> Result<String> {
    let mut out = String::new();
    for path in files {
        let sha = deviceout_update::sha256_file(path)
            .with_context(|| format!("读 {}", path.display()))?;
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .context("产物文件名")?;
        out.push_str(&format!("{sha}  {name}\n"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksums_list_bare_names_in_sha256sum_format() {
        let path = std::env::temp_dir().join(format!("deviceout-sums-{}.bin", std::process::id()));
        fs::write(&path, b"abc").unwrap();
        let name = path.file_name().unwrap().to_str().unwrap();
        assert_eq!(
            checksums(&[&path]).unwrap(),
            format!("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  {name}\n")
        );
        let _ = fs::remove_file(&path);
    }
}
