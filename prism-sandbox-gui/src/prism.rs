//! Prism Launcher's own settings: which command each instance runs, the
//! changes that would point them at the sandbox, and undoing those changes.
//!
//! These files are the user's data. Only `WrapperCommand` is changed, plus,
//! for an instance given its own command, `OverrideCommands`,
//! `PreLaunchCommand` and `PostExitCommand`. Never while Prism runs, because
//! Prism rewrites them on exit.

use std::fs;
use std::io::{self, Write};
use std::ops::Range;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use crate::{Options, STANDARD, integrity};

/// The wrapper this app was built with. It installs exactly this version.
pub const WRAPPER: &str = include_str!("../../prism-sandbox");
const KEY: &str = "WrapperCommand";
const OVERRIDE: &str = "OverrideCommands";
const PRE: &str = "PreLaunchCommand";
const POST: &str = "PostExitCommand";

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
    /// Uses Prism's default command, which is the sandbox.
    Global,
    /// Has its own command, which is the sandbox.
    Own,
    /// Launches without the sandbox. The text says why.
    Exposed(String),
    /// The command is unknown, not necessarily missing.
    Unreadable(String),
}

#[derive(Clone, Debug, PartialEq)]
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
    /// "Override commands" is on: the instance runs its own command.
    pub own: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Installed {
    Missing,
    Outdated,
    /// This app's version, but not linked to the package, so package updates miss it.
    Copied,
    Current,
}

pub struct Prism {
    pub wrapper: PathBuf,
    pub installed: Installed,
    /// SHA-256 of the installed script, if it can be read.
    pub script_sha: Option<String>,
    /// What the installed script gives a sandboxed instance without a settings entry.
    pub fallback: Options,
    pub global: Wrap,
    /// `prismlauncher.cfg` exists. Prism writes it the first time it runs.
    pub configured: bool,
    pub instances: Vec<Instance>,
    pub error: Option<String>,
}

impl Prism {
    pub fn read(home: &Path) -> Self {
        let wrapper = home.join(".local/bin/prism-sandbox");
        let script = fs::read(&wrapper).ok();
        let installed = installed(&wrapper, script.as_deref(), packaged().as_deref());
        // Scripts up to v0.5.0 gave such instances nothing.
        let old = script.as_ref().is_some_and(|script| !String::from_utf8_lossy(script).contains("DEFAULT_ACCESS"));
        let fallback = if old { Options::default() } else { STANDARD };
        let script_sha = script.map(|script| integrity::sha256(&script));
        let command = wrapper.to_string_lossy();
        let root = home.join(".local/share/PrismLauncher");
        let mut error = None;
        let (global, configured) = match fs::read_to_string(root.join("prismlauncher.cfg")) {
            Ok(cfg) => (classify(&value(&cfg, KEY), &command), true),
            Err(err) => {
                if err.kind() != io::ErrorKind::NotFound {
                    error = Some(format!("Cannot read {}: {err}", root.join("prismlauncher.cfg").display()));
                }
                (Wrap::Empty, false)
            }
        };
        let mut instances = Vec::new();
        match fs::read_dir(root.join("instances")) {
            Ok(entries) => instances.extend(entries.flatten().filter_map(|entry| {
                // Instances are folders with an instance.cfg. Prism keeps files
                // such as instgroups.json beside them.
                if !entry.path().is_dir() {
                    return None;
                }
                let folder = entry.file_name().into_string().ok()?;
                let cfg = match fs::read_to_string(entry.path().join("instance.cfg")) {
                    Ok(cfg) => cfg,
                    Err(err) if err.kind() == io::ErrorKind::NotFound => return None,
                    // Listed, so it is not silently left out of what is unprotected.
                    Err(err) => {
                        return Some(Instance {
                            meta: String::new(),
                            name: folder.clone(),
                            guard: Guard::Unreadable(format!("Its instance.cfg can't be read: {err}.")),
                            folder,
                            flags: Options::default(),
                            hooks: false,
                            own: false,
                        });
                    }
                };
                let own = value(&cfg, OVERRIDE) == "true";
                let (wrap, whose) = if own {
                    (classify(&value(&cfg, KEY), &command), "This instance's own command")
                } else {
                    (global.clone(), "Prism's default command")
                };
                let (guard, flags) = match wrap {
                    Wrap::Sandbox(flags) => (if own { Guard::Own } else { Guard::Global }, flags),
                    Wrap::Empty => (Guard::Exposed(format!("{whose} is empty.")), Options::default()),
                    Wrap::Other(other) => {
                        (Guard::Exposed(format!("{whose} runs \"{other}\" instead.")), Options::default())
                    }
                };
                let name = Some(value(&cfg, "name")).filter(|name| !name.is_empty()).unwrap_or_else(|| folder.clone());
                let hooks = own && [PRE, POST].iter().any(|key| !value(&cfg, key).is_empty());
                Some(Instance { meta: pack_meta(&entry.path()), folder, name, guard, flags, hooks, own })
            })),
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => error = Some(format!("Cannot read {}: {err}", root.join("instances").display())),
        }
        instances.sort_by(|a, b| natural(&a.name, &b.name));
        Prism { wrapper, installed, script_sha, fallback, global, configured, instances, error }
    }

    pub fn exposed(&self) -> usize {
        self.instances.iter().filter(|instance| matches!(instance.guard, Guard::Exposed(_))).count()
    }
}

/// Compares names as people read them: case aside, and "Pack 2" before "Pack 10".
pub fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let number = |chars: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut digits = String::new();
                    while let Some(digit) = chars.next_if(char::is_ascii_digit) {
                        digits.push(digit);
                    }
                    digits
                };
                let (x, y) = (number(&mut a), number(&mut b));
                let (x, y) = (x.trim_start_matches('0'), y.trim_start_matches('0'));
                let order = x.len().cmp(&y.len()).then_with(|| x.cmp(y));
                if order.is_ne() {
                    return order;
                }
            }
            (Some(x), Some(y)) => {
                let order = x.to_lowercase().cmp(y.to_lowercase());
                if order.is_ne() {
                    return order;
                }
                a.next();
                b.next();
            }
        }
    }
}

/// The script the package installed with this app. `None` for an app built with cargo.
fn packaged() -> Option<PathBuf> {
    integrity::release().ok().map(|dir| dir.join("prism-sandbox")).filter(|script| script.is_file())
}

fn installed(wrapper: &Path, script: Option<&[u8]>, packaged: Option<&Path>) -> Installed {
    match script {
        None => Installed::Missing,
        Some(script) if script != WRAPPER.as_bytes() || !is_executable(wrapper) => Installed::Outdated,
        Some(_) if packaged.is_some_and(|to| fs::read_link(wrapper).ok().as_deref() != Some(to)) => Installed::Copied,
        Some(_) => Installed::Current,
    }
}

/// Links the script to the package's, so package updates reach it, or writes
/// this app's copy if there is no package.
fn install(wrapper: &Path, packaged: Option<&Path>) -> io::Result<()> {
    fs::create_dir_all(wrapper.parent().expect("a file path"))?;
    let Some(packaged) = packaged else {
        return write_atomic(wrapper, WRAPPER.as_bytes(), 0o755);
    };
    let temp = wrapper.with_file_name(".prism-sandbox.link.tmp");
    match fs::remove_file(&temp) {
        Err(err) if err.kind() != io::ErrorKind::NotFound => return Err(err),
        _ => {}
    }
    symlink(packaged, &temp)?;
    fs::rename(&temp, wrapper)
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
    let raw = raw_value(text, key);
    // shortcut: undoes only the quoting Qt adds around commas and quotes, not
    // its \x escapes. Enough to recognise a command; upgrade if values are ever shown raw.
    match raw.strip_prefix('"').and_then(|rest| rest.strip_suffix('"')) {
        Some(quoted) => quoted.replace("\\\"", "\"").replace("\\\\", "\\"),
        None => raw,
    }
}

/// A General key's value exactly as the file spells it, quotes and escapes included.
fn raw_value(text: &str, key: &str) -> String {
    line(text, key).and_then(|line| line.split_once('=').map(|(_, raw)| raw.trim().to_owned())).unwrap_or_default()
}

/// A General key's line without its line ending, if the key is there.
fn line(text: &str, key: &str) -> Option<String> {
    locate(text, key).0.map(|range| text[range].trim_end_matches(['\r', '\n']).to_owned())
}

/// The text with General's `key` line replaced by `new`, added if missing, or
/// removed if `new` is `None`. Every other byte stays as it was.
fn with_line(text: &str, key: &str, new: Option<&str>) -> String {
    let (found, insert_at) = locate(text, key);
    match (found, new) {
        (Some(range), Some(new)) => {
            let old = &text[range.clone()];
            let ending = &old[old.trim_end_matches(['\r', '\n']).len()..];
            format!("{}{new}{ending}{}", &text[..range.start], &text[range.end..])
        }
        (Some(range), None) => format!("{}{}", &text[..range.start], &text[range.end..]),
        (None, Some(new)) => {
            let (before, after) = text.split_at(insert_at);
            let header =
                if text.lines().any(|line| line.trim() == "[General]") || insert_at > 0 { "" } else { "[General]\n" };
            let gap = if before.is_empty() || before.ends_with('\n') { "" } else { "\n" };
            format!("{before}{gap}{header}{new}\n{after}")
        }
        (None, None) => text.to_owned(),
    }
}

/// The text with General's `key` set to `new`, or `None` if it already is.
#[cfg(test)]
fn with_value(text: &str, key: &str, new: &str) -> Option<String> {
    (value(text, key) != new || locate(text, key).0.is_none())
        .then(|| with_line(text, key, Some(&format!("{key}={new}"))))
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

/// One change to Prism, as listed in the review.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ChangeId {
    /// Install or update the sandbox script.
    Script,
    /// Set Prism's default command to the script.
    Default,
    /// Set this instance's own command to the script ("override commands" is on).
    Own(String),
    /// Turn "override commands" on for this instance and set its command.
    Adopt(String),
    /// Its command is the script plus flags: move the flags into the app.
    MoveFlags(String),
    /// Only ever offered from the selected instance, never from the banner.
    Disable(String),
}

impl ChangeId {
    /// The instance folder this change is for, if it is for one.
    pub fn folder(&self) -> Option<&str> {
        match self {
            ChangeId::Own(folder)
            | ChangeId::Adopt(folder)
            | ChangeId::MoveFlags(folder)
            | ChangeId::Disable(folder) => Some(folder),
            ChangeId::Script | ChangeId::Default => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub id: ChangeId,
    /// "Set Prism's default command".
    pub title: String,
    /// The file it writes.
    pub file: PathBuf,
    pub old: String,
    pub new: String,
    /// What else happens, in plain words. Empty if nothing.
    pub effect: String,
    /// Default command: the instances it reaches, by name.
    pub affects: Vec<String>,
    /// Adopt: the global pre-launch and post-exit commands it copies, as written.
    pub copied: Vec<(&'static str, String)>,
    /// Flags that move into the settings file first, per instance folder.
    pub moves: Vec<(String, Options)>,
    /// Key lines this change writes into `file`. `None` removes the key.
    lines: Vec<(&'static str, Option<String>)>,
}

/// Why no change to Prism can be made right now.
#[derive(Clone, Debug, PartialEq)]
pub enum Blocked {
    /// The home path needs quoting in Prism's files. The text says what to do instead.
    Path(String),
    Running,
}

/// The changes offered together in one review. Confirming makes all of them.
#[derive(Clone)]
pub struct Plan {
    pub changes: Vec<Change>,
    /// Whether the installed script can't run, so command changes need it installed.
    pub script_required: bool,
}

/// The sandbox path as it goes into Prism's files, or why it can't.
fn command(home: &Path) -> Result<String, Blocked> {
    let wrapper = home.join(".local/bin/prism-sandbox");
    // Prism splits the command on spaces and expands $VARIABLES, and Qt quotes
    // or escapes the rest. Only write a path that needs none of that.
    wrapper
        .to_str()
        .filter(|path| path.chars().all(|c| c.is_ascii_alphanumeric() || "/._-+@".contains(c)))
        .map(str::to_owned)
        .ok_or_else(|| {
            Blocked::Path(format!(
                "{} has a space or another character that Prism's settings would need to quote. Install the \
                 script by hand at a path with only letters, digits and / . _ - + @, then set it in Prism under \
                 Settings > Custom commands.",
                wrapper.display()
            ))
        })
}

/// Whether changes to Prism can be made now.
pub fn blocked(home: &Path, proc: &Path) -> Option<Blocked> {
    command(home).err().or_else(|| is_running(proc).then_some(Blocked::Running))
}

fn shown(value: &str) -> String {
    if value.is_empty() { "empty".to_owned() } else { value.to_owned() }
}

fn names_flags(flags: Options) -> String {
    let names = [(flags.keep_saves, "--keep-saves"), (flags.online, "--online"), (flags.audio, "--audio")];
    names.iter().filter(|(on, _)| *on).map(|(_, flag)| *flag).collect::<Vec<_>>().join(" ")
}

/// Prism stops inheriting both hooks when an instance gets its own command.
/// Clear dormant hooks too, so turning on the override never revives them.
fn adopt(change: &mut Change, global: &str) {
    change.lines.insert(0, (OVERRIDE, Some(format!("{OVERRIDE}=true"))));
    for key in [PRE, POST] {
        let raw = raw_value(global, key);
        change.lines.push((key, (!raw.is_empty()).then(|| format!("{key}={raw}"))));
        if !raw.is_empty() {
            change.copied.push((key, raw));
        }
    }
    if !change.effect.is_empty() {
        change.effect.push(' ');
    }
    change.effect += "Turns on \"override commands\" and copies Prism's pre-launch and post-exit commands. \
                      Later edits to those global commands will not reach this instance.";
}

#[cfg(test)]
fn plan(home: &Path) -> Plan {
    pending(home, &Prism::read(home), None)
}

/// Disabling is a separate, explicit request. Never mix it with repairs.
pub fn pending(home: &Path, prism: &Prism, disable: Option<&[String]>) -> Plan {
    let script_required = prism.installed == Installed::Missing || !is_executable(&prism.wrapper);
    let mut changes = Vec::new();
    let Ok(command) = command(home) else {
        return Plan { changes, script_required };
    };
    let root = home.join(".local/share/PrismLauncher");
    if disable.is_none() && prism.installed != Installed::Current {
        let (title, old) = match prism.installed {
            Installed::Missing => ("Install the sandbox script", "missing"),
            Installed::Copied => ("Update the sandbox script", "a copy of this app's version"),
            _ => ("Update the sandbox script", "another version"),
        };
        changes.push(Change {
            id: ChangeId::Script,
            title: title.to_owned(),
            file: prism.wrapper.clone(),
            old: old.to_owned(),
            new: match packaged() {
                Some(script) => format!("a link to {}, which package updates replace", script.display()),
                None => "this app's version".to_owned(),
            },
            effect: String::new(),
            affects: Vec::new(),
            copied: Vec::new(),
            moves: Vec::new(),
            lines: Vec::new(),
        });
    }
    let cfg = root.join("prismlauncher.cfg");
    let global_text = fs::read_to_string(&cfg).unwrap_or_default();
    let global = value(&global_text, KEY);
    if disable.is_none() && prism.configured && global != command {
        let inheriting: Vec<_> = prism
            .instances
            .iter()
            .filter(|instance| !instance.own && !matches!(instance.guard, Guard::Unreadable(_)))
            .collect();
        let global_flags = match &prism.global {
            Wrap::Sandbox(flags) => *flags,
            _ => Options::default(),
        };
        let effect = match &prism.global {
            Wrap::Other(other) => format!("\"{other}\" will no longer run for these instances."),
            Wrap::Sandbox(_) => format!(
                "{} moves into this app for these instances, so nothing that is open closes.",
                names_flags(global_flags)
            ),
            Wrap::Empty => String::new(),
        };
        let moves = if global_flags == Options::default() {
            Vec::new()
        } else {
            inheriting.iter().map(|instance| (instance.folder.clone(), global_flags)).collect()
        };
        changes.push(Change {
            id: ChangeId::Default,
            title: "Set Prism's default command".to_owned(),
            file: cfg.clone(),
            old: shown(&global),
            new: command.clone(),
            effect,
            affects: inheriting.iter().map(|instance| instance.name.clone()).collect(),
            copied: Vec::new(),
            moves,
            lines: vec![(KEY, Some(format!("{KEY}={command}")))],
        });
    }
    for instance in &prism.instances {
        if disable.is_some_and(|folders| !folders.contains(&instance.folder))
            || matches!(instance.guard, Guard::Unreadable(_))
        {
            continue;
        }
        let path = root.join("instances").join(&instance.folder).join("instance.cfg");
        let Ok(text) = fs::read_to_string(&path) else { continue };
        let own_command = value(&text, KEY);
        let base = |id, title: &str, old: String, effect: String| Change {
            id,
            title: format!("{title}: {}", instance.name),
            file: path.clone(),
            old,
            new: command.clone(),
            effect,
            affects: Vec::new(),
            copied: Vec::new(),
            moves: Vec::new(),
            lines: vec![(KEY, Some(format!("{KEY}={command}")))],
        };
        if disable.is_some() {
            let old = if instance.own { &own_command } else { &global };
            if !matches!(classify(old, &command), Wrap::Sandbox(_)) {
                continue;
            }
            let mut change = base(
                ChangeId::Disable(instance.folder.clone()),
                "Disable sandboxing",
                old.clone(),
                "At the next launch, mods in this instance can reach everything you can, including your home folder and SSH keys.".to_owned(),
            );
            change.new = "empty".into();
            change.lines = vec![(KEY, Some(format!("{KEY}=")))];
            if !instance.own {
                adopt(&mut change, &global_text);
            }
            if instance.flags != Options::default() {
                change.moves.push((instance.folder.clone(), instance.flags));
                change.effect += " The app keeps the permissions from this command for when you sandbox it again.";
            }
            changes.push(change);
            continue;
        }
        match (&instance.guard, instance.own) {
            (Guard::Exposed(_), true) => {
                let effect = if own_command.is_empty() {
                    String::new()
                } else {
                    format!("\"{own_command}\" will no longer run for this instance.")
                };
                changes.push(base(
                    ChangeId::Own(instance.folder.clone()),
                    "Set this instance's own command",
                    shown(&own_command),
                    effect,
                ));
            }
            (Guard::Exposed(_), false) => {
                let effect = if global.is_empty() {
                    String::new()
                } else {
                    format!("\"{global}\" will no longer run for this instance.")
                };
                let mut change = base(
                    ChangeId::Adopt(instance.folder.clone()),
                    "Give this instance its own command",
                    format!("Prism's default command ({})", shown(&global)),
                    effect,
                );
                adopt(&mut change, &global_text);
                changes.push(change);
            }
            (Guard::Own, _) if instance.flags != Options::default() => {
                let mut change = base(
                    ChangeId::MoveFlags(instance.folder.clone()),
                    "Move this instance's flags into the app",
                    own_command.clone(),
                    format!(
                        "{} moves into this app, so nothing that is open closes and you can change it here.",
                        names_flags(instance.flags)
                    ),
                );
                change.moves = vec![(instance.folder.clone(), instance.flags)];
                changes.push(change);
            }
            _ => {}
        }
    }
    Plan { changes, script_required }
}

impl Plan {
    pub fn get(&self, id: &ChangeId) -> Option<&Change> {
        self.changes.iter().find(|change| &change.id == id)
    }

    /// Only the changes `keep` asks for, plus the script when their commands can't run without it.
    pub fn pick(mut self, keep: impl Fn(&ChangeId) -> bool) -> Plan {
        let script =
            self.script_required && self.changes.iter().any(|change| change.id != ChangeId::Script && keep(&change.id));
        self.changes.retain(|change| keep(&change.id) || script && change.id == ChangeId::Script);
        self
    }

    /// Everything except the per-instance alternatives to the default command.
    pub fn all(self) -> Plan {
        let has_default = self.get(&ChangeId::Default).is_some();
        self.pick(|id| !(has_default && matches!(id, ChangeId::Adopt(_))))
    }

    /// Flags to move into the settings file before the commands are written.
    pub fn moves(&self) -> impl Iterator<Item = &(String, Options)> {
        self.changes.iter().flat_map(|change| &change.moves)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    Changed,
    Failed,
}

/// One line of a result, per file the run touched.
#[derive(Clone, Debug)]
pub struct Row {
    pub outcome: Outcome,
    /// The instance's name, "Sandbox script" or "Prism's default command".
    pub what: String,
    pub detail: String,
}

/// How to put one file back: each key's line before and after the run.
#[derive(Clone, Debug)]
pub struct Restore {
    path: PathBuf,
    what: String,
    lines: Vec<(&'static str, Option<String>, Option<String>)>,
}

/// What a confirmed run did, and how to undo it.
#[derive(Clone, Debug)]
pub struct Report {
    pub rows: Vec<Row>,
    pub undo: Vec<Restore>,
    /// This report is the undo of an earlier one.
    pub undone: bool,
}

impl Report {
    pub fn failed(&self) -> usize {
        self.rows.iter().filter(|row| row.outcome == Outcome::Failed).count()
    }

    pub fn changed(&self) -> usize {
        self.rows.iter().filter(|row| row.outcome == Outcome::Changed).count()
    }
}

/// Writes `lines` into the cfg at `path`. Returns the restore record, or
/// `None` if the file already had them. The first change leaves a
/// `.prism-sandbox.bak` copy beside it.
fn set_lines(path: &Path, lines: &[(&'static str, Option<String>)], what: &str) -> io::Result<Option<Restore>> {
    // Follow a symlinked cfg (dotfile managers), or the rename would replace the link.
    let path = fs::canonicalize(path)?;
    let text = fs::read_to_string(&path)?;
    let mut updated = text.clone();
    let mut record = Vec::new();
    for (key, new) in lines {
        let old = line(&text, key);
        if old.as_deref().map(str::trim) != new.as_deref() {
            updated = with_line(&updated, key, new.as_deref());
        }
        record.push((*key, old, line(&updated, key)));
    }
    if updated == text {
        return Ok(None);
    }
    let mut backup = path.clone().into_os_string();
    backup.push(".prism-sandbox.bak");
    if !Path::new(&backup).exists() {
        fs::copy(&path, &backup)?;
    }
    write_atomic(&path, updated.as_bytes(), fs::metadata(&path)?.permissions().mode())?;
    Ok(Some(Restore { path, what: what.to_owned(), lines: record }))
}

/// Makes the changes in `plan`, in the order SPEC.md sets:
/// script, `prismlauncher.cfg`, then each `instance.cfg`. The caller checks
/// `blocked` and moves flags into the settings file first. A failed file is
/// reported and the rest continue.
pub fn apply(home: &Path, plan: &Plan) -> Report {
    let wrapper = home.join(".local/bin/prism-sandbox");
    let mut rows = Vec::new();
    let mut undo = Vec::new();
    for change in &plan.changes {
        let what = match &change.id {
            ChangeId::Script => "Sandbox script".to_owned(),
            ChangeId::Default => "Prism's default command".to_owned(),
            _ => change.title.split_once(": ").map_or(change.title.clone(), |(_, name)| name.to_owned()),
        };
        let row = if change.id == ChangeId::Script {
            match install(&wrapper, packaged().as_deref()) {
                Ok(()) => {
                    Row { outcome: Outcome::Changed, what, detail: format!("{} {}", change.title, wrapper.display()) }
                }
                Err(err) => Row { outcome: Outcome::Failed, what, detail: format!("{}: {err}", wrapper.display()) },
            }
        } else {
            match set_lines(&change.file, &change.lines, &what) {
                Ok(restore) => {
                    undo.extend(restore);
                    let detail = match &change.id {
                        ChangeId::Adopt(_) => "Now has its own command, which runs the sandbox".to_owned(),
                        ChangeId::MoveFlags(_) => {
                            format!("Its flags moved into the app. It was \"{}\"", change.old)
                        }
                        ChangeId::Disable(_) => "Now launches without the sandbox".to_owned(),
                        _ => format!("Now runs the sandbox. It was {}", quoted(&change.old)),
                    };
                    Row { outcome: Outcome::Changed, what, detail }
                }
                Err(err) => Row { outcome: Outcome::Failed, what, detail: format!("{}: {err}", change.file.display()) },
            }
        };
        rows.push(row);
    }
    // Failed first, then changed.
    rows.sort_by_key(|row| row.outcome != Outcome::Failed);
    Report { rows, undo, undone: false }
}

fn quoted(value: &str) -> String {
    if value == "empty" { "empty".to_owned() } else { format!("\"{value}\"") }
}

/// Puts back every line `report` changed, file by file. A file edited since
/// is left alone and reported. The caller checks that Prism is closed.
pub fn undo(report: &Report) -> Report {
    let mut rows = Vec::new();
    for restore in &report.undo {
        let result = fs::read_to_string(&restore.path).and_then(|text| {
            if restore.lines.iter().any(|(key, _, new)| line(&text, key) != *new) {
                return Ok(false);
            }
            let old = restore.lines.iter().fold(text, |text, (key, old, _)| with_line(&text, key, old.as_deref()));
            write_atomic(&restore.path, old.as_bytes(), fs::metadata(&restore.path)?.permissions().mode())?;
            Ok(true)
        });
        let what = restore.what.clone();
        rows.push(match result {
            Ok(true) => Row { outcome: Outcome::Changed, what, detail: "Put back as it was".to_owned() },
            Ok(false) => Row {
                outcome: Outcome::Failed,
                what,
                detail: format!("{} changed since, so it was left alone", restore.path.display()),
            },
            Err(err) => Row { outcome: Outcome::Failed, what, detail: format!("{}: {err}", restore.path.display()) },
        });
    }
    rows.sort_by_key(|row| row.outcome != Outcome::Failed);
    Report { rows, undo: Vec::new(), undone: true }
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

    fn read(home: &tempfile::TempDir, file: &str) -> String {
        fs::read_to_string(home.path().join(".local/share/PrismLauncher").join(file)).unwrap()
    }

    fn command(home: &tempfile::TempDir) -> String {
        home.path().join(".local/bin/prism-sandbox").to_str().unwrap().to_owned()
    }

    fn ids(plan: &Plan) -> Vec<ChangeId> {
        plan.changes.iter().map(|change| change.id.clone()).collect()
    }

    fn own(folder: &str) -> ChangeId {
        ChangeId::Own(folder.to_owned())
    }

    fn adopt(folder: &str) -> ChangeId {
        ChangeId::Adopt(folder.to_owned())
    }

    #[test]
    fn plan_lists_each_pending_change_once() {
        let mangohud = "[General]\nname=B\nOverrideCommands=true\nWrapperCommand=mangohud\n";
        let home = home(GLOBAL, &[("a", "[General]\nname=A\n"), ("b", mangohud), ("c", "[General]\nname=C\n")]);
        let plan = plan(home.path());
        assert_eq!(ids(&plan), [ChangeId::Script, ChangeId::Default, adopt("a"), own("b"), adopt("c")]);
        let default = plan.get(&ChangeId::Default).unwrap();
        assert_eq!((default.old.as_str(), default.affects.clone()), ("mangohud --dlsym", vec!["A".into(), "C".into()]));
        assert!(default.effect.contains("mangohud --dlsym"));
        assert!(plan.get(&own("b")).unwrap().effect.contains("mangohud"));
        assert!(plan.script_required);

        // Setup: the default command, not the per-instance alternatives.
        assert_eq!(ids(&plan.clone().all()), [ChangeId::Script, ChangeId::Default, own("b")]);
        // One instance only, plus the script it needs.
        assert_eq!(ids(&plan.clone().pick(|id| *id == adopt("a"))), [ChangeId::Script, adopt("a")]);
        assert_eq!(ids(&plan.clone().pick(|id| *id == ChangeId::Script)), [ChangeId::Script]);
        assert!(plan.clone().pick(|_| false).changes.is_empty());

        // Once everything is done, nothing is pending.
        let report = apply(home.path(), &plan.all());
        assert_eq!(report.failed(), 0);
        assert!(super::plan(home.path()).changes.is_empty());
    }

    #[test]
    fn a_packaged_script_is_linked_so_package_updates_reach_it() {
        let root = tempfile::tempdir().unwrap();
        let wrapper = root.path().join("home/.local/bin/prism-sandbox");
        let package = root.path().join("package-script");
        write_atomic(&package, WRAPPER.as_bytes(), 0o755).unwrap();
        let state = |packaged| installed(&wrapper, fs::read(&wrapper).ok().as_deref(), packaged);

        // A copy from an earlier version is replaced by the link.
        install(&wrapper, None).unwrap();
        assert_eq!((state(None), state(Some(&package))), (Installed::Current, Installed::Copied));
        install(&wrapper, Some(&package)).unwrap();
        assert_eq!(state(Some(&package)), Installed::Current);

        // An app still open from before the update must not put its old script back.
        write_atomic(&package, b"next version", 0o755).unwrap();
        assert_eq!(fs::read(&wrapper).unwrap(), b"next version");
        assert_eq!(state(Some(&package)), Installed::Outdated);
        install(&wrapper, Some(&package)).unwrap();
        assert_eq!(fs::read(&wrapper).unwrap(), b"next version");

        // Uninstalled: nothing runs unsandboxed, and an app without a package writes a copy again.
        fs::remove_file(&package).unwrap();
        assert_eq!(state(None), Installed::Missing);
        install(&wrapper, None).unwrap();
        assert_eq!(state(None), Installed::Current);
        assert!(!package.exists());
    }

    #[test]
    fn apply_changes_only_the_lines_it_lists_and_leaves_inheriting_instances_alone() {
        let own_cfg = "[General]\r\nOverrideCommands=true\r\nWrapperCommand=\r\nname=Own\r\n";
        let inherits = "[General]\nOverrideCommands=false\nWrapperCommand=gamemoderun\nname=Inherits\n";
        let home = home(GLOBAL, &[("own", own_cfg), ("inherits", inherits)]);
        let wrapper = home.path().join(".local/bin/prism-sandbox");
        let command = command(&home);

        let report = apply(home.path(), &plan(home.path()).all());

        assert_eq!(fs::read_to_string(&wrapper).unwrap(), WRAPPER);
        assert_eq!(fs::metadata(&wrapper).unwrap().permissions().mode() & 0o777, 0o755);
        assert_eq!(read(&home, "prismlauncher.cfg"), GLOBAL.replacen("mangohud --dlsym", &command, 1));
        assert_eq!(
            read(&home, "instances/own/instance.cfg"),
            own_cfg.replacen("WrapperCommand=", &format!("WrapperCommand={command}"), 1)
        );
        // Not overriding: Prism's command applies, so the file is left alone.
        assert_eq!(read(&home, "instances/inherits/instance.cfg"), inherits);
        assert!(
            !home.path().join(".local/share/PrismLauncher/instances/inherits/instance.cfg.prism-sandbox.bak").exists()
        );
        assert_eq!((report.changed(), report.failed()), (3, 0));
        let status = Prism::read(home.path());
        assert_eq!(status.instances.iter().map(|i| i.guard.clone()).collect::<Vec<_>>(), [Guard::Global, Guard::Own]);
    }

    #[test]
    fn giving_one_instance_its_own_command_copies_the_global_hooks_and_undo_restores_all_four_lines() {
        let before = "[General]\nname=A\nOverrideCommands=false\nWrapperCommand=old stale value\n";
        let home = home(GLOBAL, &[("a", before), ("b", "[General]\nname=B\n")]);
        let command = command(&home);
        let plan = plan(home.path());
        let change = plan.get(&adopt("a")).unwrap();
        assert_eq!(change.copied, [(PRE, "\"echo \\\"hi\\\", there\"".to_owned())]);
        assert!(change.effect.contains("Later edits"));

        let report = apply(home.path(), &plan.pick(|id| *id == adopt("a")));
        let after = read(&home, "instances/a/instance.cfg");
        assert_eq!(
            after,
            format!(
                "[General]\nname=A\nOverrideCommands=true\nWrapperCommand={command}\n\
                 PreLaunchCommand=\"echo \\\"hi\\\", there\"\n"
            )
        );
        // Prism reads the copied command as it read the global one.
        assert_eq!(value(&after, PRE), value(GLOBAL, PRE));
        // Only this instance changed; the other one and Prism's default stay.
        assert_eq!(read(&home, "prismlauncher.cfg"), GLOBAL);
        assert_eq!(read(&home, "instances/b/instance.cfg"), "[General]\nname=B\n");
        let status = Prism::read(home.path());
        assert_eq!(status.instances[0].guard, Guard::Own);
        assert!(matches!(status.instances[1].guard, Guard::Exposed(_)));

        let undone = undo(&report);
        assert_eq!(undone.failed(), 0);
        assert_eq!(read(&home, "instances/a/instance.cfg"), before);
    }

    #[test]
    fn undo_puts_back_the_exact_old_lines_and_skips_files_edited_since() {
        let quoted = "[General]\r\nOverrideCommands=true\r\nWrapperCommand=\"mangohud, --dlsym\"\r\nname=Q\r\n";
        let home = home(GLOBAL, &[("q", quoted)]);
        let report = apply(home.path(), &plan(home.path()).all());
        assert_eq!(report.undo.len(), 2);

        // The user edits Prism's file after the run: undo must not clobber it.
        let edited = "[General]\nWrapperCommand=something else\n";
        fs::write(home.path().join(".local/share/PrismLauncher/prismlauncher.cfg"), edited).unwrap();

        let undone = undo(&report);
        assert_eq!((undone.changed(), undone.failed()), (1, 1));
        assert_eq!(undone.rows[0].outcome, Outcome::Failed);
        assert_eq!(read(&home, "instances/q/instance.cfg"), quoted);
        assert_eq!(read(&home, "prismlauncher.cfg"), edited);
    }

    #[test]
    fn flags_in_a_command_become_a_move_into_the_settings_file() {
        let flagged = "[General]\nname=F\nOverrideCommands=true\nWrapperCommand=WRAPPER --keep-saves --audio\n";
        let home = home("[General]\nWrapperCommand=WRAPPER --online\n", &[("f", flagged), ("g", "name=G\n")]);
        let command = command(&home);
        for file in ["prismlauncher.cfg", "instances/f/instance.cfg"] {
            let path = home.path().join(".local/share/PrismLauncher").join(file);
            fs::write(&path, fs::read_to_string(&path).unwrap().replace("WRAPPER", &command)).unwrap();
        }
        let plan = plan(home.path());
        let flags = ChangeId::MoveFlags("f".into());
        assert_eq!(ids(&plan), [ChangeId::Script, ChangeId::Default, flags.clone()]);
        assert_eq!(
            plan.moves().cloned().collect::<Vec<_>>(),
            [("g".into(), Options::new(false, true, false)), ("f".into(), Options::new(true, false, true))]
        );
        apply(home.path(), &plan.pick(|id| *id == flags));
        assert_eq!(read(&home, "instances/f/instance.cfg"), flagged.replace("WRAPPER --keep-saves --audio", &command));
    }

    #[test]
    fn apply_twice_changes_nothing_and_keeps_the_first_backup() {
        let own_cfg = "OverrideCommands=true\nWrapperCommand=mangohud\n";
        let home = home(GLOBAL, &[("own", own_cfg)]);
        apply(home.path(), &plan(home.path()).all());
        assert!(super::plan(home.path()).changes.is_empty());

        // A later change by the user is planned again, but the backup still holds the original.
        fs::write(
            home.path().join(".local/share/PrismLauncher/prismlauncher.cfg"),
            "[General]\nWrapperCommand=other\n",
        )
        .unwrap();
        let again = super::plan(home.path());
        assert_eq!(ids(&again), [ChangeId::Default]);
        apply(home.path(), &again.all());
        assert_eq!(read(&home, "prismlauncher.cfg.prism-sandbox.bak"), GLOBAL);
        assert_eq!(read(&home, "instances/own/instance.cfg.prism-sandbox.bak"), own_cfg);
    }

    #[test]
    fn changes_are_refused_for_a_path_that_needs_quoting_and_while_prism_runs() {
        let spaced = tempfile::Builder::new().prefix("my home").tempdir().unwrap();
        let root = spaced.path().join(".local/share/PrismLauncher");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("prismlauncher.cfg"), GLOBAL).unwrap();
        assert!(
            matches!(blocked(spaced.path(), &spaced.path().join("proc")), Some(Blocked::Path(why)) if why.contains("quote"))
        );
        assert!(plan(spaced.path()).changes.is_empty());

        let home = home(GLOBAL, &[]);
        assert_eq!(blocked(home.path(), &home.path().join("proc")), None);
        fs::create_dir(home.path().join("proc/4242")).unwrap();
        fs::write(home.path().join("proc/4242/comm"), "prismlauncher\n").unwrap();
        assert_eq!(blocked(home.path(), &home.path().join("proc")), Some(Blocked::Running));
    }

    #[test]
    fn names_sort_naturally_and_an_unreadable_instance_is_listed() {
        let mut names = ["pack 10", "Pack 2", "pack 1", "Alpha", "pack 02b"];
        names.sort_by(|a, b| natural(a, b));
        assert_eq!(names, ["Alpha", "pack 1", "Pack 2", "pack 02b", "pack 10"]);

        let home = home(GLOBAL, &[("ok", "[General]\nname=Ok\n")]);
        // A folder where instance.cfg should be a file: reading it fails.
        fs::create_dir_all(home.path().join(".local/share/PrismLauncher/instances/broken/instance.cfg")).unwrap();
        // Prism's own files in the instances folder are not instances.
        fs::write(home.path().join(".local/share/PrismLauncher/instances/instgroups.json"), "{}").unwrap();
        let status = Prism::read(home.path());
        let broken = status.instances.iter().find(|instance| instance.folder == "broken").unwrap();
        assert!(matches!(&broken.guard, Guard::Unreadable(why) if why.contains("can't be read")));
        assert!(status.instances.iter().all(|instance| instance.folder != "instgroups.json"));
        assert_eq!(status.exposed(), 1);
        assert!(plan(home.path()).get(&ChangeId::Adopt("broken".into())).is_none());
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
        assert_eq!(with_line("[General]\nA=1\nB=2\n", "A", None), "[General]\nB=2\n");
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
