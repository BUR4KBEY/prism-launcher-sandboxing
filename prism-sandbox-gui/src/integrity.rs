//! Offline comparison with the package manifest. Its signature is verified separately.
use std::fs::{self, File};
use std::io::{self, ErrorKind};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use rustix::fs::{Mode, OFlags, openat};
use serde::Serialize;
use sha2::{Digest, Sha256};

pub const REPO: &str = "https://github.com/BUR4KBEY/prism-launcher-sandboxing";
pub const RELEASE: &str =
    concat!("https://github.com/BUR4KBEY/prism-launcher-sandboxing/releases/tag/v", env!("CARGO_PKG_VERSION"));
const JAR: &str = "sandboxcheck.jar";
const APP: &str = "prism-sandbox-gui";

#[derive(Default, Serialize)]
pub struct Status {
    pub app: String,
    pub app_ok: bool,
    /// The JAR bundled with the app.
    pub plugin: String,
    pub plugin_ok: bool,
    /// A `sandboxcheck.jar` is in the instance's mods folder.
    pub installed: bool,
    /// It is there, but it is not the bundled one.
    pub mismatch: bool,
    pub verified: bool,
    pub available: bool,
    pub requirement: Option<&'static str>,
    pub warning: Option<String>,
}

impl Status {
    /// Why SandboxCheck can't be switched on or off here.
    pub fn refusal(&self) -> &str {
        self.warning.as_deref().or(self.requirement).unwrap_or(&self.plugin)
    }
}

pub fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn digest(mut file: File) -> io::Result<String> {
    let mut hash = Sha256::new();
    io::copy(&mut file, &mut hash)?;
    Ok(format!("{:x}", hash.finalize()))
}

fn expected<'a>(manifest: &'a str, name: &str) -> io::Result<&'a str> {
    manifest
        .lines()
        .filter_map(|line| line.split_once("  "))
        .find_map(|(sha, file)| {
            (name == file && sha.len() == 64 && sha.bytes().all(|c| c.is_ascii_hexdigit())).then_some(sha)
        })
        .ok_or_else(|| io::Error::other(format!("Missing SHA-256 for {name}")))
}

/// The package's data directory, next to this executable's `bin`.
pub fn release() -> io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    Ok(exe
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| io::Error::other("Missing package directory"))?
        .join("share/prism-sandbox"))
}

// Pin each parent: a linked mods directory must never redirect installation or removal.
fn mods(home: &Path, folder: &str, install: bool) -> io::Result<File> {
    if folder.is_empty() || folder.contains('/') || matches!(folder, "." | "..") {
        return Err(io::Error::other("Invalid instance folder"));
    }
    let mut dir = File::open(home)?;
    let flags = OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    for part in [".local", "share", "PrismLauncher", "instances", folder, "minecraft"] {
        dir = openat(&dir, part, flags, Mode::empty())?.into();
    }
    if install {
        match rustix::fs::mkdirat(&dir, "mods", Mode::RWXU) {
            Ok(()) | Err(rustix::io::Errno::EXIST) => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(openat(&dir, "mods", flags, Mode::empty())?.into())
}

fn compatible(home: &Path, folder: &str) -> bool {
    let path = home.join(".local/share/PrismLauncher/instances").join(folder).join("mmc-pack.json");
    let Some(pack) = fs::read(path).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) else {
        return false;
    };
    let Some(parts) = pack["components"].as_array() else { return false };
    let version = |uid: &str| parts.iter().find(|p| p["uid"] == uid)?.get("version")?.as_str();
    version("net.minecraft") == Some("1.21.1") && version("net.neoforged").is_some_and(|v| v.starts_with("21.1."))
}

fn jar_hash(path: &Path) -> io::Result<String> {
    let file =
        File::options().read(true).custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32).open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("Not a regular JAR"));
    }
    digest(file)
}

fn inspect_package(home: &Path, folder: Option<&str>, package: &Path, executable: &Path) -> io::Result<Status> {
    let manifest = fs::read_to_string(package.join("SHA256SUMS"))?;
    // The running image cannot change. Recheck the manifest and JARs on focus.
    static IMAGE: std::sync::LazyLock<io::Result<String>> =
        std::sync::LazyLock::new(|| File::open("/proc/self/exe").and_then(digest));
    let app = if executable == Path::new("/proc/self/exe") {
        IMAGE.as_ref().map_err(|e| io::Error::other(e.to_string()))?.clone()
    } else {
        digest(File::open(executable)?)?
    };
    let sha = expected(&manifest, JAR)?;
    let mut status = Status {
        app_ok: app == expected(&manifest, APP)?,
        app: format!("App · {app}"),
        plugin_ok: jar_hash(&package.join(JAR)).is_ok_and(|actual| actual == sha),
        plugin: format!("SandboxCheck 1.0.0 · {sha}"),
        ..Status::default()
    };
    let mut issues = Vec::new();
    if !status.app_ok {
        issues.push("App SHA-256 mismatch".to_string());
    }
    if !status.plugin_ok {
        issues.push("Bundled SandboxCheck missing or SHA-256 mismatch".to_string());
    }
    if let Some(folder) = folder {
        let result = mods(home, folder, false)
            .and_then(|dir| jar_hash(&PathBuf::from(format!("/proc/self/fd/{}", dir.as_raw_fd())).join(JAR)));
        match result {
            Err(e) if e.kind() == ErrorKind::NotFound => (),
            Err(e) => issues.push(format!("Cannot verify {folder}/{JAR}: {e}")),
            Ok(actual) => {
                status.installed = true;
                status.mismatch = actual != sha;
                if status.mismatch {
                    issues.push(format!("{folder}: SandboxCheck SHA-256 mismatch. Update or remove it in the app."));
                }
            }
        }
        status.available = issues.is_empty() && (status.installed || compatible(home, folder));
        if !status.available && issues.is_empty() {
            status.requirement = Some("Requires Minecraft 1.21.1 and NeoForge 21.1.x.");
        }
    }
    status.verified = issues.is_empty();
    if !status.verified {
        status.warning = Some(issues.join(" · "));
    }
    Ok(status)
}

pub fn inspect(home: &Path, folder: Option<&str>) -> Status {
    release().and_then(|package| inspect_package(home, folder, &package, Path::new("/proc/self/exe"))).unwrap_or_else(
        |e| Status {
            app: format!("Unverified · cannot read package hashes: {e}"),
            plugin: "SandboxCheck unavailable without the release package and SHA256SUMS.".into(),
            warning: (!cfg!(debug_assertions))
                .then(|| "Cannot verify app or SandboxCheck. Check the release package.".into()),
            ..Status::default()
        },
    )
}

/// `repair` allows replacing or deleting a JAR that is not the bundled one.
/// Only pass it when the user asked for exactly that.
pub fn set_plugin(home: &Path, folder: &str, enabled: bool, repair: bool) -> Result<(), String> {
    if let Some(block) = crate::prism::blocked(home, Path::new("/proc")) {
        return Err(crate::blocked_text(&block));
    }
    let status = inspect(home, Some(folder));
    if !status.available && !(repair && status.mismatch) {
        return Err(status.refusal().to_owned());
    }
    if status.installed == enabled && !repair {
        return Ok(());
    }
    let package = release().map_err(|e| e.to_string())?;
    change(home, folder, enabled, repair, &package).map_err(|e| format!("Cannot change SandboxCheck: {e}"))
}

fn change(home: &Path, folder: &str, enabled: bool, repair: bool, package: &Path) -> io::Result<()> {
    let manifest = fs::read_to_string(package.join("SHA256SUMS"))?;
    let sha = expected(&manifest, JAR)?;
    let dir = mods(home, folder, enabled)?;
    let parent = PathBuf::from(format!("/proc/self/fd/{}", dir.as_raw_fd()));
    let path = parent.join(JAR);
    match jar_hash(&path) {
        Ok(actual) if actual != sha && !repair => {
            return Err(io::Error::other("Unrecognized JAR; refusing to replace or delete it"));
        }
        Ok(_) if !enabled => return fs::remove_file(path),
        Ok(actual) if actual == sha => return Ok(()),
        Ok(_) => {}
        Err(e) if e.kind() == ErrorKind::NotFound && enabled => {}
        Err(e) => return Err(e),
    }
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    io::copy(&mut File::open(package.join(JAR))?, &mut temp)?;
    if digest(temp.reopen()?)? != sha {
        return Err(io::Error::other("Bundled SandboxCheck SHA-256 mismatch"));
    }
    if repair {
        temp.persist(path)?;
    } else {
        temp.persist_noclobber(path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checks_both_copies_and_never_replaces_unknown_mods() {
        let root = tempfile::tempdir().unwrap();
        let home = root.path();
        let pack = home.join(".local/share/PrismLauncher/instances/Test");
        let game = pack.join("minecraft");
        fs::create_dir_all(&game).unwrap();
        let app = home.join(APP);
        fs::write(&app, "app").unwrap();
        fs::write(home.join(JAR), "mod").unwrap();
        fs::write(
            home.join("SHA256SUMS"),
            format!("{:x}  {APP}\n{:x}  {JAR}\n", Sha256::digest(b"app"), Sha256::digest(b"mod")),
        )
        .unwrap();
        let check = || inspect_package(home, Some("Test"), home, &app).unwrap();
        assert!(!check().available);
        fs::write(pack.join("mmc-pack.json"),r#"{"components":[{"uid":"net.minecraft","version":"1.21.1"},{"uid":"net.neoforged","version":"21.1.268"}]}"#).unwrap();
        assert!(check().available);
        change(home, "Test", true, false, home).unwrap();
        assert!(check().installed && !check().mismatch);
        change(home, "Test", false, false, home).unwrap();
        let installed = game.join("mods").join(JAR);
        assert!(!installed.exists());
        fs::write(&installed, "user file").unwrap();
        assert!(check().warning.unwrap().contains("SandboxCheck SHA-256 mismatch"));
        for enabled in [true, false] {
            assert!(change(home, "Test", enabled, false, home).is_err());
        }
        assert_eq!(fs::read(&installed).unwrap(), b"user file");
        // Asked for explicitly: update puts the bundled JAR there, remove deletes it.
        change(home, "Test", true, true, home).unwrap();
        assert!(check().verified && check().installed);
        fs::write(&installed, "user file").unwrap();
        change(home, "Test", false, true, home).unwrap();
        assert!(!installed.exists());
        fs::write(&installed, "user file").unwrap();
        fs::rename(game.join("mods"), game.join("backup")).unwrap();
        std::os::unix::fs::symlink(home, game.join("mods")).unwrap();
        assert!(change(home, "Test", false, true, home).is_err());
        assert_eq!(fs::read(home.join(JAR)).unwrap(), b"mod");
        fs::rename(game.join("mods"), game.join("link")).unwrap();
        fs::rename(game.join("backup"), game.join("mods")).unwrap();
        fs::write(home.join(JAR), "changed").unwrap();
        assert!(check().warning.unwrap().contains("Bundled SandboxCheck"));
        // A damaged bundle never replaces anything.
        assert!(change(home, "Test", true, true, home).is_err());
        assert_eq!(fs::read(&installed).unwrap(), b"user file");
        fs::write(&app, "changed").unwrap();
        assert!(check().warning.unwrap().contains("App SHA-256 mismatch"));
    }
}
