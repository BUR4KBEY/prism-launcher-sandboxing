//! Per-instance sandbox settings for prism-sandbox. The wrapper reads the same
//! file on every launch, keyed by the instance's folder name.

mod prism;
mod seal;
mod theme;
mod view;

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;
use std::{env, fs};

use iced::animation::Easing;
use iced::{Animation, Size, Subscription, event, window};
use serde::{Deserialize, Serialize};

use prism::{Instance, Outcome, Prism, Refusal, Step};

// The wrapper accepts exactly these keys with boolean values and refuses to
// launch on anything else.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Options {
    pub keep_saves: bool,
    pub online: bool,
    pub audio: bool,
}

impl Options {
    const fn new(keep_saves: bool, online: bool, audio: bool) -> Self {
        Options { keep_saves, online, audio }
    }

    /// In the order of `PERMISSIONS`.
    fn flags(self) -> [bool; 3] {
        [self.keep_saves, self.online, self.audio]
    }

    fn or(self, other: Options) -> Self {
        Options::new(self.keep_saves || other.keep_saves, self.online || other.online, self.audio || other.audio)
    }
}

struct Permission {
    title: &'static str,
    short: &'static str,
    flag: &'static str,
    glyph: char,
    sealed: &'static str,
    open: &'static str,
    /// Completes "A mod can ...".
    risk: &'static str,
    /// Complete "Mods here can ..." and "They can't ...".
    can: &'static str,
    cannot: &'static str,
}

const PERMISSIONS: [Permission; 3] = [
    Permission {
        title: "Keep saves",
        short: "Saves",
        flag: "--keep-saves",
        glyph: theme::SAVES,
        sealed: "Worlds are disposable. Each launch starts empty.",
        open: "The saves folder is writable and survives exit.",
        risk: "corrupt or delete these worlds. Back them up.",
        can: "change this instance's worlds",
        cannot: "keep any file",
    },
    Permission {
        title: "Network",
        short: "Network",
        flag: "--online",
        glyph: theme::NETWORK,
        sealed: "No network at all. Singleplayer only.",
        open: "Shares your network, for multiplayer.",
        risk: "reach your LAN and localhost, and leak your session token.",
        can: "use your network",
        cannot: "reach the network",
    },
    Permission {
        title: "Audio",
        short: "Audio",
        flag: "--audio",
        glyph: theme::AUDIO,
        sealed: "Silent. No sound device, no audio socket.",
        open: "Sound plays through PulseAudio.",
        risk: "record through that socket too.",
        can: "use your audio, microphone included",
        cannot: "use sound",
    },
];

const PRESETS: [(&str, char, &str, Options); 3] = [
    ("Locked down", theme::LOCK, "Offline, silent, nothing kept", Options::new(false, false, false)),
    ("Singleplayer", theme::USER, "Worlds and sound", Options::new(true, false, true)),
    ("Multiplayer", theme::USERS, "Worlds, sound and network", Options::new(true, true, true)),
];

/// Never reachable, whatever the switches say.
const ALWAYS_SEALED: [&str; 7] = [
    "Home folder",
    "SSH keys",
    "Browser profiles",
    "Other instances",
    "Screen capture",
    "Input devices",
    "Session bus",
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Filter {
    All,
    Open,
    Exposed,
}

#[derive(Clone, Debug)]
enum Message {
    Select(String),
    Toggle(usize),
    Preset(Options),
    Search(String),
    Filter(Filter),
    /// Narrow windows: from an instance's page back to the list.
    Back,
    Apply,
    CloseDialog,
    /// The window got focus: Prism or an editor may have changed the files.
    Refresh,
    MoveAside,
    /// Save the change that failed to save.
    Retry,
    Tick(Instant),
}

/// A permission change that could not be written. The screen still shows the old value.
struct Failure {
    folder: String,
    options: Options,
    error: String,
}

struct App {
    home: PathBuf,
    /// `/proc`, where a running Prism shows up.
    proc: PathBuf,
    config_path: PathBuf,
    config: BTreeMap<String, Options>,
    /// What is wrong with the settings file. While set, the file is never
    /// overwritten: the user may have edited it by hand.
    locked: Option<String>,
    /// The file as last read or written, `None` if it did not exist. A write
    /// only happens while the file on disk still matches it.
    loaded: Option<String>,
    failure: Option<Failure>,
    /// One-line message about the settings file, such as a reload.
    notice: Option<String>,
    prism: Prism,
    selected: Option<String>,
    search: String,
    filter: Filter,
    /// In a narrow window, the selected instance's page is shown instead of the list.
    page_open: bool,
    dialog: Option<Result<Vec<Step>, Refusal>>,
    /// One per permission, for the selected instance. They drive the switches and the seal.
    switches: [Animation<bool>; 3],
    now: Instant,
}

impl App {
    fn new(home: &Path, config_home: &Path) -> Self {
        let prism = Prism::read(home);
        let mut app = App {
            home: home.to_owned(),
            proc: PathBuf::from("/proc"),
            config_path: config_home.join("prism-sandbox/instances.json"),
            config: BTreeMap::new(),
            locked: None,
            loaded: None,
            failure: None,
            notice: None,
            selected: prism.instances.first().map(|instance| instance.folder.clone()),
            prism,
            search: String::new(),
            filter: Filter::All,
            page_open: false,
            dialog: None,
            switches: [false; 3].map(Animation::new),
            now: Instant::now(),
        };
        app.load();
        app.switches = app.selected_granted().flags().map(|on| Animation::new(on).quick().easing(Easing::EaseOutCubic));
        app
    }

    fn load(&mut self) {
        let path = self.config_path.display();
        let raw = fs::read_to_string(&self.config_path);
        (self.config, self.locked) = match &raw {
            Ok(raw) => match serde_json::from_str(raw) {
                Ok(config) => (config, None),
                Err(err) => (BTreeMap::new(), Some(format!("{path} is invalid: {err}"))),
            },
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => (BTreeMap::new(), None),
            Err(err) => (BTreeMap::new(), Some(format!("Cannot read {path}: {err}"))),
        };
        self.loaded = raw.ok();
    }

    /// True if something else wrote the settings file since the app read it.
    fn changed_on_disk(&self) -> bool {
        fs::read_to_string(&self.config_path).ok() != self.loaded
    }

    /// Writes `config` and returns the text written.
    fn save(&self, config: &BTreeMap<String, Options>) -> std::io::Result<String> {
        let dir = self.config_path.parent().expect("config path has a parent");
        fs::create_dir_all(dir)?;
        // Write then rename, so the wrapper never reads a half-written file.
        let temp = dir.join(".instances.json.tmp");
        let raw = serde_json::to_string_pretty(config)? + "\n";
        fs::write(&temp, &raw)?;
        fs::rename(&temp, &self.config_path)?;
        Ok(raw)
    }

    /// Writes `config` if the file is unchanged since it was read. Otherwise
    /// reloads it, says so and returns `Err(None)`. Memory changes only after
    /// a successful write.
    fn commit(&mut self, config: BTreeMap<String, Options>) -> Result<(), Option<String>> {
        if self.reload_if_changed() {
            return Err(None);
        }
        match self.save(&config) {
            Ok(raw) => {
                (self.config, self.loaded) = (config, Some(raw));
                Ok(())
            }
            Err(err) => Err(Some(format!("Could not save {}: {err}", self.config_path.display()))),
        }
    }

    fn reload_if_changed(&mut self) -> bool {
        let changed = self.changed_on_disk();
        if changed {
            self.load();
            self.notice =
                Some("The settings file changed outside this app. It was reloaded and nothing was saved.".into());
        }
        changed
    }

    fn selected(&self) -> Option<&Instance> {
        self.prism.instances.iter().find(|instance| Some(&instance.folder) == self.selected.as_ref())
    }

    fn settings(&self, folder: &str) -> Options {
        self.config.get(folder).copied().unwrap_or_default()
    }

    /// What the instance really gets: the app's settings plus any flags in its wrapper command.
    fn granted(&self, instance: &Instance) -> Options {
        self.settings(&instance.folder).or(instance.flags)
    }

    fn selected_granted(&self) -> Options {
        self.selected().map(|instance| self.granted(instance)).unwrap_or_default()
    }

    fn animate(&mut self) {
        self.now = Instant::now();
        let granted = self.selected_granted().flags();
        for (switch, on) in self.switches.iter_mut().zip(granted) {
            switch.go_mut(on, self.now);
        }
    }

    fn set(&mut self, folder: String, options: Options) {
        if self.locked.is_some() {
            return;
        }
        let mut config = self.config.clone();
        if options == Options::default() {
            config.remove(&folder);
        } else {
            config.insert(folder.clone(), options);
        }
        self.notice = None;
        self.failure = match self.commit(config) {
            Err(Some(error)) => Some(Failure { folder, options, error }),
            _ => None,
        };
        self.animate();
    }

    fn apply(&mut self) {
        if let Some(problem) = &self.locked {
            let detail = format!("{problem}. Fix it or move it aside, then apply again.");
            self.dialog = Some(Err(Refusal { title: "Fix the settings file first", detail }));
            return;
        }
        if self.reload_if_changed() {
            return;
        }
        // Apply drops the flags from wrapper commands. Keep what they granted
        // here, or worlds that persisted yesterday would be disposable today.
        let mut moved = Vec::new();
        for instance in Prism::read(&self.home).instances {
            if instance.flags != Options::default() {
                let flags = PERMISSIONS.iter().zip(instance.flags.flags()).filter(|(_, on)| *on).map(|(p, _)| p.flag);
                let detail =
                    format!("Moved {} from its wrapper command into this app", flags.collect::<Vec<_>>().join(" "));
                let settings = self.config.entry(instance.folder).or_default();
                *settings = settings.or(instance.flags);
                moved.push(Step { outcome: Outcome::Changed, what: instance.name, detail });
            }
        }
        if !moved.is_empty()
            && let Err(err) = self.save(&self.config)
        {
            self.load();
            let detail = format!("Could not save {}: {err}", self.config_path.display());
            self.dialog = Some(Err(Refusal { title: "Your settings couldn't be saved", detail }));
            return;
        }
        self.loaded = fs::read_to_string(&self.config_path).ok();
        self.dialog = Some(prism::apply(&self.home, &self.proc).map(|steps| moved.into_iter().chain(steps).collect()));
        self.refresh();
    }

    fn refresh(&mut self) {
        self.prism = Prism::read(&self.home);
        if self.changed_on_disk() {
            self.load();
        }
        if self.selected().is_none() {
            self.selected = self.prism.instances.first().map(|instance| instance.folder.clone());
        }
        self.animate();
    }

    fn update(&mut self, message: Message) {
        match message {
            Message::Back => self.page_open = false,
            Message::Select(folder) => {
                self.selected = Some(folder);
                self.page_open = true;
                self.animate();
            }
            Message::Toggle(index) => {
                let Some(folder) = self.selected.clone() else {
                    return;
                };
                let mut flags = self.settings(&folder).flags();
                flags[index] = !flags[index];
                self.set(folder, Options::new(flags[0], flags[1], flags[2]));
            }
            Message::Preset(options) => {
                if let Some(folder) = self.selected.clone() {
                    self.set(folder, options);
                }
            }
            Message::Retry => {
                if let Some(Failure { folder, options, .. }) = self.failure.take() {
                    self.set(folder, options);
                }
            }
            Message::Search(search) => self.search = search,
            Message::Filter(filter) => self.filter = filter,
            Message::Apply => self.apply(),
            Message::CloseDialog => self.dialog = None,
            Message::Refresh => self.refresh(),
            Message::MoveAside => {
                // Kept, not deleted: it may hold choices the user wants to copy back.
                self.notice = fs::rename(&self.config_path, self.config_path.with_extension("json.broken"))
                    .err()
                    .map(|err| format!("Could not move {}: {err}", self.config_path.display()));
                self.load();
                self.animate();
            }
            Message::Tick(now) => self.now = now,
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        let focus = event::listen_with(|event, _, _| {
            matches!(event, iced::Event::Window(window::Event::Focused)).then_some(Message::Refresh)
        });
        if self.switches.iter().any(|switch| switch.is_animating(self.now)) {
            Subscription::batch([focus, window::frames().map(Message::Tick)])
        } else {
            focus
        }
    }
}

fn settings() -> iced::Settings {
    iced::Settings {
        id: Some("prism-sandbox-gui".to_owned()),
        fonts: theme::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: theme::REGULAR,
        default_text_size: theme::BODY_SIZE.into(),
        antialiasing: true,
        vsync: true,
    }
}

fn main() -> iced::Result {
    let home = PathBuf::from(env::var_os("HOME").expect("HOME is set"));
    let config_home = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(".config"));
    iced::application(move || App::new(&home, &config_home), App::update, App::view)
        .title("Prism Sandbox")
        .settings(settings())
        .window(window::Settings {
            size: Size::new(1040.0, 720.0),
            min_size: Some(Size::new(480.0, 480.0)),
            // Matches prism-sandbox.desktop, so the desktop shows its name and icon.
            platform_specific: window::settings::PlatformSpecific {
                application_id: "prism-sandbox".into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .theme(|_: &App| theme::theme())
        .subscription(App::subscription)
        .run()
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced_test::simulator;

    fn setup(config: Option<&str>) -> (tempfile::TempDir, App) {
        let root = tempfile::tempdir().unwrap();
        let prism = root.path().join(".local/share/PrismLauncher");
        fs::create_dir_all(prism.join("instances/ATM10")).unwrap();
        fs::write(prism.join("instances/ATM10/instance.cfg"), "[General]\nname=All the Mods 10\n").unwrap();
        let wrapper = root.path().join(".local/bin/prism-sandbox");
        fs::write(prism.join("prismlauncher.cfg"), format!("[General]\nWrapperCommand={}\n", wrapper.display()))
            .unwrap();
        if let Some(config) = config {
            fs::create_dir_all(root.path().join("prism-sandbox")).unwrap();
            fs::write(root.path().join("prism-sandbox/instances.json"), config).unwrap();
        }
        let mut app = App::new(root.path(), root.path());
        // Never the real /proc: a Prism running on this machine must not matter.
        app.proc = root.path().join("proc");
        (root, app)
    }

    fn click(app: &mut App, label: &str) {
        assert!(try_click(app, label), "no control labelled {label:?}");
    }

    fn try_click(app: &mut App, label: &str) -> bool {
        let mut ui = simulator(app.view());
        if ui.click(label).is_err() {
            return false;
        }
        for message in ui.into_messages() {
            app.update(message);
        }
        true
    }

    fn saved(app: &App) -> serde_json::Value {
        serde_json::from_str(&fs::read_to_string(&app.config_path).unwrap()).unwrap()
    }

    #[test]
    fn toggles_write_the_wrapper_format_and_drop_default_entries() {
        let (_root, mut app) = setup(None);
        click(&mut app, "Network");
        assert_eq!(saved(&app), serde_json::json!({"ATM10": {"keep_saves": false, "online": true, "audio": false}}));
        click(&mut app, "Network");
        assert_eq!(fs::read_to_string(&app.config_path).unwrap().trim(), "{}");
    }

    #[test]
    fn presets_set_all_three_switches_at_once() {
        let (_root, mut app) = setup(None);
        click(&mut app, "Multiplayer");
        assert_eq!(saved(&app), serde_json::json!({"ATM10": {"keep_saves": true, "online": true, "audio": true}}));
        click(&mut app, "Singleplayer");
        assert_eq!(saved(&app), serde_json::json!({"ATM10": {"keep_saves": true, "online": false, "audio": true}}));
        click(&mut app, "Locked down");
        assert_eq!(saved(&app), serde_json::json!({}));
    }

    #[test]
    fn invalid_file_is_shown_and_never_overwritten() {
        let raw = r#"{"ATM10": {"online": true}}"#;
        let (_root, mut app) = setup(Some(raw));
        assert!(app.locked.as_deref().unwrap().contains("is invalid"));
        // No sealed or open claim while no instance can start.
        assert!(!try_click(&mut app, "Network"));
        assert!(!try_click(&mut app, "Multiplayer"));
        assert!(!try_click(&mut app, "Sealed"));
        assert!(!try_click(&mut app, "Saved as you go. Changes apply the next time an instance launches."));
        // The broken file's banner replaces the one that offers changes to Prism.
        assert!(!try_click(&mut app, "Apply to Prism"));
        app.update(Message::Apply);
        assert_eq!(fs::read_to_string(&app.config_path).unwrap(), raw);
        assert!(matches!(&app.dialog, Some(Err(refusal)) if refusal.title == "Fix the settings file first"));

        app.update(Message::CloseDialog);
        click(&mut app, "Move it aside");
        assert_eq!(fs::read_to_string(app.config_path.with_extension("json.broken")).unwrap(), raw);
        click(&mut app, "Network");
        assert_eq!(saved(&app), serde_json::json!({"ATM10": {"keep_saves": false, "online": true, "audio": false}}));
    }

    #[test]
    fn a_narrow_window_shows_the_list_then_one_page_with_back() {
        let (_root, mut app) = setup(None);
        let narrow = |app: &mut App, label: &str| {
            let mut ui = iced_test::Simulator::with_size(settings(), (480.0, 1000.0), app.view());
            let found = ui.click(label).is_ok();
            for message in ui.into_messages() {
                app.update(message);
            }
            found
        };
        assert!(!narrow(&mut app, "Network"));
        assert!(narrow(&mut app, "All the Mods 10"));
        assert!(narrow(&mut app, "Back"));
        assert!(narrow(&mut app, "All the Mods 10"));
        assert!(narrow(&mut app, "Network"));
        assert_eq!(saved(&app), serde_json::json!({"ATM10": {"keep_saves": false, "online": true, "audio": false}}));
    }

    #[test]
    fn a_failed_save_leaves_the_screen_on_the_old_value_until_retried() {
        let (root, mut app) = setup(Some("{}"));
        let blocker = root.path().join("prism-sandbox/.instances.json.tmp");
        fs::create_dir(&blocker).unwrap();

        click(&mut app, "Network");
        assert_eq!(app.settings("ATM10"), Options::default());
        assert!(app.failure.is_some());
        assert_eq!(fs::read_to_string(&app.config_path).unwrap(), "{}");

        fs::remove_dir(&blocker).unwrap();
        click(&mut app, "Try again");
        assert!(app.failure.is_none());
        assert_eq!(saved(&app), serde_json::json!({"ATM10": {"keep_saves": false, "online": true, "audio": false}}));
    }

    #[test]
    fn an_outside_edit_is_reloaded_instead_of_overwritten() {
        let (_root, mut app) = setup(Some("{}"));
        let outside = r#"{"ATM10": {"keep_saves": true, "online": false, "audio": false}}"#;
        fs::write(&app.config_path, outside).unwrap();

        click(&mut app, "Network");
        assert_eq!(fs::read_to_string(&app.config_path).unwrap(), outside);
        assert_eq!(app.settings("ATM10"), Options::new(true, false, false));
        assert!(app.notice.is_some());

        // The next change starts from what the file says now.
        click(&mut app, "Network");
        assert_eq!(saved(&app), serde_json::json!({"ATM10": {"keep_saves": true, "online": true, "audio": false}}));

        // Focus also picks up outside edits.
        fs::write(&app.config_path, "{}").unwrap();
        app.update(Message::Refresh);
        assert_eq!(app.settings("ATM10"), Options::default());
    }

    #[test]
    fn an_instance_without_the_sandbox_has_no_switches() {
        let (root, mut app) = setup(None);
        let cfg = root.path().join(".local/share/PrismLauncher/instances/ATM10/instance.cfg");
        fs::write(&cfg, "[General]\nname=All the Mods 10\nOverrideCommands=true\nWrapperCommand=mangohud\n").unwrap();
        app.update(Message::Refresh);
        assert!(!try_click(&mut app, "Network"));
        assert!(!try_click(&mut app, "Locked down"));
        assert!(!try_click(&mut app, "Sealed"));
        assert!(fs::metadata(&app.config_path).is_err());
    }

    #[test]
    fn apply_keeps_what_wrapper_command_flags_granted() {
        let (root, mut app) = setup(Some(r#"{"ATM10": {"keep_saves": false, "online": false, "audio": true}}"#));
        let wrapper = root.path().join(".local/bin/prism-sandbox");
        let cfg = root.path().join(".local/share/PrismLauncher/instances/ATM10/instance.cfg");
        fs::write(root.path().join(".local/share/PrismLauncher/prismlauncher.cfg"), "[General]\n").unwrap();
        fs::write(
            &cfg,
            format!(
                "[General]\nname=All the Mods 10\nOverrideCommands=true\nWrapperCommand={} --keep-saves\n",
                wrapper.display()
            ),
        )
        .unwrap();
        app.update(Message::Refresh);

        click(&mut app, "Apply to Prism");

        assert!(matches!(&app.dialog, Some(Ok(steps)) if steps.iter().all(|step| step.outcome == Outcome::Changed)));
        assert_eq!(
            fs::read_to_string(&cfg).unwrap(),
            format!("[General]\nname=All the Mods 10\nOverrideCommands=true\nWrapperCommand={}\n", wrapper.display())
        );
        assert_eq!(saved(&app), serde_json::json!({"ATM10": {"keep_saves": true, "online": false, "audio": true}}));
        assert!(!app.prism.needs_apply());
    }
}
