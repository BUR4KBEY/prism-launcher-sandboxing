//! Prism Launcher's own settings: which wrapper command each instance runs,
//! and "Apply to Prism", which points all of them at the sandbox.
//!
//! These files are the user's data. Only the `WrapperCommand` line is ever
//! changed, and never while Prism runs, because Prism rewrites them on exit.

use std::fs;
use std::io::{self, Write};
use std::ops::Range;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use crate::Options;

/// The wrapper this app was built with. Apply installs exactly this version.
pub const WRAPPER: &str = include_str!("../../prism-sandbox");
const KEY: &str = "WrapperCommand";

/// What a wrapper command does, judged against the installed wrapper's path.
#[derive(Clone, Debug, PartialEq)]
pub enum Wrap {
    Empty,
    /// The sandbox, plus whatever these flags grant on top of the app's settings.
    Sandbox(Options),
    Other(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Guard {
    /// Uses Prism's global wrapper command, which is the sandbox.
    Global,
    /// Overrides Prism's commands with its own, which is the sandbox.
    Own,
    /// Launches without the sandbox. The text says why.
    Exposed(String),
}

#[derive(Clone, Debug)]
pub struct Instance {
    pub folder: String,
    pub name: String,
    /// Minecraft version and mod loader, empty if unknown.
    pub meta: String,
    pub guard: Guard,
    /// Granted by flags in the wrapper command, which the app's switches cannot take away.
    pub flags: Options,
    /// Has its own pre-launch or post-exit command. Those run outside the sandbox.
    pub hooks: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Installed {
    Missing,
    Outdated,
    Current,
}

pub struct Prism {
    pub wrapper: PathBuf,
    pub installed: Installed,
    pub global: Wrap,
    pub instances: Vec<Instance>,
    pub error: Option<String>,
}

impl Prism {
    pub fn read(home: &Path) -> Self {
        let wrapper = home.join(".local/bin/prism-sandbox");
        let installed = match fs::read(&wrapper) {
            Ok(script) if script == WRAPPER.as_bytes() && is_executable(&wrapper) => Installed::Current,
            Ok(_) => Installed::Outdated,
            Err(_) => Installed::Missing,
        };
        let command = wrapper.to_string_lossy();
        let root = home.join(".local/share/PrismLauncher");
        let mut error = None;
        let global = match fs::read_to_string(root.join("prismlauncher.cfg")) {
            Ok(cfg) => classify(&value(&cfg, KEY), &command),
            Err(err) => {
                if err.kind() != io::ErrorKind::NotFound {
                    error = Some(format!("Cannot read {}: {err}", root.join("prismlauncher.cfg").display()));
                }
                Wrap::Empty
            }
        };
        let mut instances = Vec::new();
        match fs::read_dir(root.join("instances")) {
            Ok(entries) => instances.extend(entries.flatten().filter_map(|entry| {
                // Instances are folders with an instance.cfg.
                let cfg = fs::read_to_string(entry.path().join("instance.cfg")).ok()?;
                let folder = entry.file_name().into_string().ok()?;
                let own = value(&cfg, "OverrideCommands") == "true";
                let (wrap, whose) =
                    if own { (classify(&value(&cfg, KEY), &command), "Its own") } else { (global.clone(), "Prism's") };
                let (guard, flags) = match wrap {
                    Wrap::Sandbox(flags) => (if own { Guard::Own } else { Guard::Global }, flags),
                    Wrap::Empty => (Guard::Exposed(format!("{whose} wrapper command is empty.")), Options::default()),
                    Wrap::Other(other) => {
                        (Guard::Exposed(format!("{whose} wrapper command is \"{other}\".")), Options::default())
                    }
                };
                let name = Some(value(&cfg, "name")).filter(|name| !name.is_empty()).unwrap_or_else(|| folder.clone());
                let hooks =
                    own && ["PreLaunchCommand", "PostExitCommand"].iter().any(|key| !value(&cfg, key).is_empty());
                Some(Instance { meta: pack_meta(&entry.path()), folder, name, guard, flags, hooks })
            })),
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => error = Some(format!("Cannot read {}: {err}", root.join("instances").display())),
        }
        instances.sort_by_key(|instance| instance.name.to_lowercase());
        Prism { wrapper, installed, global, instances, error }
    }

    pub fn exposed(&self) -> usize {
        self.instances.iter().filter(|instance| matches!(instance.guard, Guard::Exposed(_))).count()
    }

    /// True when Apply would change something.
    pub fn needs_apply(&self) -> bool {
        self.installed != Installed::Current
            || self.global != Wrap::Sandbox(Options::default())
            || self
                .instances
                .iter()
                .any(|instance| matches!(instance.guard, Guard::Exposed(_)) || instance.flags != Options::default())
    }
}

fn is_executable(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|meta| meta.permissions().mode() & 0o111 != 0)
}

fn classify(command: &str, wrapper: &str) -> Wrap {
    let mut words = command.split_whitespace();
    match words.next() {
        None => Wrap::Empty,
        Some(first) if first == wrapper => {
            let mut flags = Options::default();
            for word in words {
                match word {
                    "--keep-saves" => flags.keep_saves = true,
                    "--online" => flags.online = true,
                    "--audio" => flags.audio = true,
                    _ => return Wrap::Other(command.to_owned()),
                }
            }
            Wrap::Sandbox(flags)
        }
        Some(_) => Wrap::Other(command.to_owned()),
    }
}

// "1.21.1 · NeoForge", from the component list Prism keeps beside instance.cfg.
fn pack_meta(instance: &Path) -> String {
    let pack: serde_json::Value = fs::read(instance.join("mmc-pack.json"))
        .ok()
        .and_then(|raw| serde_json::from_slice(&raw).ok())
        .unwrap_or_default();
    let (mut minecraft, mut loader) = (None, None);
    for component in pack["components"].as_array().into_iter().flatten() {
        match component["uid"].as_str() {
            Some("net.minecraft") => minecraft = component["version"].as_str(),
            Some("net.neoforged") => loader = Some("NeoForge"),
            Some("net.minecraftforge") => loader = Some("Forge"),
            Some("net.fabricmc.fabric-loader") => loader = Some("Fabric"),
            Some("org.quiltmc.quilt-loader") => loader = Some("Quilt"),
            _ => {}
        }
    }
    [minecraft, loader.or(minecraft.map(|_| "Vanilla"))].into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

/// Where `key` sits in the General section of a Qt INI file, and where a new
/// General key would go: right after the section's last line.
fn locate(text: &str, key: &str) -> (Option<Range<usize>>, usize) {
    // Qt also reads keys above the first [section] as General.
    let (mut in_general, mut found, mut insert_at, mut offset) = (true, None, 0, 0);
    for line in text.split_inclusive('\n') {
        let range = offset..offset + line.len();
        offset = range.end;
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_general = trimmed == "[General]";
        } else if !in_general || trimmed.is_empty() {
            continue;
        } else if trimmed.split_once('=').is_some_and(|(name, _)| name.trim_end() == key) {
            found = Some(range.clone());
        }
        if in_general {
            insert_at = range.end;
        }
    }
    (found, insert_at)
}

/// The value of a General key, or an empty string if the key is missing.
fn value(text: &str, key: &str) -> String {
    let Some(range) = locate(text, key).0 else {
        return String::new();
    };
    let raw = text[range].split_once('=').map_or("", |(_, raw)| raw.trim());
    // shortcut: undoes only the quoting Qt adds around commas and quotes, not
    // its \x escapes. Enough to recognise a command; upgrade if values are ever shown raw.
    match raw.strip_prefix('"').and_then(|rest| rest.strip_suffix('"')) {
        Some(quoted) => quoted.replace("\\\"", "\"").replace("\\\\", "\\"),
        None => raw.to_owned(),
    }
}

/// The text with General's `key` set to `new`, or `None` if it already is.
/// Every other byte stays as it was.
fn with_value(text: &str, key: &str, new: &str) -> Option<String> {
    if value(text, key) == new && locate(text, key).0.is_some() {
        return None;
    }
    let (found, insert_at) = locate(text, key);
    Some(match found {
        Some(range) => {
            let line = &text[range.clone()];
            let ending = &line[line.trim_end_matches(['\r', '\n']).len()..];
            format!("{}{key}={new}{ending}{}", &text[..range.start], &text[range.end..])
        }
        None => {
            let (before, after) = text.split_at(insert_at);
            let header =
                if text.lines().any(|line| line.trim() == "[General]") || insert_at > 0 { "" } else { "[General]\n" };
            let gap = if before.is_empty() || before.ends_with('\n') { "" } else { "\n" };
            format!("{before}{gap}{header}{key}={new}\n{after}")
        }
    })
}

fn write_atomic(path: &Path, contents: &[u8], mode: u32) -> io::Result<()> {
    // Write beside the target, then rename, so nobody reads half a file.
    let name = path.file_name().expect("a file path").to_string_lossy();
    let temp = path.with_file_name(format!(".{name}.prism-sandbox.tmp"));
    let mut file = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(mode).open(&temp)?;
    // The umask, or a leftover temp file, may have given other permissions.
    file.set_permissions(fs::Permissions::from_mode(mode))?;
    file.write_all(contents)?;
    file.sync_all()?;
    fs::rename(&temp, path)
}

/// Points a cfg file's General `WrapperCommand` at `command`. Returns the old
/// value if the file changed. The first change leaves a `.prism-sandbox.bak` copy.
fn set_wrapper(path: &Path, command: &str) -> io::Result<Option<String>> {
    // Follow a symlinked cfg (dotfile managers), or the rename would replace the link.
    let path = fs::canonicalize(path)?;
    let text = fs::read_to_string(&path)?;
    let Some(updated) = with_value(&text, KEY, command) else {
        return Ok(None);
    };
    let mut backup = path.clone().into_os_string();
    backup.push(".prism-sandbox.bak");
    if !Path::new(&backup).exists() {
        fs::copy(&path, &backup)?;
    }
    write_atomic(&path, updated.as_bytes(), fs::metadata(&path)?.permissions().mode())?;
    Ok(Some(value(&text, KEY)))
}

/// True if a Prism Launcher process exists. `proc` is `/proc`.
pub fn is_running(proc: &Path) -> bool {
    fs::read_dir(proc).into_iter().flatten().flatten().any(|entry| {
        // The program name: all of `comm`, or the first argument in `cmdline`.
        ["comm", "cmdline"].iter().any(|file| {
            fs::read(entry.path().join(file)).is_ok_and(|raw| {
                let program = raw.split(|byte| *byte == 0 || *byte == b'\n').next().unwrap_or_default();
                let name = program.rsplit(|byte| *byte == b'/').next().unwrap_or_default();
                String::from_utf8_lossy(name).to_lowercase().contains("prismlauncher")
            })
        })
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    Changed,
    Unchanged,
    /// Left alone on purpose: the instance uses Prism's wrapper command.
    Inherits,
    Failed,
}

#[derive(Clone, Debug)]
pub struct Step {
    pub outcome: Outcome,
    pub what: String,
    pub detail: String,
}

/// Why Apply did nothing at all.
#[derive(Clone, Debug)]
pub struct Refusal {
    pub title: &'static str,
    pub detail: String,
}

/// Installs the wrapper and makes every instance launch through it. Safe to
/// repeat: a second run changes nothing.
pub fn apply(home: &Path, proc: &Path) -> Result<Vec<Step>, Refusal> {
    let wrapper = home.join(".local/bin/prism-sandbox");
    // Prism splits the command on spaces and expands $VARIABLES, and Qt quotes
    // or escapes the rest. Only write a path that needs none of that.
    let command = wrapper
        .to_str()
        .filter(|path| path.chars().all(|c| c.is_ascii_alphanumeric() || "/._-+@".contains(c)))
        .ok_or_else(|| Refusal {
            title: "This home folder's path can't be used",
            detail: format!(
                "{} has a space or another character that Prism's settings file would need to quote. \
                 Only letters, digits and / . _ - + @ are safe. Install the wrapper by hand at a simpler \
                 path and set it in Prism under Settings > Custom Commands.",
                wrapper.display()
            ),
        })?;
    if is_running(proc) {
        return Err(Refusal {
            title: "Close Prism Launcher first",
            detail: "Prism is running. It rewrites its settings when it exits, which would undo this. \
                     Close it, then apply again."
                .to_owned(),
        });
    }
    let root = home.join(".local/share/PrismLauncher");
    let cfg = root.join("prismlauncher.cfg");
    if !cfg.is_file() {
        return Err(Refusal {
            title: "Prism's settings weren't found",
            detail: format!("{} does not exist. Start Prism Launcher once, close it, then apply again.", cfg.display()),
        });
    }

    let mut steps = Vec::new();
    let Prism { installed, instances, .. } = Prism::read(home);
    if installed == Installed::Current {
        steps.push(Step {
            outcome: Outcome::Unchanged,
            what: "Wrapper".to_owned(),
            detail: format!("{command} is up to date"),
        });
    } else {
        fs::create_dir_all(home.join(".local/bin"))
            .and_then(|()| write_atomic(&wrapper, WRAPPER.as_bytes(), 0o755))
            .map_err(|err| Refusal {
                title: "The wrapper couldn't be installed",
                detail: format!("{command}: {err}"),
            })?;
        let verb = if installed == Installed::Missing { "Installed" } else { "Updated" };
        steps.push(Step { outcome: Outcome::Changed, what: "Wrapper".to_owned(), detail: format!("{verb} {command}") });
    }

    let mut point = |what: String, path: &Path, noun: &str| {
        let (outcome, detail) = match set_wrapper(path, command) {
            Ok(None) => (Outcome::Unchanged, format!("{noun} already runs the sandbox")),
            Ok(Some(old)) if old.is_empty() => (Outcome::Changed, format!("{noun} now runs the sandbox. It was empty")),
            Ok(Some(old)) => (Outcome::Changed, format!("{noun} now runs the sandbox. It was \"{old}\"")),
            Err(err) => (Outcome::Failed, format!("{}: {err}", path.display())),
        };
        steps.push(Step { outcome, what, detail });
    };
    point("Prism".to_owned(), &cfg, "The global wrapper command");
    let mut inherits = Vec::new();
    for instance in instances {
        let path = root.join("instances").join(&instance.folder).join("instance.cfg");
        // Turning OverrideCommands on would silently drop Prism's global
        // pre-launch and post-exit commands for the instance, so only
        // instances that already override get their own command set.
        if fs::read_to_string(&path).is_ok_and(|text| value(&text, "OverrideCommands") == "true") {
            point(instance.name, &path, "Its own wrapper command");
        } else {
            inherits.push(Step {
                outcome: Outcome::Inherits,
                what: instance.name,
                detail: "Uses Prism's wrapper command".to_owned(),
            });
        }
    }
    steps.extend(inherits);
    Ok(steps)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GLOBAL: &str = "# kept comment\n[General]\nApplicationTheme=dark\nWrapperCommand=mangohud --dlsym\n\
                          PreLaunchCommand=\"echo \\\"hi\\\", there\"\n\n[Other]\nWrapperCommand=untouched\n";

    fn home(global: &str, instances: &[(&str, &str)]) -> tempfile::TempDir {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().join(".local/share/PrismLauncher");
        fs::create_dir_all(root.join("instances")).unwrap();
        fs::write(root.join("prismlauncher.cfg"), global).unwrap();
        for (folder, cfg) in instances {
            fs::create_dir(root.join("instances").join(folder)).unwrap();
            fs::write(root.join("instances").join(folder).join("instance.cfg"), cfg).unwrap();
        }
        fs::create_dir(home.path().join("proc")).unwrap();
        home
    }

    fn run(home: &tempfile::TempDir) -> Result<Vec<Step>, Refusal> {
        apply(home.path(), &home.path().join("proc"))
    }

    fn read(home: &tempfile::TempDir, file: &str) -> String {
        fs::read_to_string(home.path().join(".local/share/PrismLauncher").join(file)).unwrap()
    }

    #[test]
    fn apply_changes_only_the_general_wrapper_command() {
        let own = "[General]\r\nOverrideCommands=true\r\nWrapperCommand=\r\nname=Own\r\n";
        let inherits = "[General]\nOverrideCommands=false\nWrapperCommand=gamemoderun\nname=Inherits\n";
        let home = home(GLOBAL, &[("own", own), ("inherits", inherits)]);
        let wrapper = home.path().join(".local/bin/prism-sandbox");
        let command = wrapper.to_str().unwrap();

        let steps = run(&home).unwrap();

        assert_eq!(fs::read_to_string(&wrapper).unwrap(), WRAPPER);
        assert_eq!(fs::metadata(&wrapper).unwrap().permissions().mode() & 0o777, 0o755);
        assert_eq!(read(&home, "prismlauncher.cfg"), GLOBAL.replacen("mangohud --dlsym", command, 1));
        assert_eq!(
            read(&home, "instances/own/instance.cfg"),
            own.replacen("WrapperCommand=", &format!("WrapperCommand={command}"), 1)
        );
        // Not overriding: Prism's command applies, so the file is left alone.
        assert_eq!(read(&home, "instances/inherits/instance.cfg"), inherits);
        assert!(
            !home.path().join(".local/share/PrismLauncher/instances/inherits/instance.cfg.prism-sandbox.bak").exists()
        );
        assert_eq!(
            steps.iter().map(|step| step.outcome).collect::<Vec<_>>(),
            [Outcome::Changed, Outcome::Changed, Outcome::Changed, Outcome::Inherits]
        );
        let status = Prism::read(home.path());
        assert!(!status.needs_apply());
        assert_eq!(status.instances.iter().map(|i| i.guard.clone()).collect::<Vec<_>>(), [Guard::Global, Guard::Own]);
    }

    #[test]
    fn apply_twice_changes_nothing_and_keeps_the_first_backup() {
        let own = "OverrideCommands=true\nWrapperCommand=mangohud\n";
        let home = home(GLOBAL, &[("own", own)]);
        run(&home).unwrap();
        let after = (read(&home, "prismlauncher.cfg"), read(&home, "instances/own/instance.cfg"));

        let steps = run(&home).unwrap();
        assert!(steps.iter().all(|step| step.outcome == Outcome::Unchanged), "{steps:?}");
        assert_eq!((read(&home, "prismlauncher.cfg"), read(&home, "instances/own/instance.cfg")), after);

        // A later change by the user gets fixed again, but the backup still holds the original.
        fs::write(
            home.path().join(".local/share/PrismLauncher/prismlauncher.cfg"),
            "[General]\nWrapperCommand=other\n",
        )
        .unwrap();
        run(&home).unwrap();
        assert_eq!(read(&home, "prismlauncher.cfg.prism-sandbox.bak"), GLOBAL);
        assert_eq!(read(&home, "instances/own/instance.cfg.prism-sandbox.bak"), own);
    }

    #[test]
    fn apply_refuses_a_path_that_needs_quoting_and_a_running_prism() {
        let spaced = tempfile::Builder::new().prefix("my home").tempdir().unwrap();
        let root = spaced.path().join(".local/share/PrismLauncher");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("prismlauncher.cfg"), GLOBAL).unwrap();
        assert!(apply(spaced.path(), &spaced.path().join("proc")).unwrap_err().detail.contains("quote"));
        assert_eq!(fs::read_to_string(root.join("prismlauncher.cfg")).unwrap(), GLOBAL);
        assert!(!spaced.path().join(".local/bin").exists());

        let home = home(GLOBAL, &[]);
        fs::create_dir(home.path().join("proc/4242")).unwrap();
        fs::write(home.path().join("proc/4242/comm"), "prismlauncher\n").unwrap();
        assert_eq!(run(&home).unwrap_err().title, "Close Prism Launcher first");
        assert_eq!(read(&home, "prismlauncher.cfg"), GLOBAL);
        assert!(!home.path().join(".local/bin").exists());
    }

    #[test]
    fn wrapped_program_name_counts_as_a_running_prism() {
        let proc = tempfile::tempdir().unwrap();
        fs::create_dir(proc.path().join("7")).unwrap();
        fs::write(proc.path().join("7/comm"), "java\n").unwrap();
        fs::write(proc.path().join("7/cmdline"), "/usr/bin/java\0-jar\0prismlauncher.jar\0").unwrap();
        assert!(!is_running(proc.path()));
        fs::write(proc.path().join("7/cmdline"), "/nix/store/x/bin/.prismlauncher-wrapped\0").unwrap();
        assert!(is_running(proc.path()));
    }

    #[test]
    fn a_missing_key_is_added_to_general_without_touching_other_lines() {
        assert_eq!(
            with_value("[General]\nname=A\n\n[UI]\nx=1\n", KEY, "/w").unwrap(),
            "[General]\nname=A\nWrapperCommand=/w\n\n[UI]\nx=1\n"
        );
        // No trailing newline, and Prism's older files with no section header.
        assert_eq!(with_value("name=A", KEY, "/w").unwrap(), "name=A\nWrapperCommand=/w\n");
        assert_eq!(with_value("[UI]\nx=1\n", KEY, "/w").unwrap(), "[General]\nWrapperCommand=/w\n[UI]\nx=1\n");
        assert_eq!(with_value("[General]\nWrapperCommand=\"/w\"\n", KEY, "/w"), None);
    }

    #[test]
    fn status_tells_sandboxed_exposed_and_flagged_instances_apart() {
        let home = home(
            "",
            &[
                ("a", "[General]\nname=A\n"),
                ("b", "[General]\nname=B\nOverrideCommands=true\nWrapperCommand=mangohud\n"),
                (
                    "c",
                    "[General]\nname=C\nOverrideCommands=true\nWrapperCommand=WRAPPER --online --audio\nPreLaunchCommand=echo\n",
                ),
            ],
        );
        let wrapper = home.path().join(".local/bin/prism-sandbox");
        let root = home.path().join(".local/share/PrismLauncher");
        fs::write(root.join("prismlauncher.cfg"), format!("[General]\nWrapperCommand={}\n", wrapper.display()))
            .unwrap();
        let cfg = root.join("instances/c/instance.cfg");
        fs::write(&cfg, fs::read_to_string(&cfg).unwrap().replace("WRAPPER", wrapper.to_str().unwrap())).unwrap();

        let status = Prism::read(home.path());
        assert_eq!(status.installed, Installed::Missing);
        let [a, b, c] = &status.instances[..] else { panic!("three instances") };
        assert_eq!(a.guard, Guard::Global);
        assert!(matches!(&b.guard, Guard::Exposed(why) if why.contains("mangohud")));
        assert_eq!(
            (c.guard.clone(), c.flags, c.hooks),
            (Guard::Own, Options { keep_saves: false, online: true, audio: true }, true)
        );
        assert_eq!(status.exposed(), 1);
    }
}
