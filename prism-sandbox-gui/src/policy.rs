use std::collections::BTreeSet;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::{Access, App, Options, PRESETS, fs};

// Each opt-out needs a consequence in the review, not just a switch.
pub const GRANTS: &[(&str, &str, &str)] = &[
    ("ssh", "SSH keys", "Mods can read private keys and SSH configuration."),
    ("browsers", "Browser profiles", "Cookies and signed-in sessions may be exposed."),
    ("accounts", "Prism accounts", "Mods can read accounts.json, including other accounts."),
    ("instances", "Other instances", "Mods can read other packs, their worlds and settings."),
    ("home", "Entire home folder", "Includes documents, keys, accounts and browser data, even if unchecked above."),
    ("wayland", "Wayland display", "Mods can talk to your compositor, including screen capture protocols."),
    ("input", "Input devices", "Mods may record keystrokes from other apps."),
    ("session_bus", "Session bus", "Mods can issue commands to desktop services."),
    ("environment", "Host environment", "Environment variables may contain API keys and other secrets."),
    ("gpu_cards", "GPU card nodes", "Mods can access display controls, not just rendering."),
    ("devices", "All devices", "Includes input, cameras and disks your user can access."),
    ("abstract_sockets", "Abstract sockets", "On a shared network, mods may reach desktop services such as X11."),
    ("userns", "Nested user namespaces", "Mods can create more namespaces and reach more kernel interfaces."),
    ("no_seccomp", "Turn off seccomp", "Forbidden system calls no longer stop the game."),
    ("no_self_check", "Skip preflight", "Java can start without verifying sandbox isolation."),
    ("write_game", "Write game files", "Mods can persist code that may later run without sandboxing."),
    ("backups", "World backups", "Makes this instance’s backups visible to mods."),
    ("write_runtime", "Write shared runtime", "Mods can replace Java or shared libraries used by other packs."),
    ("host_tmp", "Host /tmp", "Other applications’ temporary files and sockets may be accessible."),
    ("host_pid", "Host processes", "Mods may inspect or signal other processes."),
    ("host_ipc", "Host IPC", "Mods can reach shared memory and message queues."),
    ("host_uts", "Host name", "Reveals the computer’s host and domain names."),
    ("host_cgroup", "Host cgroups", "Exposes host control group information."),
];

/// Folders many mods expect: name, key in user-dirs.dirs, and why to share it.
/// Each becomes an ordinary mount, so the wrapper needs no change for a new one.
pub const COMMON: &[(&str, &str, &str)] =
    &[("Downloads", "XDG_DOWNLOAD_DIR", "Some mods look here for files you download by hand.")];

/// Where the desktop keeps a `COMMON` folder.
pub fn common_path(home: &Path, config_home: &Path, name: &str, key: &str) -> String {
    let dirs = fs::read_to_string(config_home.join("user-dirs.dirs")).unwrap_or_default();
    dirs.lines()
        .find_map(|line| line.trim().strip_prefix(key)?.strip_prefix("=\"")?.strip_suffix('"'))
        .map(|value| match value.strip_prefix("$HOME") {
            Some(rest) => home.join(rest.trim_start_matches('/')),
            None => value.into(),
        })
        // The home folder itself means the desktop has no such folder.
        .filter(|path| path.is_absolute() && path != home)
        .map_or_else(|| home.join(name), |path| path.components().collect())
        .display()
        .to_string()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mount {
    pub path: String,
    pub writable: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    #[serde(flatten)]
    pub base: Options,
    #[serde(default, deserialize_with = "unique_grants", skip_serializing_if = "BTreeSet::is_empty")]
    pub allow: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mounts: Vec<Mount>,
}

fn unique_grants<'de, D: serde::Deserializer<'de>>(input: D) -> Result<BTreeSet<String>, D::Error> {
    let ids = Vec::<String>::deserialize(input)?;
    let count = ids.len();
    let unique = BTreeSet::from_iter(ids);
    if unique.len() != count {
        return Err(serde::de::Error::custom("Duplicate access key"));
    }
    Ok(unique)
}

impl From<Options> for Policy {
    fn from(base: Options) -> Self {
        Self { base, ..Self::default() }
    }
}

impl Policy {
    pub fn exceptions(&self) -> usize {
        self.allow.len() + self.mounts.len()
    }

    fn check(&self, home: &Path) -> Result<(), String> {
        if let Some(id) = self.allow.iter().find(|id| !GRANTS.iter().any(|g| g.0 == *id)) {
            return Err(format!("Unknown sandbox exception: {id}"));
        }
        let prism = home.join(".local/share/PrismLauncher");
        for (n, mount) in self.mounts.iter().enumerate() {
            let path = Path::new(&mount.path);
            if !path.is_absolute()
                || mount.path.split('/').skip(1).any(|part| matches!(part, "" | "." | ".."))
                || mount.path.chars().any(char::is_control)
                || ["/dev", "/proc", "/sys", "/run", "/etc", "/usr", "/bin", "/sbin", "/lib", "/lib64"]
                    .iter()
                    .any(|root| path.starts_with(root))
                || path.starts_with(&prism)
                || prism.starts_with(path)
                || self.mounts[..n]
                    .iter()
                    .any(|other| path.starts_with(&other.path) || Path::new(&other.path).starts_with(path))
            {
                return Err(format!(
                    "Choose an absolute path outside system, Prism and existing mounts: {}",
                    mount.path
                ));
            }
        }
        Ok(())
    }

    pub fn validate(&self, home: &Path) -> Result<(), String> {
        self.check(home)?;
        for mount in &self.mounts {
            let path = Path::new(&mount.path);
            if !path.canonicalize().is_ok_and(|real| real == path) || !(path.is_file() || path.is_dir()) {
                return Err(format!("Choose an existing file or folder without links: {}", mount.path));
            }
        }
        Ok(())
    }
}

pub fn parse(raw: &[u8], home: &Path) -> Result<Access, String> {
    // Match the wrapper: never let a duplicate folder silently replace a stricter policy.
    struct Policies;
    impl<'de> serde::de::Visitor<'de> for Policies {
        type Value = Access;

        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("an object of named sandbox policies")
        }

        fn visit_map<M: serde::de::MapAccess<'de>>(self, mut map: M) -> Result<Access, M::Error> {
            let mut policies = Access::new();
            while let Some((name, policy)) = map.next_entry()? {
                if policies.insert(name, policy).is_some() {
                    return Err(serde::de::Error::custom("Duplicate sandbox policy name"));
                }
            }
            Ok(policies)
        }
    }
    let mut json = serde_json::Deserializer::from_slice(raw);
    let config = serde::Deserializer::deserialize_map(&mut json, Policies).map_err(|e| e.to_string())?;
    json.end().map_err(|e| e.to_string())?;
    for policy in config.values() {
        policy.check(home)?;
    }
    Ok(config)
}

pub(crate) fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name == name.trim()
        && name.chars().count() <= 48
        && !name.chars().any(char::is_control)
        && !PRESETS.iter().any(|(preset, _)| preset.eq_ignore_ascii_case(name))
}

impl App {
    fn read_profiles(&self) -> Result<Access, String> {
        let path = self.config_path.with_file_name("profiles.json");
        match fs::read(&path) {
            Ok(raw) => {
                let profiles = parse(&raw, &self.home)?;
                if let Some(name) = profiles.keys().find(|s| !valid_name(s)) {
                    return Err(format!("Invalid profile name: {name}"));
                }
                Ok(profiles)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Access::new()),
            Err(e) => Err(format!("Cannot read {}: {e}", path.display())),
        }
    }

    pub fn load_profiles(&mut self) {
        (self.profiles, self.profile_error) = match self.read_profiles() {
            Ok(profiles) => (profiles, None),
            Err(e) => (Access::new(), Some(e)),
        };
    }

    pub fn save_profile(&mut self, name: &str, value: Option<Policy>) -> Result<(), String> {
        if !valid_name(name) {
            return Err("Choose a unique name of 1–48 characters, not a built-in profile.".into());
        }
        let mut profiles = self.read_profiles()?;
        if profiles != self.profiles {
            return Err("Profiles changed on disk. Refresh before saving.".into());
        }
        if let Some(policy) = value {
            policy.validate(&self.home)?;
            profiles.insert(name.into(), policy);
        } else if profiles.remove(name).is_none() {
            return Err(format!("Unknown profile: {name}"));
        }
        Self::save(&self.config_path.with_file_name("profiles.json"), &profiles).map_err(|e| e.to_string())?;
        self.profiles = profiles;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downloads_follow_the_desktop_setting_unless_it_is_the_home_folder() {
        let root = tempfile::tempdir().unwrap();
        let home = Path::new("/home/user");
        let path = || common_path(home, root.path(), "Downloads", "XDG_DOWNLOAD_DIR");
        assert_eq!(path(), "/home/user/Downloads");
        for (value, expected) in [
            ("$HOME/İndirilenler", "/home/user/İndirilenler"),
            ("/data/get/", "/data/get"),
            ("$HOME/", "/home/user/Downloads"),
            ("relative", "/home/user/Downloads"),
        ] {
            let dirs = format!("# XDG_DOWNLOAD_DIR=\"/no\"\nXDG_DOWNLOAD_DIR=\"{value}\"\n");
            fs::write(root.path().join("user-dirs.dirs"), dirs).unwrap();
            assert_eq!(path(), expected);
        }
    }
}
