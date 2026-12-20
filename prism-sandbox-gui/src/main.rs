//! Per-instance sandbox settings for prism-sandbox. The wrapper reads the same
//! file on every launch, keyed by the instance's folder name.

mod prism;
mod seal;
mod theme;

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;
use std::{env, fs};

use iced::animation::Easing;
use iced::widget::{
    button, canvas, center, column, container, mouse_area, opaque, row, scrollable, space, stack, text, text_input,
};
use iced::{Animation, Center, Color, Element, Fill, Padding, Size, Subscription, event, window};
use serde::{Deserialize, Serialize};

use prism::{Guard, Installed, Instance, Outcome, Prism, Refusal, Step, Wrap};
use seal::Seal;
use theme::{AMBER, BODY, DISPLAY, MINT, MONO, MUTED, RED, SOFT, STRONG, TEXT, icon};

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
            Message::Select(folder) => {
                self.selected = Some(folder);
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

    fn tilde(&self, path: &Path) -> String {
        match path.strip_prefix(&self.home) {
            Ok(rest) => format!("~/{}", rest.display()),
            Err(_) => path.display().to_string(),
        }
    }

    /// Messages name files by full path. On screen the home folder is `~`.
    fn short(&self, message: &str) -> String {
        message.replace(&*self.home.to_string_lossy(), "~")
    }

    fn view(&self) -> Element<'_, Message> {
        let detail = match self.selected() {
            Some(instance) => scrollable(self.detail(instance)).style(theme::scroll).spacing(10).height(Fill).into(),
            None => self.empty(),
        };
        // Capped, so a maximized window doesn't stretch the tiles into banners.
        let mut stage = column![self.link_bar()].spacing(16).max_width(1180).padding(Padding {
            top: 24.0,
            right: 28.0,
            bottom: 14.0,
            left: 28.0,
        });
        if let Some(problem) = &self.locked {
            stage = stage.push(self.broken(problem));
        }
        if let Some(failure) = &self.failure {
            stage = stage.push(self.unsaved(failure));
        }
        let stage = container(stage.push(detail).push(self.footer())).center_x(Fill).height(Fill).style(theme::stage);
        let base = row![self.sidebar(), container(space()).width(1).height(Fill).style(theme::rule), stage];
        match &self.dialog {
            Some(result) => {
                let scrim = center(opaque(self.dialog(result))).style(theme::scrim);
                stack![base, opaque(mouse_area(scrim).on_press(Message::CloseDialog))].into()
            }
            None => base.into(),
        }
    }

    fn sidebar(&self) -> Element<'_, Message> {
        let brand = row![
            canvas(Seal::small([0.0; 3], true)).width(38).height(38),
            column![
                text("Prism Sandbox").font(DISPLAY).size(20),
                text("sealed unless you open it").font(MONO).size(10.5).color(MUTED),
            ]
            .spacing(2),
        ]
        .spacing(10)
        .align_y(Center);

        let search = text_input("Search instances", &self.search)
            .on_input(Message::Search)
            .icon(theme::search_icon())
            .padding([10, 12])
            .size(14)
            .style(theme::search);

        let instances = &self.prism.instances;
        let is_open = |instance: &&Instance| self.granted(instance) != Options::default();
        let is_exposed = |instance: &&Instance| matches!(instance.guard, Guard::Exposed(_));
        let filters = [
            (Filter::All, "All", instances.len()),
            (Filter::Open, "Open", instances.iter().filter(is_open).count()),
            (Filter::Exposed, "No sandbox", instances.iter().filter(is_exposed).count()),
        ]
        .map(|(filter, label, count)| {
            button(
                row![text(label).size(12.5), text(count).font(MONO).size(11).color(MUTED)].spacing(6).align_y(Center),
            )
            .on_press(Message::Filter(filter))
            .padding([5, 11])
            .style(theme::choice(self.filter == filter, 99.0))
            .into()
        });

        let needle = self.search.to_lowercase();
        let mut list = column![].spacing(2);
        let mut shown = 0;
        for instance in instances.iter().filter(|instance| {
            let matches =
                instance.name.to_lowercase().contains(&needle) || instance.folder.to_lowercase().contains(&needle);
            matches
                && match self.filter {
                    Filter::All => true,
                    Filter::Open => is_open(instance),
                    Filter::Exposed => is_exposed(instance),
                }
        }) {
            shown += 1;
            let granted = self.granted(instance);
            // A broken settings file stops every launch, so it outranks the sandbox state.
            let sandboxed = !is_exposed(&instance) && self.locked.is_none();
            let open: Vec<_> =
                PERMISSIONS.iter().zip(granted.flags()).filter(|(_, on)| *on).map(|(p, _)| p.short).collect();
            let (status, color) = match (sandboxed, open.is_empty()) {
                (false, _) if self.locked.is_some() => ("Won't start".to_owned(), RED),
                (false, _) => ("Not sandboxed".to_owned(), RED),
                (true, true) => ("Sealed".to_owned(), theme::mix(MUTED, MINT, 0.55)),
                (true, false) => (format!("{} open", open.join(" + ")), AMBER),
            };
            let selected = self.selected.as_ref() == Some(&instance.folder);
            list = list.push(
                button(
                    row![
                        canvas(Seal::small(granted.flags().map(f32::from), sandboxed)).width(30).height(30),
                        column![
                            text(&instance.name).font(STRONG).size(14.5).wrapping(text::Wrapping::None),
                            text(status).size(12).color(color),
                        ]
                        .spacing(1)
                        .clip(true)
                        .width(Fill),
                    ]
                    .spacing(11)
                    .align_y(Center),
                )
                .on_press(Message::Select(instance.folder.clone()))
                .width(Fill)
                .padding([9, 10])
                .style(theme::row(selected)),
            );
        }
        if shown == 0 && !instances.is_empty() {
            list = list.push(container(text("Nothing matches.").size(13).color(MUTED)).padding([12, 10]));
        }

        container(
            column![
                brand,
                search,
                row(filters).spacing(6),
                scrollable(list).style(theme::scroll).spacing(6).height(Fill)
            ]
            .spacing(16),
        )
        .width(292)
        .height(Fill)
        .padding(Padding { top: 22.0, right: 14.0, bottom: 14.0, left: 14.0 })
        .style(theme::sidebar)
        .into()
    }

    /// Whether Prism runs the sandbox at all, and the one button that makes it.
    fn link_bar(&self) -> Element<'_, Message> {
        let prism = &self.prism;
        let (total, exposed) = (prism.instances.len(), prism.exposed());
        let wrapper = self.tilde(&prism.wrapper);
        let how = "Apply installs the wrapper and sets it as the wrapper command in Prism. Close Prism first.";
        let (color, glyph, title, detail) = if let Some(error) = &prism.error {
            (RED, theme::WARNING, "Prism's files can't be read".to_owned(), error.clone())
        } else if exposed > 0 && exposed == total || total == 0 && prism.global != Wrap::Sandbox(Options::default()) {
            (RED, theme::SHIELD_OFF, "Prism isn't using the sandbox yet".to_owned(), how.to_owned())
        } else if exposed > 0 {
            let title = format!("{exposed} of {total} instances launch without the sandbox");
            (RED, theme::SHIELD_OFF, title, how.to_owned())
        } else if prism.installed == Installed::Missing {
            let detail = format!("Instances won't start until it is at {wrapper}. Apply installs it.");
            (AMBER, theme::WARNING, "The wrapper isn't installed".to_owned(), detail)
        } else if prism.installed == Installed::Outdated {
            let detail = format!("{wrapper} differs from this app's version. Apply replaces it.");
            (AMBER, theme::WARNING, "The installed wrapper is out of date".to_owned(), detail)
        } else if prism.needs_apply() {
            let detail = "Apply moves them into this app, so the switches below show everything that is open.";
            (AMBER, theme::WARNING, "Some wrapper commands carry extra flags".to_owned(), detail.to_owned())
        } else {
            let title = match total {
                1 => "The instance launches through the sandbox".to_owned(),
                _ => format!("All {total} instances launch through the sandbox"),
            };
            (MINT, theme::SHIELD_CHECK, title, format!("Prism runs {wrapper} around every game."))
        };
        let loud = prism.needs_apply();
        container(
            row![
                container(icon(glyph, 20.0, color)).padding(11).style(theme::badge(color)),
                column![text(title).font(STRONG).size(16), text(detail).size(13).color(SOFT)].spacing(3).width(Fill),
                button(
                    row![
                        icon(theme::ZAP, 15.0, if loud { Color::from_rgb8(4, 35, 26) } else { SOFT }),
                        text("Apply to Prism").font(STRONG).size(14.5)
                    ]
                    .spacing(8)
                    .align_y(Center)
                )
                .on_press(Message::Apply)
                .padding([11, 18])
                .style(theme::action(loud)),
            ]
            .spacing(16)
            .align_y(Center),
        )
        .padding(16)
        .style(theme::card(color, if color == MINT { 0.45 } else { 1.0 }))
        .into()
    }

    fn broken<'a>(&'a self, problem: &'a str) -> Element<'a, Message> {
        container(
            row![
                container(icon(theme::BROKEN_FILE, 20.0, RED)).padding(11).style(theme::badge(RED)),
                column![
                    text("The settings file is broken, so no instance will start").font(STRONG).size(16),
                    text(self.short(problem)).font(MONO).size(12).color(theme::mix(RED, TEXT, 0.45)),
                    text("Nothing is changed until it is fixed. Edit it by hand, or move it aside to start again with everything sealed.")
                        .size(13)
                        .color(SOFT),
                ]
                .spacing(5)
                .width(Fill),
                button(text("Move it aside").font(STRONG).size(14)).on_press(Message::MoveAside).padding([11, 18]).style(theme::action(false)),
            ]
            .spacing(16)
            .align_y(Center),
        )
        .padding(16)
        .style(theme::card(RED, 1.0))
        .into()
    }

    fn unsaved<'a>(&'a self, failure: &'a Failure) -> Element<'a, Message> {
        container(
            row![
                container(icon(theme::WARNING, 20.0, RED)).padding(11).style(theme::badge(RED)),
                column![
                    text("Your change wasn't saved").font(STRONG).size(16),
                    text(self.short(&failure.error)).font(MONO).size(12).color(theme::mix(RED, TEXT, 0.45)),
                    text("The switches show what the settings file still says. Fix the problem, then try again.")
                        .size(13)
                        .color(SOFT),
                ]
                .spacing(5)
                .width(Fill),
                button(text("Try again").font(STRONG).size(14))
                    .on_press(Message::Retry)
                    .padding([11, 18])
                    .style(theme::action(false)),
            ]
            .spacing(16)
            .align_y(Center),
        )
        .padding(16)
        .style(theme::card(RED, 1.0))
        .into()
    }

    /// What a page shows instead of switches when they would not mean anything.
    fn blocked<'a>(&'a self, instance: &'a Instance) -> Element<'a, Message> {
        let (title, body) = match (&self.locked, &instance.guard) {
            (Some(_), _) => (
                "Won't start",
                "The settings file is broken, so the sandbox refuses to launch any instance. Fix the file to see and change what this instance may do.".to_owned(),
            ),
            (None, Guard::Exposed(why)) => (
                "Not sandboxed",
                format!("{why} A mod in this instance can reach everything you can: your home folder, SSH keys and browser profiles. Apply to Prism fixes it."),
            ),
            (None, _) => unreachable!("only called for a locked file or an exposed instance"),
        };
        let mut card = column![
            row![icon(theme::SHIELD_OFF, 20.0, RED), text(title).font(STRONG).size(16)].spacing(10).align_y(Center),
            text(body).size(14).color(SOFT),
        ]
        .spacing(10);
        if self.locked.is_none() {
            let settings = self.settings(&instance.folder).flags();
            let stored: Vec<_> = PERMISSIONS
                .iter()
                .zip(settings)
                .map(|(p, on)| format!("{} {}", p.short, if on { "open" } else { "sealed" }))
                .collect();
            card = card.push(text(format!("Once sandboxed: {}.", stored.join(", "))).size(13).color(MUTED));
        }
        container(card).padding(18).width(Fill).style(theme::card(RED, 1.0)).into()
    }

    fn detail<'a>(&'a self, instance: &'a Instance) -> Element<'a, Message> {
        let granted = self.granted(instance);
        let settings = self.settings(&instance.folder);
        let locked = self.locked.is_some();
        let amounts = self.switches.each_ref().map(|switch| switch.interpolate(0.0, 1.0, self.now));
        let open = granted.flags().into_iter().filter(|on| *on).count();

        let (guard_color, guard_glyph, guard_text) = match &instance.guard {
            _ if locked => (RED, theme::SHIELD_OFF, "Won't start"),
            Guard::Global => (MINT, theme::SHIELD_CHECK, "Sandboxed by Prism's wrapper command"),
            Guard::Own => (MINT, theme::SHIELD_CHECK, "Sandboxed by its own wrapper command"),
            Guard::Exposed(_) => (RED, theme::SHIELD_OFF, "Not sandboxed"),
        };
        let mut heading = column![
            text(if instance.meta.is_empty() {
                format!("instances/{}", instance.folder)
            } else {
                format!("{}  /  instances/{}", instance.meta, instance.folder)
            })
            .font(MONO)
            .size(11.5)
            .color(MUTED),
            text(&instance.name).font(DISPLAY).size(38).line_height(1.05),
            container(
                row![icon(guard_glyph, 13.0, guard_color), text(guard_text).font(STRONG).size(12.5)]
                    .spacing(7)
                    .align_y(Center)
            )
            .padding([5, 11])
            .style(theme::pill(guard_color)),
        ]
        .spacing(10)
        .width(Fill);
        let note = |color, glyph, content: String| {
            row![icon(glyph, 14.0, color), text(content).size(13).color(theme::mix(color, TEXT, 0.35)).width(Fill)]
                .spacing(9)
        };
        if !locked && !matches!(instance.guard, Guard::Exposed(_)) {
            // One sentence to check against what the user meant to allow.
            let phrases = |wanted: bool, last: &str| {
                let all = PERMISSIONS.iter().zip(granted.flags()).filter(|(_, on)| *on == wanted);
                let all: Vec<_> = all.map(|(p, _)| if wanted { p.can } else { p.cannot }).collect();
                match all.split_last() {
                    Some((end, [])) => end.to_string(),
                    Some((end, start)) => format!("{} {last} {end}", start.join(", ")),
                    None => String::new(),
                }
            };
            let verdict = match open {
                0 => format!("Mods here can't {}. Nothing they write survives exit.", phrases(false, "or")),
                3 => format!("Mods here can {}.", phrases(true, "and")),
                _ => format!("Mods here can {}. They can't {}.", phrases(true, "and"), phrases(false, "or")),
            };
            heading = heading.push(text(verdict).size(14.5).color(SOFT));
        }
        if locked || matches!(instance.guard, Guard::Exposed(_)) {
            return column![heading, self.blocked(instance)]
                .spacing(22)
                .padding(Padding { top: 6.0, bottom: 8.0, ..Padding::ZERO })
                .into();
        }
        if instance.flags != Options::default() {
            let flags: Vec<_> =
                PERMISSIONS.iter().zip(instance.flags.flags()).filter(|(_, on)| *on).map(|(p, _)| p.flag).collect();
            let content = format!(
                "Its wrapper command passes {}. That stays open whatever you choose here, until you apply to Prism.",
                flags.join(" ")
            );
            heading = heading.push(note(AMBER, theme::WARNING, content));
        }
        if instance.hooks {
            let content = "It also runs its own pre-launch or post-exit command, outside the sandbox. Check it in Prism under Edit > Settings > Custom commands.";
            heading = heading.push(note(AMBER, theme::WARNING, content.to_owned()));
        }

        let sandboxed = !matches!(instance.guard, Guard::Exposed(_));
        let (seal_color, seal_glyph, seal_text) = match (sandboxed, open) {
            (false, _) => (RED, theme::SHIELD_OFF, "NO SANDBOX".to_owned()),
            (true, 0) => (MINT, theme::LOCK, "SEALED".to_owned()),
            (true, 3) => (AMBER, theme::LOCK_OPEN, "ALL OPEN".to_owned()),
            (true, open) => (AMBER, theme::LOCK_OPEN, format!("{open} OPEN")),
        };
        let seal = stack![
            canvas(Seal { open: amounts, sandboxed, labelled: true }).width(168).height(168),
            center(
                column![icon(seal_glyph, 24.0, seal_color), text(seal_text).font(MONO).size(11.5).color(seal_color)]
                    .spacing(8)
                    .align_x(Center)
            ),
        ]
        .width(168)
        .height(168);

        let presets = PRESETS.map(|(name, glyph, summary, options)| {
            let active = settings == options;
            button(
                row![
                    icon(glyph, 17.0, if active { MINT } else { MUTED }),
                    column![text(name).font(STRONG).size(14.5), text(summary).size(12).color(MUTED)].spacing(1),
                ]
                .spacing(12)
                .align_y(Center),
            )
            .on_press_maybe((!locked).then_some(Message::Preset(options)))
            .width(Fill)
            .padding([11, 14])
            .style(theme::choice(active, 14.0))
            .into()
        });

        let tiles = [0, 1, 2].map(|index| {
            let (permission, amount) = (&PERMISSIONS[index], amounts[index]);
            let (on, forced) = (granted.flags()[index], instance.flags.flags()[index]);
            let knob = container(space()).width(18).height(18).style(theme::knob(amount));
            let switch = container(knob)
                .width(44)
                .height(24)
                .padding(Padding { top: 3.0, left: 3.0 + 20.0 * amount, ..Padding::ZERO })
                .style(theme::track(amount));
            let risk_color = theme::mix(MUTED, AMBER, 0.75 * amount);
            let risk = format!("{} {}", if on { "A mod can" } else { "Once open, a mod can" }, permission.risk);
            let state = match (on, forced) {
                (_, true) => format!("OPEN BY {}", permission.flag),
                (true, false) => "OPEN".to_owned(),
                (false, false) => "SEALED".to_owned(),
            };
            button(
                column![
                    row![
                        container(icon(permission.glyph, 20.0, theme::mix(SOFT, AMBER, amount)))
                            .padding(10)
                            .style(theme::badge(theme::mix(MUTED, AMBER, amount))),
                        space::horizontal(),
                        switch,
                    ]
                    .align_y(Center),
                    column![
                        text(permission.title).font(STRONG).size(20),
                        text(state).font(MONO).size(11).color(if on { AMBER } else { MINT }),
                    ]
                    .spacing(3),
                    text(if on { permission.open } else { permission.sealed }).size(13.5).color(SOFT),
                    space::vertical(),
                    row![icon(theme::WARNING, 13.0, risk_color), text(risk).size(12.5).color(risk_color).width(Fill)]
                        .spacing(8),
                ]
                .spacing(13),
            )
            .on_press_maybe((!locked && !forced).then_some(Message::Toggle(index)))
            .width(Fill)
            .height(264)
            .padding(18)
            .style(theme::tile(amount))
            .into()
        });

        let mut always =
            row![icon(theme::LOCK, 13.0, MINT), text("Always sealed").font(STRONG).size(13)].spacing(8).align_y(Center);
        for name in ALWAYS_SEALED {
            always = always.push(container(text(name).size(12)).padding([3, 10]).style(theme::chip));
        }

        let caption = |label| text(label).font(MONO).size(11).color(MUTED);
        column![
            row![heading, seal].spacing(24).align_y(Center),
            column![caption("START FROM A PRESET"), row(presets).spacing(10)].spacing(9),
            column![caption("OR OPEN ONE THING AT A TIME"), row(tiles).spacing(12)].spacing(9),
            always.wrap().vertical_spacing(8),
        ]
        .spacing(22)
        .padding(Padding { top: 6.0, bottom: 8.0, ..Padding::ZERO })
        .into()
    }

    fn empty(&self) -> Element<'_, Message> {
        let folder = self.tilde(&self.home.join(".local/share/PrismLauncher/instances"));
        center(
            column![
                canvas(Seal::small([0.0; 3], true)).width(120).height(120),
                text("No instances yet").font(DISPLAY).size(30),
                text(format!("Prism Sandbox looks for them in {folder}. Create one in Prism Launcher and come back: this window refreshes when you return to it."))
                    .size(14)
                    .color(SOFT)
                    .center(),
            ]
            .spacing(14)
            .align_x(Center)
            .max_width(460),
        )
        .into()
    }

    fn footer(&self) -> Element<'_, Message> {
        let status = match (&self.notice, &self.locked, &self.failure) {
            (Some(notice), _, _) => {
                row![icon(theme::WARNING, 13.0, AMBER), text(self.short(notice)).size(12.5).color(SOFT)]
            }
            (None, None, None) => row![
                icon(theme::CHECK, 13.0, MINT),
                text("Saved as you go. Changes apply the next time an instance launches.").size(12.5).color(MUTED)
            ],
            _ => row![],
        };
        row![
            status.spacing(8).align_y(Center),
            space::horizontal(),
            text(self.tilde(&self.config_path)).font(MONO).size(11).color(MUTED)
        ]
        .align_y(Center)
        .into()
    }

    fn dialog<'a>(&'a self, result: &'a Result<Vec<Step>, Refusal>) -> Element<'a, Message> {
        let close =
            |label| button(text(label).font(STRONG).size(14.5)).on_press(Message::CloseDialog).padding([11, 22]);
        let (color, body): (_, Element<'_, Message>) = match result {
            Err(refusal) => (
                AMBER,
                column![
                    icon(theme::WARNING, 30.0, AMBER),
                    text(refusal.title).font(DISPLAY).size(26),
                    text(self.short(&refusal.detail)).size(14).color(SOFT),
                    text("Nothing in Prism was changed.").size(13).color(MUTED),
                    row![
                        space::horizontal(),
                        close("Close").style(theme::action(false)),
                        button(text("Try again").font(STRONG).size(14.5))
                            .on_press(Message::Apply)
                            .padding([11, 22])
                            .style(theme::action(true)),
                    ]
                    .spacing(10),
                ]
                .spacing(14)
                .into(),
            ),
            Ok(steps) => {
                let count = |outcome| steps.iter().filter(|step| step.outcome == outcome).count();
                let (changed, failed) = (count(Outcome::Changed), count(Outcome::Failed));
                let (color, glyph, title) = match (failed, changed) {
                    (0, 0) => (MINT, theme::DONE, "Already applied"),
                    (0, _) => (MINT, theme::DONE, "Prism now runs the sandbox"),
                    _ => (RED, theme::FAILED, "Applied, with problems"),
                };
                let summary = format!(
                    "{changed} changed, {} already right, {} using Prism's command{}",
                    count(Outcome::Unchanged),
                    count(Outcome::Inherits),
                    if failed > 0 { format!(", {failed} failed") } else { String::new() }
                );
                let mut list = column![].spacing(12);
                for step in steps {
                    let (step_color, step_glyph) = match step.outcome {
                        Outcome::Changed => (MINT, theme::ARROW),
                        Outcome::Unchanged | Outcome::Inherits => (MUTED, theme::CHECK),
                        Outcome::Failed => (RED, theme::CLOSE),
                    };
                    list = list.push(
                        row![
                            container(icon(step_glyph, 13.0, step_color)).padding(6).style(theme::badge(step_color)),
                            column![
                                text(&step.what).font(STRONG).size(14),
                                text(self.short(&step.detail)).size(12.5).color(SOFT)
                            ]
                            .spacing(1)
                            .width(Fill),
                        ]
                        .spacing(12)
                        .align_y(Center),
                    );
                }
                let mut body = column![
                    icon(glyph, 30.0, color),
                    text(title).font(DISPLAY).size(26),
                    text(summary).font(MONO).size(11.5).color(MUTED),
                    container(scrollable(list.padding(Padding { right: 14.0, ..Padding::ZERO })).style(theme::scroll))
                        .max_height(300),
                ]
                .spacing(14);
                if changed > 0 {
                    body = body.push(
                        text("Each Prism file that changed has a one-time backup beside it, ending in .prism-sandbox.bak.").size(12.5).color(MUTED),
                    );
                }
                (color, body.push(row![space::horizontal(), close("Done").style(theme::action(true))]).into())
            }
        };
        container(body).width(580).padding(28).style(theme::dialog(color)).into()
    }
}

fn settings() -> iced::Settings {
    iced::Settings {
        id: Some("prism-sandbox-gui".to_owned()),
        fonts: theme::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: BODY,
        default_text_size: 15.0.into(),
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
            size: Size::new(1180.0, 800.0),
            min_size: Some(Size::new(1060.0, 720.0)),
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
        click(&mut app, "Apply to Prism");
        assert_eq!(fs::read_to_string(&app.config_path).unwrap(), raw);
        assert!(matches!(&app.dialog, Some(Err(refusal)) if refusal.title == "Fix the settings file first"));

        app.update(Message::CloseDialog);
        click(&mut app, "Move it aside");
        assert_eq!(fs::read_to_string(app.config_path.with_extension("json.broken")).unwrap(), raw);
        click(&mut app, "Network");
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
