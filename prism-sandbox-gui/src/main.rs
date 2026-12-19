//! Per-instance sandbox settings for prism-sandbox. The wrapper reads the same
//! file on every launch, keyed by the instance's folder name.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::{env, fs};

use iced::widget::{checkbox, column, container, scrollable, text};
use iced::Element;
use serde::{Deserialize, Serialize};

// The wrapper accepts exactly these keys with boolean values and refuses to
// launch on anything else.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Options {
    keep_saves: bool,
    online: bool,
    audio: bool,
}

#[derive(Clone, Copy, Debug)]
enum Flag {
    KeepSaves,
    Online,
    Audio,
}

#[derive(Clone, Debug)]
enum Message {
    Toggle(String, Flag, bool),
}

struct Instance {
    folder: String,
    name: String,
}

struct App {
    config_path: PathBuf,
    wrapper: PathBuf,
    instances: Vec<Instance>,
    config: BTreeMap<String, Options>,
    error: Option<String>,
    // An unreadable file is never overwritten: the user may have edited it by hand.
    locked: bool,
}

impl App {
    fn new(home: &Path, config_home: &Path) -> Self {
        let config_path = config_home.join("prism-sandbox/instances.json");
        let (config, error) = match fs::read_to_string(&config_path) {
            Ok(raw) => match serde_json::from_str(&raw) {
                Ok(config) => (config, None),
                Err(err) => (BTreeMap::new(), Some(format!("{} is invalid: {err}", config_path.display()))),
            },
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => (BTreeMap::new(), None),
            Err(err) => (BTreeMap::new(), Some(format!("Cannot read {}: {err}", config_path.display()))),
        };
        let locked = error.is_some();
        let (instances, list_error) = list_instances(&home.join(".local/share/PrismLauncher/instances"));
        App {
            config_path,
            wrapper: home.join(".local/bin/prism-sandbox"),
            instances,
            config,
            error: error.or(list_error),
            locked,
        }
    }

    fn update(&mut self, Message::Toggle(folder, flag, value): Message) {
        let options = self.config.entry(folder.clone()).or_default();
        match flag {
            Flag::KeepSaves => options.keep_saves = value,
            Flag::Online => options.online = value,
            Flag::Audio => options.audio = value,
        }
        if *options == Options::default() {
            self.config.remove(&folder);
        }
        self.error = self.save().err().map(|err| format!("Could not save {}: {err}", self.config_path.display()));
    }

    fn save(&self) -> std::io::Result<()> {
        let dir = self.config_path.parent().expect("config path has a parent");
        fs::create_dir_all(dir)?;
        // Write then rename, so the wrapper never reads a half-written file.
        let temp = dir.join(".instances.json.tmp");
        fs::write(&temp, serde_json::to_string_pretty(&self.config)? + "\n")?;
        fs::rename(&temp, &self.config_path)
    }

    fn view(&self) -> Element<'_, Message> {
        let mut page = column![
            text("Prism Sandbox").size(26),
            text("Every instance runs offline, silent and with disposable saves unless you allow more here. Changes apply on the next launch."),
            text(format!("In Prism, set Settings > Custom Commands > Wrapper command to {}", self.wrapper.display())),
        ]
        .spacing(8);
        if !self.wrapper.is_file() {
            page = page.push(text("The wrapper is not installed yet: install -m 755 prism-sandbox ~/.local/bin/prism-sandbox").style(text::danger));
        }
        if let Some(error) = &self.error {
            page = page.push(text(error).style(text::danger));
        }
        if self.instances.is_empty() {
            page = page.push(text("No Prism instances found."));
        }

        let mut list = column![].spacing(20);
        for instance in &self.instances {
            let options = self.config.get(&instance.folder).copied().unwrap_or_default();
            let toggle = |label, flag, checked, risk| {
                let folder = instance.folder.clone();
                column![
                    checkbox(checked)
                        .label(label)
                        .on_toggle_maybe((!self.locked).then_some(move |value| Message::Toggle(folder.clone(), flag, value))),
                    text(risk).size(13).style(text::secondary),
                ]
                .spacing(2)
            };
            list = list.push(
                column![
                    text(&instance.name).size(20),
                    toggle("Keep saves", Flag::KeepSaves, options.keep_saves,
                        "Worlds persist. A mod can corrupt or delete this instance's saves, so back them up."),
                    toggle("Network", Flag::Online, options.online,
                        "Shares your network, including LAN and localhost. A mod can send out your session token."),
                    toggle("Audio", Flag::Audio, options.audio,
                        "Exposes the PulseAudio socket, which allows recording as well as playback."),
                ]
                .spacing(8),
            );
        }
        container(scrollable(page.push(list)).spacing(8)).padding(20).into()
    }
}

// Instances are folders with an instance.cfg; the display name comes from its `name=` line.
fn list_instances(root: &Path) -> (Vec<Instance>, Option<String>) {
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(err) => return (Vec::new(), Some(format!("Cannot read {}: {err}", root.display()))),
    };
    let mut instances: Vec<Instance> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|entry| {
            let cfg = fs::read_to_string(entry.path().join("instance.cfg")).ok()?;
            let folder = entry.file_name().into_string().ok()?;
            let name = cfg.lines().find_map(|line| line.strip_prefix("name=")).unwrap_or(&folder).to_owned();
            Some(Instance { folder, name })
        })
        .collect();
    instances.sort_by_key(|instance| instance.name.to_lowercase());
    (instances, None)
}

fn main() -> iced::Result {
    let home = PathBuf::from(env::var_os("HOME").expect("HOME is set"));
    let config_home = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(".config"));
    iced::application(move || App::new(&home, &config_home), App::update, App::view)
        .title("Prism Sandbox")
        .run()
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced_test::simulator;

    fn setup(config: Option<&str>) -> (tempfile::TempDir, App) {
        let root = tempfile::tempdir().unwrap();
        let instance = root.path().join(".local/share/PrismLauncher/instances/ATM10");
        fs::create_dir_all(&instance).unwrap();
        fs::write(instance.join("instance.cfg"), "[General]\nname=All the Mods 10\n").unwrap();
        if let Some(config) = config {
            fs::create_dir_all(root.path().join("prism-sandbox")).unwrap();
            fs::write(root.path().join("prism-sandbox/instances.json"), config).unwrap();
        }
        let app = App::new(root.path(), root.path());
        (root, app)
    }

    fn click(app: &mut App, label: &str) {
        let mut ui = simulator(app.view());
        ui.click(label).unwrap();
        for message in ui.into_messages() {
            app.update(message);
        }
    }

    #[test]
    fn toggles_write_the_wrapper_format_and_drop_default_entries() {
        let (_root, mut app) = setup(None);
        click(&mut app, "Network");
        let saved = fs::read_to_string(&app.config_path).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&saved).unwrap(),
            serde_json::json!({"ATM10": {"keep_saves": false, "online": true, "audio": false}})
        );
        click(&mut app, "Network");
        assert_eq!(fs::read_to_string(&app.config_path).unwrap().trim(), "{}");
    }

    #[test]
    fn invalid_file_is_shown_and_never_overwritten() {
        let raw = r#"{"ATM10": {"online": true}}"#;
        let (_root, mut app) = setup(Some(raw));
        assert!(app.error.as_deref().unwrap().contains("is invalid"));
        click(&mut app, "Network");
        assert_eq!(fs::read_to_string(&app.config_path).unwrap(), raw);
    }
}
