//! Per-instance sandbox settings for prism-sandbox. The wrapper reads the same
//! file on every launch, keyed by the instance's folder name.

mod cli;
mod integrity;
mod landscape;
mod policy;
mod prism;
mod theme;
mod view;

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::{env, fs};

use iced::keyboard::{self, Key, Modifiers, key::Named};
use iced::widget::{Id, operation};
use iced::{Size, Subscription, Task, event, mouse, window};
use serde::{Deserialize, Serialize};

use prism::{Blocked, ChangeId, Guard, Instance, Plan, Prism, Report, Wrap};

use policy::{GRANTS, Mount, Policy};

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

/// What a pack gets until the user chooses. Matches `DEFAULT_ACCESS` in the wrapper.
const STANDARD: Options = Options::new(true, true, true);

struct Permission {
    title: &'static str,
    states: [&'static str; 2],
    glyph: char,
    sealed: &'static str,
    open: &'static str,
}

const PERMISSIONS: [Permission; 3] = [
    Permission {
        title: "Keep worlds",
        states: ["Temporary", "Kept"],
        glyph: theme::SAVES,
        sealed: "Existing worlds stay hidden. New worlds disappear on exit.",
        open: "Mods can change or delete this pack’s saved worlds. Keep a backup.",
    },
    Permission {
        title: "Network",
        states: ["Offline", "Online"],
        glyph: theme::NETWORK,
        sealed: "Offline. The game and mods can’t reach servers, local services or the internet.",
        open: "Mods can reach your LAN and localhost, and send out your session token.",
    },
    Permission {
        title: "Sound & microphone",
        states: ["Muted", "Sound + mic"],
        glyph: theme::AUDIO,
        sealed: "The game stays silent and mods can’t record from your microphone.",
        open: "Game audio is on. Mods can also record from your microphone.",
    },
];

const PRESETS: [(&str, Options); 3] = [
    ("Locked down", Options::new(false, false, false)),
    ("Singleplayer", Options::new(true, false, true)),
    ("Multiplayer", STANDARD),
];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Section {
    #[default]
    Access,
    Profiles,
    Mounts,
    Danger,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Filter {
    All,
    Online,
    Microphone,
    Temporary,
    Exposed,
    Pending,
}

/// The search box, the one control iced focuses by itself.
const SEARCH: &str = "search";

#[derive(Clone, Debug, PartialEq)]
enum Message {
    Inspect(String),
    Back,
    Section(Section),
    Shift(bool),
    ProfileName(String),
    SaveProfile,
    AskDelete(String),
    DeleteProfile,
    MountPath(String),
    AddMount(bool),
    RemoveMount(String),
    /// Share a common folder read-only (`false`), writable (`true`) or not at all.
    Share(String, Option<bool>),
    Grant(&'static str),
    Plugin,
    /// Replace (`true`) or delete a SandboxCheck JAR that is not the bundled one.
    RepairPlugin(bool),
    About,
    OpenLink(&'static str),
    FocusName,
    FocusPath,
    Toggle(String, usize),
    Mark(String),
    MarkVisible,
    EditMarked,
    Stage(Edit),
    ReviewAccess,
    ApplyAccess,
    Discard,
    CloseRequested,
    Quit,
    Search(String),
    ClearQuery,
    Filter(Filter),
    /// Open the review of the changes to Prism this control stands for.
    Review(Origin),
    /// Make the reviewed changes.
    Confirm,
    /// Put back what the last confirmed run changed.
    Undo,
    /// Reopen the last result.
    ShowLast,
    /// Restore the last saved batch of access changes.
    UndoPermission,
    CloseDialog,
    /// The window got focus: Prism or an editor may have changed the files.
    Refresh,
    /// Ask before resetting the broken settings file.
    AskReset,
    /// Move the broken settings file aside and start with everything sealed.
    Reset,
    /// Put the settings file's path on the clipboard.
    CopyPath,
    /// Ask before removing settings for folders that no longer exist.
    AskRemoveUnused,
    RemoveUnused,
    ClearSearch,
    /// A key went down. `true` if a widget used it, like the search box typing a space.
    Key(Key, Modifiers, bool),
    /// Keyboard focus moves to the search box.
    FocusSearch,
    /// A mouse button went down: keyboard focus is no longer shown.
    Pointer,
    Zoom(i8),
}

/// What a review is for. It lists the changes for that and nothing else.
#[derive(Clone, Debug, PartialEq)]
enum Origin {
    /// Everything pending: the CLI's `setup`.
    All,
    /// Every pack that runs without the sandbox.
    Exposed,
    /// These packs only.
    Protect(Vec<String>),
    /// Prism's default command, which new packs use.
    Default,
    /// Launch flags, of one pack or of all.
    Flags(Option<String>),
    /// The sandbox script alone.
    Script,
    /// Explicit opt-out, never part of a pending repair.
    Disable(Vec<String>),
}

#[derive(Clone, Debug, PartialEq)]
enum Edit {
    Profile(Policy),
    Set(usize, bool),
}

enum Dialog {
    DeleteProfile(String),
    About,
    Batch,
    Access,
    Quit,
    Review {
        origin: Origin,
        plan: Plan,
        error: Option<String>,
    },
    /// Shows `App::last`.
    Result {
        error: Option<String>,
    },
    /// Confirm resetting the broken settings file.
    Reset,
    /// Confirm removing settings for folders that no longer exist.
    RemoveUnused,
}

type Access = BTreeMap<String, Policy>;

struct App {
    home: PathBuf,
    /// `/proc`, where a running Prism shows up.
    proc: PathBuf,
    config_path: PathBuf,
    config: Access,
    /// What is wrong with the settings file. While set, the file is never
    /// overwritten: the user may have edited it by hand.
    locked: Option<String>,
    /// The file as last read or written, `None` if it did not exist. A write
    /// only happens while the file on disk still matches it.
    loaded: Option<Vec<u8>>,
    draft: Access,
    undo_access: Access,
    marked: BTreeSet<String>,
    anchor: Option<String>,
    shift: bool,
    page: Option<String>,
    section: Section,
    profiles: Access,
    profile_name: String,
    profile_error: Option<String>,
    mount_path: String,
    /// Paths of `policy::COMMON`, in its order.
    common: Vec<String>,
    page_error: Option<String>,
    integrity: integrity::Status,
    save_error: Option<String>,
    /// One-line message about the settings file, such as a reload.
    notice: Option<String>,
    prism: Prism,
    search: String,
    filter: Filter,
    /// Tenths of the desktop scale, for this session.
    zoom: i8,
    /// Pending changes to Prism, worked out on every refresh.
    plan: Plan,
    /// Why changes to Prism can't be made now.
    blocked: Option<Blocked>,
    dialog: Option<Dialog>,
    /// The last confirmed run, with its Undo, until the next one or until the app quits.
    last: Option<Report>,
    /// The control with keyboard focus, named by the message it sends.
    focus: Option<Message>,
    /// The control that opened the dialog, which gets focus back when it closes.
    opener: Option<Message>,
    /// The focusable controls on screen, in layout order, and whether each is
    /// a primary button. Filled by the view.
    targets: RefCell<Vec<(Message, bool)>>,
    /// Focus (`true`) or leave (`false`) the search box after this update.
    search_focus: Option<bool>,
    /// Text to put on the clipboard after this update.
    copy: Option<String>,
    exiting: bool,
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
            draft: Access::new(),
            undo_access: Access::new(),
            marked: BTreeSet::new(),
            anchor: None,
            shift: false,
            page: None,
            section: Section::Access,
            profiles: Access::new(),
            profile_name: String::new(),
            profile_error: None,
            mount_path: String::new(),
            common: policy::COMMON
                .iter()
                .map(|(name, key, _)| policy::common_path(home, config_home, name, key))
                .collect(),
            page_error: None,
            integrity: integrity::inspect(home, None),
            save_error: None,
            notice: None,
            plan: prism::pending(home, &prism, None),
            prism,
            search: String::new(),
            filter: Filter::All,
            zoom: 10,
            blocked: None,
            dialog: None,
            last: None,
            focus: None,
            opener: None,
            targets: RefCell::new(Vec::new()),
            search_focus: None,
            copy: None,
            exiting: false,
        };
        app.load();
        app.load_profiles();
        app.blocked = prism::blocked(home, &app.proc);
        app
    }

    fn load(&mut self) {
        let path = self.config_path.display();
        let raw = fs::read(&self.config_path);
        (self.config, self.locked) = match &raw {
            Ok(raw) => match policy::parse(raw, &self.home) {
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
        match fs::read(&self.config_path) {
            Ok(raw) => Some(&raw) != self.loaded.as_ref(),
            Err(err) => self.loaded.is_some() || err.kind() != std::io::ErrorKind::NotFound,
        }
    }

    /// Writes `config` and returns the text written.
    fn save(path: &Path, config: &Access) -> std::io::Result<String> {
        use std::io::Write;
        let dir = path.parent().expect("config path has a parent");
        fs::create_dir_all(dir)?;
        let mut temp = tempfile::NamedTempFile::new_in(dir)?;
        let raw = serde_json::to_string_pretty(config)? + "\n";
        temp.write_all(raw.as_bytes())?;
        temp.persist(path)?;
        Ok(raw)
    }

    /// Writes `config` if the file is unchanged since it was read. Otherwise
    /// reloads it, says so and returns `Err(None)`. Memory changes only after
    /// a successful write.
    fn commit(&mut self, config: Access) -> Result<(), Option<String>> {
        if self.reload_if_changed() {
            return Err(None);
        }
        match Self::save(&self.config_path, &config) {
            Ok(raw) => {
                (self.config, self.loaded) = (config, Some(raw.into_bytes()));
                Ok(())
            }
            Err(err) => Err(Some(format!("Could not save {}: {err}", self.config_path.display()))),
        }
    }

    fn reload_if_changed(&mut self) -> bool {
        let changed = self.changed_on_disk();
        if changed {
            self.load();
            self.clear_edits();
            self.notice =
                Some("The settings file changed outside this app. It was reloaded and nothing was saved.".into());
        }
        changed
    }

    fn instance(&self, folder: &str) -> Option<&Instance> {
        self.prism.instances.iter().find(|i| i.folder == folder)
    }

    fn settings(&self, folder: &str) -> Policy {
        self.config.get(folder).cloned().unwrap_or_else(|| self.fallback(folder).into())
    }

    /// Access without a settings entry. A pack about to be protected gets the
    /// standard access, whichever script is installed: `confirm` writes it down.
    fn fallback(&self, folder: &str) -> Options {
        match self.instance(folder) {
            Some(Instance { guard: Guard::Exposed(_), .. }) => STANDARD,
            _ => self.prism.fallback,
        }
    }

    /// What the instance really gets: the app's settings plus any flags in its wrapper command.
    fn granted(&self, instance: &Instance) -> Policy {
        let mut policy = self.settings(&instance.folder);
        policy.base = policy.base.or(instance.flags);
        policy
    }

    fn editable(&self, i: &Instance) -> bool {
        self.locked.is_none() && matches!(i.guard, Guard::Global | Guard::Own)
    }

    /// Packs outside the sandbox can be selected too, to protect them together.
    fn selectable(&self, i: &Instance) -> bool {
        self.locked.is_none() && !matches!(i.guard, Guard::Unreadable(_))
    }

    fn proposed(&self, i: &Instance) -> Policy {
        let mut policy = self.draft.get(&i.folder).cloned().unwrap_or_else(|| self.settings(&i.folder));
        policy.base = policy.base.or(i.flags);
        policy
    }

    fn stage(&mut self, folder: &str, edit: Edit) {
        let Some(i) = self.instance(folder).filter(|i| self.editable(i)) else { return };
        let current = self.draft.get(folder).cloned().unwrap_or_else(|| self.settings(folder));
        let old = current.base.flags();
        let mut next = match edit {
            Edit::Profile(profile) => {
                if profile.base.or(i.flags) != profile.base {
                    return;
                }
                profile
            }
            Edit::Set(idx, on) => {
                if i.flags.flags()[idx] {
                    return;
                }
                let mut flags = old;
                flags[idx] = on;
                Policy { base: Options::new(flags[0], flags[1], flags[2]), ..current }
            }
        };
        // Never persist a command-only grant as a side effect.
        let mut flags = next.base.flags();
        for (idx, forced) in i.flags.flags().into_iter().enumerate() {
            if forced {
                flags[idx] = old[idx];
            }
        }
        next.base = Options::new(flags[0], flags[1], flags[2]);
        if next == self.settings(folder) {
            self.draft.remove(folder);
            if self.filter == Filter::Pending {
                self.marked.remove(folder);
            }
        } else {
            self.draft.insert(folder.to_owned(), next);
        }
        self.notice = None;
        self.save_error = None;
    }

    fn check_integrity(&mut self) {
        self.integrity = integrity::inspect(&self.home, self.page.as_deref());
    }

    fn clear_selection(&mut self) {
        self.marked.clear();
        self.anchor = None;
    }

    fn mark(&mut self, folder: String) {
        if !self.instance(&folder).is_some_and(|i| self.selectable(i)) {
            return;
        }
        if self.shift
            && let Some(anchor) = &self.anchor
        {
            let visible = self.visible();
            let index = |name: &str| visible.iter().position(|i| i.folder == name);
            if let (Some(a), Some(b)) = (index(anchor), index(&folder)) {
                let range: Vec<_> = visible[a.min(b)..=a.max(b)]
                    .iter()
                    .filter(|i| self.selectable(i))
                    .map(|i| i.folder.clone())
                    .collect();
                self.marked.extend(range);
                return;
            }
        }
        self.anchor = if self.marked.remove(&folder) {
            None
        } else {
            self.marked.insert(folder.clone());
            Some(folder)
        };
    }

    fn change_exception(&mut self, message: Message) {
        let Some(folder) = self.page.clone() else { return };
        let Some(i) = self.instance(&folder) else { return };
        let mut policy = self.proposed(i);
        self.page_error = None;
        match message {
            Message::Grant(key) => {
                if !policy.allow.remove(key) {
                    policy.allow.insert(key.to_owned());
                }
            }
            Message::AddMount(writable) => {
                policy.mounts.push(Mount { path: self.mount_path.clone(), writable });
                if let Err(error) = policy.validate(&self.home) {
                    self.page_error = Some(error);
                    return;
                }
                self.mount_path.clear();
            }
            Message::RemoveMount(path) => policy.mounts.retain(|m| m.path != path),
            Message::Share(path, access) => {
                policy.mounts.retain(|m| m.path != path);
                if let Some(writable) = access {
                    policy.mounts.push(Mount { path, writable });
                    if let Err(error) = policy.validate(&self.home) {
                        self.page_error = Some(error);
                        return;
                    }
                }
            }
            _ => return,
        }
        self.stage(&folder, Edit::Profile(policy));
    }

    fn clear_edits(&mut self) {
        self.draft.clear();
        self.undo_access.clear();
        self.clear_selection();
        self.save_error = None;
        if matches!(self.dialog, Some(Dialog::Access | Dialog::Batch | Dialog::Quit)) {
            self.close();
        }
    }

    fn save_access(&mut self, undo: bool) {
        self.refresh();
        let edits = if undo { &self.undo_access } else { &self.draft };
        if edits.is_empty() || self.locked.is_some() {
            return;
        }
        let mut config = self.config.clone();
        let mut previous = Access::new();
        for (folder, options) in edits {
            if let Err(error) = options.validate(&self.home) {
                if undo {
                    self.notice = Some(error);
                } else {
                    self.save_error = Some(error);
                }
                return;
            }
            if !undo {
                previous.insert(folder.clone(), self.settings(folder));
            }
            // Always written out: a missing entry means the default access, not none.
            config.insert(folder.clone(), options.clone());
        }
        let count = edits.len();
        match self.commit(config) {
            Ok(()) => {
                self.clear_edits();
                self.undo_access = previous;
                let verb = if undo { "Restored" } else { "Saved" };
                self.notice = Some(format!(
                    "{verb} access for {count} pack{}. Applies next launch.",
                    if count == 1 { "" } else { "s" }
                ));
            }
            Err(Some(error)) if !undo => self.save_error = Some(error),
            Err(Some(error)) => self.notice = Some(error),
            Err(None) => {}
        }
    }

    /// The pending changes `origin` stands for.
    fn scope(&self, origin: &Origin) -> Plan {
        if let Origin::Disable(folders) = origin {
            return prism::pending(&self.home, &self.prism, Some(folders));
        }
        let plan = self.plan.clone();
        let sandboxed = matches!(self.prism.global, Wrap::Sandbox(_));
        match origin {
            Origin::All => plan.all(),
            Origin::Exposed => {
                let inherits = self.prism.instances.iter().any(|i| !i.own && matches!(i.guard, Guard::Exposed(_)));
                plan.all().pick(|id| match id {
                    ChangeId::Own(_) | ChangeId::Adopt(_) => true,
                    ChangeId::Default => inherits,
                    _ => false,
                })
            }
            Origin::Protect(folders) => {
                plan.pick(|id| id.folder().is_some_and(|folder| folders.iter().any(|f| f == folder)))
            }
            Origin::Default => plan.pick(|id| *id == ChangeId::Default),
            Origin::Flags(folder) => plan.pick(|id| match id {
                ChangeId::MoveFlags(own) => folder.as_ref().is_none_or(|folder| folder == own),
                // With the sandbox already in it, all that is left to change is its flags.
                ChangeId::Default => folder.is_none() && sandboxed,
                _ => false,
            }),
            Origin::Script => plan.pick(|id| *id == ChangeId::Script),
            Origin::Disable(_) => unreachable!("returned above"),
        }
    }

    /// Opens the review of the changes `origin` stands for.
    fn review(&mut self, origin: Origin) {
        if !self.draft.is_empty() {
            return;
        }
        self.refresh();
        if self.locked.is_some() || matches!(self.blocked, Some(Blocked::Path(_))) {
            return;
        }
        let plan = self.scope(&origin);
        if !plan.changes.is_empty() {
            self.open(Dialog::Review { origin, plan, error: None });
        }
    }

    /// Makes the reviewed changes: settings file first, then Prism's files.
    fn confirm(&mut self) {
        let Some(Dialog::Review { origin, plan, .. }) = self.dialog.take() else {
            return;
        };
        let reopen = |app: &mut App, plan, error: &str| {
            app.dialog = Some(Dialog::Review { origin: origin.clone(), plan, error: Some(error.to_owned()) });
        };
        self.blocked = prism::blocked(&self.home, &self.proc);
        if let Some(blocked) = &self.blocked {
            let why = blocked_text(blocked);
            return reopen(self, plan, &why);
        }
        if self.locked.is_some() {
            return reopen(self, plan, "The settings file is broken. Fix it before changing Prism.");
        }
        // Prism's files may have changed while the review was open.
        self.prism = Prism::read(&self.home);
        self.plan = prism::pending(&self.home, &self.prism, None);
        let fresh = self.scope(&origin);
        if fresh.changes != plan.changes {
            if fresh.changes.is_empty() {
                self.close();
                self.refresh();
                self.notice = Some("Prism's files changed. Nothing was written. Review the packs again.".into());
                return;
            }
            return reopen(self, fresh, "Prism's files changed since this list was made. Check it again.");
        }
        let mut config = self.config.clone();
        // An older script gives packs without an entry nothing, this app's version
        // the standard access. Write down what each has, so an update never opens a pack.
        if self.prism.fallback != STANDARD {
            for i in &self.prism.instances {
                config.entry(i.folder.clone()).or_insert_with(|| self.fallback(&i.folder).into());
            }
        }
        // Flags leave the commands, so what they opened is kept in the settings file first.
        for (folder, flags) in plan.moves() {
            let settings = config.entry(folder.clone()).or_insert_with(|| self.fallback(folder).into());
            settings.base = settings.base.or(*flags);
        }
        if config != self.config
            && let Err(error) = self.commit(config)
        {
            let error = error.unwrap_or_else(|| self.notice.clone().unwrap_or_default());
            return reopen(self, plan, &format!("{error} Nothing in Prism was changed."));
        }
        self.clear_edits();
        self.last = Some(prism::apply(&self.home, &plan));
        self.show_result();
    }

    fn show_result(&mut self) {
        self.dialog = Some(Dialog::Result { error: None });
        self.set_focus(Some(Message::CloseDialog));
        self.refresh();
    }

    fn undo(&mut self) {
        self.blocked = prism::blocked(&self.home, &self.proc);
        if let Some(blocked) = &self.blocked {
            self.dialog = Some(Dialog::Result { error: Some(blocked_text(blocked)) });
            return;
        }
        if let Some(last) = &self.last {
            self.undo_access.clear();
            self.last = Some(prism::undo(last));
        }
        self.show_result();
    }

    fn set_focus(&mut self, focus: Option<Message>) {
        self.search_focus = Some(focus == Some(Message::FocusSearch));
        self.focus = focus;
    }

    fn open(&mut self, dialog: Dialog) {
        if self.dialog.is_none() {
            self.opener = self.focus.take();
        }
        self.search_focus = Some(false);
        // Removing protection or data always starts on Cancel.
        if matches!(
            dialog,
            Dialog::Reset
                | Dialog::RemoveUnused
                | Dialog::Quit
                | Dialog::Access
                | Dialog::DeleteProfile(_)
                | Dialog::Review { origin: Origin::Disable(_), .. }
        ) {
            self.focus = Some(Message::CloseDialog);
        }
        self.dialog = Some(dialog);
    }

    fn matches_filter(&self, instance: &Instance, filter: Filter) -> bool {
        match filter {
            Filter::All => true,
            Filter::Pending => self.draft.contains_key(&instance.folder),
            Filter::Online => self.editable(instance) && self.granted(instance).base.online,
            Filter::Microphone => self.editable(instance) && self.granted(instance).base.audio,
            Filter::Temporary => self.editable(instance) && !self.granted(instance).base.keep_saves,
            Filter::Exposed => matches!(instance.guard, Guard::Exposed(_)),
        }
    }

    /// The instances the search and the filter let through, in list order.
    fn visible(&self) -> Vec<&Instance> {
        let needle = self.search.to_lowercase();
        self.prism
            .instances
            .iter()
            .filter(|instance| {
                needle.is_empty()
                    || instance.name.to_lowercase().contains(&needle)
                    || instance.folder.to_lowercase().contains(&needle)
                    || instance.meta.to_lowercase().contains(&needle)
            })
            .filter(|instance| self.matches_filter(instance, self.filter))
            .collect()
    }

    /// Settings kept for instance folders that no longer exist.
    fn unused(&self) -> Vec<String> {
        if self.prism.error.is_some() {
            // The list may be incomplete, so nothing counts as unused.
            return Vec::new();
        }
        let folders: Vec<&str> = self.prism.instances.iter().map(|instance| instance.folder.as_str()).collect();
        self.config.keys().filter(|folder| !folders.contains(&folder.as_str())).cloned().collect()
    }

    /// Moves the broken settings file aside, under a name that never replaces an older one.
    fn reset(&mut self) {
        let seconds =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs());
        let name = format!("json.broken-{}", timestamp(seconds));
        let backup = (1..)
            .map(|n| self.config_path.with_extension(if n == 1 { name.clone() } else { format!("{name}-{n}") }))
            .find(|path| !path.exists())
            .expect("some name is free");
        // Kept, not deleted: it may hold choices the user wants to copy back.
        self.notice = match fs::rename(&self.config_path, &backup) {
            Ok(()) => Some(format!(
                "The settings file was reset. The broken one is kept as {}.",
                backup.file_name().unwrap_or_default().to_string_lossy()
            )),
            Err(err) => Some(format!("Could not move {}: {err}", self.config_path.display())),
        };
        self.load();
        self.clear_edits();
    }

    fn close(&mut self) {
        self.dialog = None;
        let opener = self.opener.take();
        self.set_focus(opener);
    }

    /// Global shortcuts and navigation within the visible controls.
    fn key(&mut self, key: Key, modifiers: Modifiers, captured: bool) {
        if modifiers.command() {
            match key.as_ref() {
                Key::Character("+" | "=") => return self.update(Message::Zoom(1)),
                Key::Character("-") => return self.update(Message::Zoom(-1)),
                Key::Character("0") => return self.update(Message::Zoom(0)),
                Key::Character("z")
                    if self.dialog.is_none()
                        && self.draft.is_empty()
                        && !matches!(
                            self.focus,
                            Some(Message::FocusSearch | Message::FocusName | Message::FocusPath)
                        ) =>
                {
                    return self.update(Message::UndoPermission);
                }
                Key::Character("s") if self.dialog.is_none() && !self.draft.is_empty() => {
                    return self.update(Message::ReviewAccess);
                }
                Key::Character("f")
                    if self.dialog.is_none() && self.page.is_none() && !self.prism.instances.is_empty() =>
                {
                    return self.set_focus(Some(Message::FocusSearch));
                }
                _ => {}
            }
        }
        let targets = self.targets.borrow().clone();
        let position = self.focus.as_ref().and_then(|focus| targets.iter().position(|(target, _)| target == focus));
        // The neighbours of the focused control that are of its own kind, like list rows.
        let step = |forward: bool, kind: fn(&Message) -> bool| {
            let index = position?;
            kind(&targets[index].0).then_some(())?;
            let mut others = targets.iter().enumerate().filter(|(_, (target, _))| kind(target)).map(|(at, _)| at);
            if forward { others.find(|at| *at > index) } else { others.rfind(|at| *at < index) }
        };
        match key.as_ref() {
            Key::Named(Named::Tab) if !targets.is_empty() => {
                let count = targets.len();
                let next = match (position, modifiers.shift()) {
                    (Some(at), false) => (at + 1) % count,
                    (Some(at), true) => (at + count - 1) % count,
                    (None, false) => 0,
                    (None, true) => count - 1,
                };
                self.set_focus(Some(targets[next].0.clone()));
            }
            Key::Named(Named::Escape) => {
                if self.dialog.is_some() {
                    self.close();
                } else if self.page.is_some() {
                    self.update(Message::Back);
                } else {
                    self.search.clear();
                    self.clear_selection();
                    if self.focus == Some(Message::FocusSearch) {
                        self.set_focus(None);
                    }
                }
            }
            Key::Named(Named::Enter | Named::Space) if !captured => {
                let space = key == Key::Named(Named::Space);
                let target = match position {
                    Some(at) => Some(targets[at].0.clone()),
                    // Enter with nothing focused runs the dialog's primary button.
                    None if !space && self.dialog.is_some() => {
                        targets.iter().find(|(_, primary)| *primary).map(|(target, _)| target.clone())
                    }
                    None => None,
                };
                if let Some(target) = target
                    .filter(|target| !matches!(target, Message::FocusSearch | Message::FocusName | Message::FocusPath))
                {
                    self.update(target);
                }
            }
            Key::Named(arrow @ (Named::ArrowUp | Named::ArrowDown | Named::ArrowLeft | Named::ArrowRight))
                if !captured =>
            {
                let forward = matches!(arrow, Named::ArrowDown | Named::ArrowRight);
                let rows = |target: &Message| matches!(target, Message::Inspect(_));
                let filters = |target: &Message| matches!(target, Message::Filter(_));
                let presets = |target: &Message| matches!(target, Message::Stage(_));
                if matches!(arrow, Named::ArrowUp | Named::ArrowDown) {
                    if let Some(at) = step(forward, rows) {
                        self.set_focus(Some(targets[at].0.clone()));
                    }
                } else if let Some(at) = step(forward, filters).or_else(|| step(forward, presets)) {
                    self.set_focus(Some(targets[at].0.clone()));
                }
            }
            _ => {}
        }
    }

    /// `update` for the runtime: also moves the search box's own focus.
    fn run(&mut self, message: Message) -> Task<Message> {
        let filter = self.filter;
        let navigate = matches!(message, Message::Section(_) | Message::Inspect(_));
        self.update(message);
        if self.exiting {
            return iced::exit();
        }
        let scroll = if navigate && self.page.is_some() {
            operation::snap_to("details", operation::RelativeOffset::START)
        } else if self.filter != filter || self.search_focus == Some(true) || self.focus == Some(Message::FocusSearch) {
            operation::snap_to("packs", operation::RelativeOffset::START)
        } else {
            Task::none()
        };
        let copy = self.copy.take().map_or_else(Task::none, iced::clipboard::write);
        let focus = match self.search_focus.take() {
            Some(true) => operation::focus(Id::new(SEARCH)),
            // Focusing nothing takes focus away from the search box.
            Some(false) => operation::focus(Id::new(match self.focus {
                Some(Message::FocusPath) => "path",
                Some(Message::FocusName) => "profile",
                _ => "nothing",
            })),
            None => Task::none(),
        };
        Task::batch([copy, focus, scroll])
    }

    fn refresh(&mut self) {
        let prism = Prism::read(&self.home);
        let changed = self.changed_on_disk();
        let stale = !self.draft.is_empty() || !self.undo_access.is_empty() || !self.marked.is_empty();
        // Never apply a reviewed edit to a renamed, missing or newly unprotected pack.
        if changed || (stale && self.prism.instances != prism.instances) {
            if changed {
                self.load();
                if matches!(self.dialog, Some(Dialog::Reset)) {
                    self.close();
                }
            }
            self.clear_edits();
            if stale {
                self.notice = Some("Files changed outside the app. Reloaded access and cleared pending edits.".into());
            }
        }
        self.prism = prism;
        self.plan = prism::pending(&self.home, &self.prism, None);
        self.blocked = prism::blocked(&self.home, &self.proc);
    }

    fn update(&mut self, message: Message) {
        match message {
            Message::Zoom(step) => self.zoom = if step == 0 { 10 } else { (self.zoom + step).clamp(7, 15) },
            Message::Inspect(folder)
                if self.shift
                    && self.anchor.is_some()
                    && self.instance(&folder).is_some_and(|i| self.selectable(i)) =>
            {
                self.mark(folder)
            }
            Message::Inspect(folder) => {
                self.page = Some(folder);
                self.update(Message::Section(Section::Access));
                self.check_integrity();
            }
            Message::Section(section) => {
                self.set_focus(None);
                self.section = section;
                self.page_error = None;
                self.profile_name.clear();
                self.mount_path.clear();
            }
            Message::Back => {
                let previous = self.page.take();
                self.set_focus(previous.map(Message::Inspect));
                self.check_integrity();
            }
            Message::Shift(held) => self.shift = held,
            Message::ProfileName(name) => {
                self.profile_name = name;
                self.focus = Some(Message::FocusName);
            }
            Message::MountPath(path) => {
                self.mount_path = path;
                self.focus = Some(Message::FocusPath);
            }
            Message::FocusName | Message::FocusPath => self.set_focus(Some(message)),
            Message::SaveProfile => {
                let name = self.profile_name.trim().to_owned();
                if let Some(i) = self.page.as_deref().and_then(|f| self.instance(f)) {
                    self.page_error = self.save_profile(&name, Some(self.proposed(i))).err();
                    if self.page_error.is_none() {
                        self.notice = Some(format!("Saved profile “{name}”."));
                        self.profile_name.clear();
                    }
                }
            }
            Message::AskDelete(name) => self.open(Dialog::DeleteProfile(name)),
            Message::DeleteProfile => {
                if let Some(Dialog::DeleteProfile(name)) = self.dialog.take() {
                    self.page_error = self.save_profile(&name, None).err();
                    self.close();
                }
            }
            Message::Grant(_) | Message::AddMount(_) | Message::RemoveMount(_) | Message::Share(..) => {
                self.change_exception(message)
            }
            Message::Plugin | Message::RepairPlugin(_) => {
                if let Some(folder) = &self.page {
                    let (enabled, repair) = match message {
                        Message::RepairPlugin(keep) => (keep, true),
                        _ => (!self.integrity.installed, false),
                    };
                    self.page_error = integrity::set_plugin(&self.home, folder, enabled, repair).err();
                    self.check_integrity();
                }
            }
            Message::About => self.open(Dialog::About),
            Message::OpenLink(url) => {
                if std::process::Command::new("xdg-open").arg(url).spawn().is_err() {
                    self.copy = Some(url.to_owned());
                    self.notice = Some("Could not open a browser. Link copied.".into());
                }
            }
            Message::Toggle(folder, idx) => {
                if let Some(i) = self.instance(&folder) {
                    self.stage(&folder, Edit::Set(idx, !self.proposed(i).base.flags()[idx]));
                }
            }
            Message::Mark(folder) => self.mark(folder),
            Message::MarkVisible => {
                self.anchor = None;
                if self.marked.is_empty() {
                    self.marked =
                        self.visible().into_iter().filter(|i| self.selectable(i)).map(|i| i.folder.clone()).collect();
                } else {
                    self.clear_selection();
                }
            }
            Message::EditMarked if !self.marked.is_empty() => self.open(Dialog::Batch),
            Message::Stage(edit) => match &self.dialog {
                None => {
                    if let Some(folder) = self.page.clone() {
                        self.stage(&folder, edit);
                    }
                }
                Some(Dialog::Batch) => {
                    self.anchor = None;
                    for folder in std::mem::take(&mut self.marked) {
                        self.stage(&folder, edit.clone());
                    }
                    self.close();
                }
                _ => return,
            },
            Message::ReviewAccess if !self.draft.is_empty() => self.open(Dialog::Access),
            Message::ApplyAccess if matches!(self.dialog, Some(Dialog::Access)) => self.save_access(false),
            Message::Discard => {
                self.draft.clear();
                self.clear_selection();
                self.save_error = None;
            }
            Message::CloseRequested if !self.draft.is_empty() => self.open(Dialog::Quit),
            Message::CloseRequested | Message::Quit => self.exiting = true,
            Message::UndoPermission if self.draft.is_empty() => self.save_access(true),
            Message::EditMarked | Message::ReviewAccess | Message::ApplyAccess | Message::UndoPermission => {}
            Message::Search(search) => {
                self.search = search;
                self.focus = Some(Message::FocusSearch);
                self.clear_selection();
            }
            Message::ClearQuery => {
                self.search.clear();
                self.clear_selection();
                self.set_focus(Some(Message::FocusSearch));
            }
            Message::ClearSearch => {
                self.search.clear();
                self.filter = Filter::All;
                self.clear_selection();
            }
            Message::Key(key, modifiers, captured) => self.key(key, modifiers, captured),
            Message::FocusSearch => self.set_focus(Some(Message::FocusSearch)),
            Message::Pointer => {
                if self.dialog.is_none() {
                    self.focus = None;
                }
            }
            Message::Filter(filter) => {
                self.page = None;
                self.filter = filter;
                if filter == Filter::Pending {
                    self.search.clear();
                }
                self.clear_selection();
            }
            Message::Review(origin) => self.review(origin),
            Message::Confirm => self.confirm(),
            Message::Undo => self.undo(),
            Message::ShowLast => {
                if self.last.is_some() {
                    self.open(Dialog::Result { error: None });
                }
            }
            Message::CloseDialog => self.close(),
            Message::Refresh => {
                self.refresh();
                self.load_profiles();
                self.check_integrity();
            }
            Message::AskReset => self.open(Dialog::Reset),
            Message::Reset => {
                self.close();
                if self.locked.is_some() && !self.reload_if_changed() {
                    self.reset();
                }
            }
            Message::CopyPath => self.copy = Some(self.config_path.display().to_string()),
            Message::AskRemoveUnused => self.open(Dialog::RemoveUnused),
            Message::RemoveUnused => {
                self.close();
                let mut config = self.config.clone();
                for folder in self.unused() {
                    config.remove(&folder);
                }
                if let Err(Some(error)) = self.commit(config) {
                    self.notice = Some(error);
                }
            }
        }
        if self.draft.is_empty() && self.filter == Filter::Pending {
            self.filter = Filter::All;
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        event::listen_with(|event, status, _| match event {
            iced::Event::Window(window::Event::Focused) => Some(Message::Refresh),
            iced::Event::Window(window::Event::Unfocused) => Some(Message::Shift(false)),
            iced::Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                Some(Message::Shift(modifiers.shift()))
            }
            iced::Event::Window(window::Event::CloseRequested) => Some(Message::CloseRequested),
            iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                Some(Message::Key(key, modifiers, status == event::Status::Captured))
            }
            iced::Event::Mouse(mouse::Event::ButtonPressed(_)) => Some(Message::Pointer),
            _ => None,
        })
    }
}

/// `seconds` since 1970 as "20261220-143005", in UTC.
fn timestamp(seconds: u64) -> String {
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    // Days to a civil date, after Howard Hinnant's `civil_from_days`.
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}{month:02}{day:02}-{:02}{:02}{:02}", rest / 3600, rest % 3600 / 60, rest % 60)
}

/// Why changes to Prism can't be made, in a sentence for a disabled button.
fn blocked_text(blocked: &Blocked) -> String {
    match blocked {
        Blocked::Running => "Close Prism Launcher before confirming. It rewrites these files when it exits.".to_owned(),
        Blocked::Path(why) => why.clone(),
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
    let args: Vec<_> = env::args().skip(1).collect();
    if !args.is_empty() {
        return if cli::run(App::new(&home, &config_home), args) == std::process::ExitCode::SUCCESS {
            Ok(())
        } else {
            std::process::exit(1)
        };
    }
    iced::application(move || App::new(&home, &config_home), App::run, App::view)
        .title("Prism Sandbox")
        .settings(settings())
        .window(window::Settings {
            exit_on_close_request: false,
            size: Size::new(1120.0, 820.0),
            min_size: Some(Size::new(480.0, 480.0)),
            // Matches prism-sandbox.desktop, so the desktop shows its name and icon.
            platform_specific: window::settings::PlatformSpecific {
                application_id: "prism-sandbox".into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .theme(|_: &App| theme::theme())
        .scale_factor(|app| f32::from(app.zoom) / 10.0)
        .subscription(App::subscription)
        .run()
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced_test::simulator;

    const SEALED: &str = r#"{"ATM10": {"keep_saves": false, "online": false, "audio": false}}"#;
    /// The shield on an instance's page while its sandbox is on.
    const SHIELD_ON: &str = "\u{e1ff}";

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
        app.update(Message::Refresh);
        (root, app)
    }

    fn click(app: &mut App, label: &str) {
        assert!(try_click(app, label), "no control labelled {label:?}");
    }

    fn try_click(app: &mut App, label: &str) -> bool {
        // Tall, so controls at the bottom of a page are on screen.
        let mut ui = iced_test::Simulator::with_size(settings(), (1024.0, 2000.0), app.view());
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

    fn save_review(app: &mut App) {
        click(app, "Review access…");
        click(app, "Save changes");
    }

    #[test]
    fn changes_are_proposals_until_saved_and_can_be_reverted_in_place() {
        let (_root, mut app) = setup(Some(SEALED));
        click(&mut app, "Offline");
        click(&mut app, "Review access…");
        press(&mut app, Key::Named(Named::Enter), Modifiers::empty());
        assert!(app.dialog.is_none());
        assert_eq!(fs::read_to_string(&app.config_path).unwrap(), SEALED);
        app.update(Message::Toggle("ATM10".into(), 1));
        assert!(app.draft.is_empty());
        click(&mut app, "Offline");
        save_review(&mut app);
        assert_eq!(saved(&app), serde_json::json!({"ATM10": {"keep_saves": false, "online": true, "audio": false}}));
        app.update(Message::Toggle("ATM10".into(), 1));
        save_review(&mut app);
        // Written out: without an entry the pack would get the default access.
        assert_eq!(saved(&app), serde_json::from_str::<serde_json::Value>(SEALED).unwrap());
    }

    #[test]
    fn shift_selects_the_visible_range_in_either_direction_skipping_unreadable_packs() {
        let (root, mut app) = setup(None);
        fs::create_dir_all(prism_file(&root, "instances/BB/instance.cfg")).unwrap();
        for name in ["B", "C", "D", "Outside"] {
            let dir = prism_file(&root, "instances").join(name);
            fs::create_dir(&dir).unwrap();
            fs::write(dir.join("instance.cfg"), if name == "C" { "OverrideCommands=true\n" } else { "" }).unwrap();
        }
        app.update(Message::Refresh);
        for (first, last) in [("ATM10", "D"), ("D", "ATM10")] {
            app.update(Message::Mark(first.into()));
            app.update(Message::Shift(true));
            app.update(Message::Inspect(last.into()));
            assert_eq!(app.marked, BTreeSet::from(["ATM10".into(), "B".into(), "C".into(), "D".into()]));
            assert_eq!(app.page, None);
            app.update(Message::Shift(false));
            app.update(Message::ClearSearch);
        }
    }

    #[test]
    fn a_custom_profile_restores_only_reviewed_grants_and_paths() {
        let (root, mut app) = setup(None);
        let path = root.path().join("textures");
        fs::create_dir(&path).unwrap();
        click(&mut app, "All the Mods 10");
        click(&mut app, "Danger zone");
        app.update(Message::Grant("ssh"));
        click(&mut app, "Shared paths");
        app.update(Message::MountPath(path.display().to_string()));
        click(&mut app, "Add read only");
        click(&mut app, "Profiles");
        assert!(try_click(&mut app, "Danger zone: SSH keys"));
        assert!(try_click(&mut app, "Shared paths: ~/textures (read only)"));
        app.update(Message::ProfileName("Textures".into()));
        click(&mut app, "Save profile");
        click(&mut app, "Discard");
        assert!(!app.config_path.exists());
        app.update(Message::Refresh);
        click(&mut app, "Textures");
        save_review(&mut app);
        app.load();
        assert_eq!(app.settings("ATM10").allow, BTreeSet::from(["ssh".into()]));
        assert_eq!(app.settings("ATM10").mounts, vec![Mount { path: path.display().to_string(), writable: false }]);
        click(&mut app, "Delete…");
        click(&mut app, "Delete profile");
        assert!(app.profiles.is_empty());
        assert_eq!(app.settings("ATM10").exceptions(), 2);
    }

    #[test]
    fn profiles_change_all_three_permissions_together() {
        let (_root, mut app) = setup(Some(SEALED));
        click(&mut app, "All the Mods 10");
        assert!(!try_click(&mut app, "Locked down"));
        click(&mut app, "Profiles");
        for (name, options) in PRESETS.into_iter().rev() {
            click(&mut app, name);
            save_review(&mut app);
            assert_eq!(app.settings("ATM10"), Policy::from(options));
        }
        assert_eq!(saved(&app), serde_json::from_str::<serde_json::Value>(SEALED).unwrap());
    }

    #[test]
    fn conflicting_entries_cannot_silently_expand_access() {
        let raw = r#"{"ATM10":{"keep_saves":false,"online":false,"audio":false},
                      "ATM10":{"keep_saves":false,"online":true,"audio":false}}"#;
        let (_root, mut app) = setup(Some(raw));
        assert!(app.locked.as_deref().unwrap().contains("Duplicate sandbox policy"));
        assert!(!try_click(&mut app, "Select all"));
        assert_eq!(fs::read_to_string(app.config_path).unwrap(), raw);
    }

    #[test]
    fn invalid_file_is_shown_and_never_overwritten() {
        let raw = r#"{"ATM10": {"online": true}}"#;
        let (_root, mut app) = setup(Some(raw));
        assert!(app.locked.as_deref().unwrap().contains("is invalid"));
        // No sealed or open claim while no instance can start.
        assert!(!try_click(&mut app, "Offline"));
        assert!(!try_click(&mut app, "Select all"));
        // A broken settings file blocks changes to Prism too.
        app.update(Message::Review(Origin::All));
        assert!(app.dialog.is_none());
        assert_eq!(fs::read_to_string(&app.config_path).unwrap(), raw);

        // Reset asks first, and the confirm starts on Cancel.
        click(&mut app, "Reset settings file…");
        assert!(matches!(app.dialog, Some(Dialog::Reset)));
        press(&mut app, Key::Named(Named::Enter), Modifiers::empty());
        assert!(app.dialog.is_none() && app.locked.is_some());
        click(&mut app, "Reset settings file…");
        click(&mut app, "Reset settings file");
        let dir = app.config_path.parent().unwrap().to_owned();
        let backups = || {
            let mut names: Vec<_> = fs::read_dir(&dir)
                .unwrap()
                .flatten()
                .map(|entry| entry.file_name().into_string().unwrap())
                .filter(|name| name.starts_with("instances.json.broken-"))
                .collect();
            names.sort();
            names
        };
        assert_eq!(backups().len(), 1);
        assert_eq!(fs::read_to_string(dir.join(&backups()[0])).unwrap(), raw);
        app.update(Message::Toggle("ATM10".into(), 1));
        save_review(&mut app);
        assert_eq!(saved(&app), serde_json::json!({"ATM10": {"keep_saves": true, "online": false, "audio": true}}));
    }

    #[test]
    fn a_narrow_window_edits_in_place_and_warns_before_quitting() {
        let (_root, mut app) = setup(Some(SEALED));
        let narrow = |app: &mut App, label: &str| {
            let mut ui = iced_test::Simulator::with_size(settings(), (480.0, 1000.0), app.view());
            let found = ui.click(label).is_ok();
            for message in ui.into_messages() {
                app.update(message);
            }
            found
        };
        assert!(narrow(&mut app, "Offline"));
        app.update(Message::CloseRequested);
        assert!(matches!(app.dialog, Some(Dialog::Quit)));
        press(&mut app, Key::Named(Named::Enter), Modifiers::empty());
        assert!(!app.exiting && !app.draft.is_empty());
        assert!(narrow(&mut app, "Review access…"));
        assert!(narrow(&mut app, "Save changes"));
        assert!(app.settings("ATM10").base.online);
        app.update(Message::CloseRequested);
        assert!(app.exiting);
    }

    #[test]
    fn a_failed_save_keeps_the_proposal_for_retry() {
        let (_root, mut app) = setup(None);
        let path = std::mem::replace(&mut app.config_path, PathBuf::from("/proc/prism-sandbox/instances.json"));

        app.update(Message::Toggle("ATM10".into(), 1));
        save_review(&mut app);
        assert_eq!(app.settings("ATM10"), STANDARD.into());
        assert!(app.save_error.is_some());
        assert!(!path.exists());

        app.config_path = path;
        click(&mut app, "Try again");
        assert!(app.save_error.is_none());
        assert_eq!(saved(&app), serde_json::json!({"ATM10": {"keep_saves": true, "online": false, "audio": true}}));
    }

    #[test]
    fn an_outside_edit_is_reloaded_instead_of_overwritten() {
        let (_root, mut app) = setup(Some(SEALED));
        let outside = r#"{"ATM10": {"keep_saves": true, "online": false, "audio": false}}"#;
        click(&mut app, "Offline");
        fs::write(&app.config_path, outside).unwrap();
        save_review(&mut app);
        assert_eq!(fs::read_to_string(&app.config_path).unwrap(), outside);
        assert_eq!(app.settings("ATM10").base, Options::new(true, false, false));
        assert!(app.notice.is_some());

        // The next change starts from what the file says now.
        click(&mut app, "Offline");
        save_review(&mut app);
        assert_eq!(saved(&app), serde_json::json!({"ATM10": {"keep_saves": true, "online": true, "audio": false}}));

        // Focus also picks up outside edits.
        fs::write(&app.config_path, "{}").unwrap();
        app.update(Message::Refresh);
        assert_eq!(app.settings("ATM10"), STANDARD.into());
    }

    #[test]
    fn an_instance_without_the_sandbox_has_no_switches() {
        let (root, mut app) = setup(None);
        let cfg = root.path().join(".local/share/PrismLauncher/instances/ATM10/instance.cfg");
        fs::write(&cfg, "[General]\nname=All the Mods 10\nOverrideCommands=true\nWrapperCommand=mangohud\n").unwrap();
        app.update(Message::Refresh);
        assert!(!try_click(&mut app, "Offline"));
        click(&mut app, "All the Mods 10");
        assert!(try_click(&mut app, "After sandboxing"));
        assert!(app.draft.is_empty());
        assert!(!try_click(&mut app, "Locked down"));
        assert!(fs::metadata(&app.config_path).is_err());
    }

    fn prism_file(root: &tempfile::TempDir, file: &str) -> PathBuf {
        root.path().join(".local/share/PrismLauncher").join(file)
    }

    fn read(root: &tempfile::TempDir, file: &str) -> String {
        fs::read_to_string(prism_file(root, file)).unwrap()
    }

    #[test]
    fn moving_flags_into_the_app_keeps_what_they_granted() {
        let (root, mut app) = setup(Some(r#"{"ATM10": {"keep_saves": false, "online": false, "audio": true}}"#));
        let wrapper = root.path().join(".local/bin/prism-sandbox");
        let own = |flags: &str| {
            format!(
                "[General]\nname=All the Mods 10\nOverrideCommands=true\nWrapperCommand={}{flags}\n",
                wrapper.display()
            )
        };
        fs::write(prism_file(&root, "instances/ATM10/instance.cfg"), own(" --keep-saves")).unwrap();
        app.update(Message::Refresh);

        click(&mut app, "All the Mods 10");
        click(&mut app, "Move into the app…");
        // The script is missing, so it comes along.
        assert!(matches!(&app.dialog, Some(Dialog::Review { plan, .. }) if plan.changes.len() == 2));
        click(&mut app, "Move flags");

        assert!(matches!(&app.dialog, Some(Dialog::Result { error: None })));
        assert_eq!(app.last.as_ref().unwrap().failed(), 0);
        assert_eq!(read(&root, "instances/ATM10/instance.cfg"), own(""));
        assert_eq!(saved(&app), serde_json::json!({"ATM10": {"keep_saves": true, "online": false, "audio": true}}));
        assert!(app.plan.changes.is_empty());
    }

    #[test]
    fn sandboxing_one_instance_leaves_the_others_alone_and_undo_puts_it_back() {
        let (root, mut app) = setup(None);
        let global = "[General]\nWrapperCommand=mangohud\nPreLaunchCommand=echo hi\n";
        let before = "[General]\nname=All the Mods 10\n";
        fs::write(prism_file(&root, "prismlauncher.cfg"), global).unwrap();
        fs::create_dir(prism_file(&root, "instances/other")).unwrap();
        fs::write(prism_file(&root, "instances/other/instance.cfg"), "[General]\nname=Other\n").unwrap();
        app.update(Message::Refresh);

        click(&mut app, "Protect…");
        // Only this pack and the script it needs: nothing about other packs or the default command.
        assert!(try_click(&mut app, "Protect All the Mods 10?"));
        let Some(Dialog::Review { plan, .. }) = &app.dialog else { panic!("a review") };
        let ids: Vec<_> = plan.changes.iter().map(|change| change.id.clone()).collect();
        assert_eq!(ids, [ChangeId::Script, ChangeId::Adopt("ATM10".into())]);
        click(&mut app, "Protect");

        let wrapper = root.path().join(".local/bin/prism-sandbox");
        assert_eq!(
            read(&root, "instances/ATM10/instance.cfg"),
            format!("{before}OverrideCommands=true\nWrapperCommand={}\nPreLaunchCommand=echo hi\n", wrapper.display())
        );
        assert_eq!(read(&root, "prismlauncher.cfg"), global);
        assert_eq!(read(&root, "instances/other/instance.cfg"), "[General]\nname=Other\n");

        click(&mut app, "Undo");
        assert!(app.last.as_ref().unwrap().undone);
        assert_eq!(read(&root, "instances/ATM10/instance.cfg"), before);
    }

    #[test]
    fn while_prism_runs_review_and_permissions_work_but_confirmation_cannot_write() {
        let (root, mut app) = setup(Some(SEALED));
        fs::write(prism_file(&root, "prismlauncher.cfg"), "[General]\n").unwrap();
        fs::create_dir_all(root.path().join("proc/42")).unwrap();
        fs::write(root.path().join("proc/42/comm"), "prismlauncher\n").unwrap();
        app.update(Message::Refresh);

        click(&mut app, "Protect…");
        assert!(matches!(app.dialog, Some(Dialog::Review { .. })));
        click(&mut app, "Protect");
        assert!(app.last.is_none());
        app.update(Message::Confirm);
        assert!(matches!(app.dialog, Some(Dialog::Review { error: Some(_), .. })));
        assert_eq!(read(&root, "instances/ATM10/instance.cfg"), "[General]\nname=All the Mods 10\n");
        click(&mut app, "Cancel");

        fs::write(
            prism_file(&root, "prismlauncher.cfg"),
            format!("[General]\nWrapperCommand={}\n", root.path().join(".local/bin/prism-sandbox").display()),
        )
        .unwrap();
        app.update(Message::Refresh);
        click(&mut app, "Offline");
        save_review(&mut app);
        assert_eq!(saved(&app), serde_json::json!({"ATM10": {"keep_saves": false, "online": true, "audio": false}}));
    }

    fn press(app: &mut App, key: Key, modifiers: Modifiers) {
        // Laying out the view lists what can take focus.
        drop(simulator(app.view()));
        app.update(Message::Key(key, modifiers, false));
    }

    fn tab_to(app: &mut App, target: &Message) {
        for _ in 0..30 {
            if app.focus.as_ref() == Some(target) {
                return;
            }
            press(app, Key::Named(Named::Tab), Modifiers::empty());
        }
        panic!("Tab never reached {target:?}");
    }

    #[test]
    fn the_keyboard_reaches_every_control_and_dialogs_close_with_esc() {
        let (root, mut app) = setup(None);
        fs::write(prism_file(&root, "prismlauncher.cfg"), "[General]\n").unwrap();
        fs::create_dir(prism_file(&root, "instances/beta")).unwrap();
        fs::write(prism_file(&root, "instances/beta/instance.cfg"), "[General]\nname=Beta\n").unwrap();
        app.update(Message::Refresh);

        tab_to(&mut app, &Message::FocusSearch);
        press(&mut app, Key::Named(Named::Tab), Modifiers::SHIFT);
        press(&mut app, Key::Named(Named::Tab), Modifiers::empty());
        assert_eq!(app.focus, Some(Message::FocusSearch));
        app.update(Message::Search("zzz".into()));
        press(&mut app, Key::Named(Named::Escape), Modifiers::empty());
        assert_eq!((app.search.as_str(), &app.focus), ("", &None));
        press(&mut app, Key::Character("f".into()), Modifiers::CTRL);
        assert_eq!(app.focus, Some(Message::FocusSearch));

        tab_to(&mut app, &Message::Inspect("ATM10".into()));
        press(&mut app, Key::Named(Named::ArrowDown), Modifiers::empty());
        assert_eq!(app.focus, Some(Message::Inspect("beta".into())));
        app.update(Message::Key(Key::Named(Named::Space), Modifiers::empty(), true));
        assert!(app.dialog.is_none());

        // Enter opens the review; with nothing focused in it, Enter runs the primary button.
        let review = Message::Review(Origin::Exposed);
        tab_to(&mut app, &review);
        press(&mut app, Key::Named(Named::Enter), Modifiers::empty());
        assert!(matches!(app.dialog, Some(Dialog::Review { .. })));
        assert_eq!(app.focus, None);
        press(&mut app, Key::Named(Named::Enter), Modifiers::empty());
        assert!(matches!(app.dialog, Some(Dialog::Result { .. })));
        assert_eq!(app.last.as_ref().unwrap().changed(), 2);
        assert_eq!(app.focus, Some(Message::CloseDialog));
        // Esc closes it and gives focus back to the button that opened it.
        press(&mut app, Key::Named(Named::Escape), Modifiers::empty());
        assert!(app.dialog.is_none());
        assert_eq!(app.focus, Some(review));
    }

    #[test]
    fn zoom_buttons_and_shortcuts_share_the_same_scale() {
        let (_root, mut app) = setup(None);
        click(&mut app, "+");
        assert_eq!(app.zoom, 11);
        click(&mut app, "110%");
        click(&mut app, "−");
        assert_eq!(app.zoom, 9);
        for (key, expected) in [("=", 10), ("+", 11), ("-", 10), ("-", 9), ("0", 10)] {
            press(&mut app, Key::Character(key.into()), Modifiers::CTRL);
            assert_eq!(app.zoom, expected);
        }
    }

    #[test]
    fn a_changed_launch_command_invalidates_an_open_access_review() {
        let (root, mut app) = setup(Some(SEALED));
        click(&mut app, "Offline");
        click(&mut app, "Review access…");
        fs::write(prism_file(&root, "instances/ATM10/instance.cfg"), "OverrideCommands=true\n").unwrap();
        click(&mut app, "Save changes");
        assert!(app.dialog.is_none() && app.draft.is_empty());
        assert_eq!(fs::read_to_string(&app.config_path).unwrap(), SEALED);
        assert_eq!(app.prism.exposed(), 1);
    }

    #[test]
    fn unreadable_is_not_an_exposure_or_an_empty_review() {
        let (root, mut app) = setup(None);
        let launcher = prism_file(&root, "instances");
        fs::create_dir_all(launcher.join("broken/instance.cfg")).unwrap();
        fs::write(launcher.join("instgroups.json"), "{}").unwrap();
        for pack in ["B", "C", "D"] {
            fs::create_dir(launcher.join(pack)).unwrap();
            fs::write(launcher.join(pack).join("instance.cfg"), "[General]\n").unwrap();
        }
        click(&mut app, "Install the sandbox…");
        click(&mut app, "Install script");
        click(&mut app, "Done");
        assert_eq!(app.prism.instances.len(), 5);
        assert_eq!(app.prism.exposed(), 0);
        assert!(try_click(&mut app, "Can't verify sandboxing"));
        assert!(!try_click(&mut app, "All 5 sandboxed"));
        for origin in [Origin::All, Origin::Exposed, Origin::Default, Origin::Flags(None), Origin::Script] {
            app.update(Message::Review(origin));
            assert!(app.dialog.is_none());
        }

        fs::write(launcher.join("B/instance.cfg"), "OverrideCommands=true\nWrapperCommand=\n").unwrap();
        app.update(Message::Refresh);
        assert_eq!(app.prism.exposed(), 1);
        click(&mut app, "Protect 1 pack…");
        click(&mut app, "Protect");
        assert_eq!(app.prism.exposed(), 0);
        assert!(launcher.join("broken/instance.cfg").is_dir());
    }

    #[test]
    fn disable_is_explicit_local_reversible_and_keeps_hooks_and_permissions() {
        let (root, mut app) = setup(Some(SEALED));
        let global = format!("{}PreLaunchCommand=echo hi\n", read(&root, "prismlauncher.cfg"));
        let file = "instances/ATM10/instance.cfg";
        let before = "[General]\nname=All the Mods 10\nPostExitCommand=dormant\n";
        fs::write(prism_file(&root, file), before).unwrap();
        fs::write(prism_file(&root, "prismlauncher.cfg"), &global).unwrap();
        fs::create_dir(prism_file(&root, "instances/B")).unwrap();
        fs::write(prism_file(&root, "instances/B/instance.cfg"), "[General]\n").unwrap();
        app.update(Message::Refresh);
        click(&mut app, "Offline");
        save_review(&mut app);
        click(&mut app, "All the Mods 10");
        click(&mut app, SHIELD_ON);
        press(&mut app, Key::Named(Named::Enter), Modifiers::empty());
        assert!(app.dialog.is_none());
        assert_eq!(read(&root, file), before);

        app.update(Message::Inspect("ATM10".into()));
        click(&mut app, SHIELD_ON);
        click(&mut app, "Turn off the sandbox");
        assert_eq!(
            read(&root, file),
            "[General]\nname=All the Mods 10\nOverrideCommands=true\nWrapperCommand=\nPreLaunchCommand=echo hi\n"
        );
        assert_eq!(read(&root, "prismlauncher.cfg"), global);
        assert_eq!(read(&root, "instances/B/instance.cfg"), "[General]\n");
        assert!(!app.prism.wrapper.exists());
        assert_eq!(app.prism.exposed(), 1);
        click(&mut app, "Undo");
        assert_eq!(read(&root, file), before);
        click(&mut app, "Done");

        let own = format!(
            "OverrideCommands=true\nWrapperCommand={} --audio\nPostExitCommand=echo bye\n",
            app.prism.wrapper.display()
        );
        fs::write(prism_file(&root, file), &own).unwrap();
        app.update(Message::Refresh);
        app.update(Message::Inspect("ATM10".into()));
        click(&mut app, SHIELD_ON);
        click(&mut app, "Turn off the sandbox");
        assert_eq!(read(&root, file), "OverrideCommands=true\nWrapperCommand=\nPostExitCommand=echo bye\n");
        click(&mut app, "Done");
        // The struck-through shield turns it back on.
        click(&mut app, "\u{e15a}");
        click(&mut app, "Protect");
        let pack = app.instance("ATM10").unwrap();
        assert_eq!(pack.guard, prism::Guard::Own);
        assert_eq!(app.granted(pack).base, Options::new(false, true, true));
        assert_eq!(read(&root, "prismlauncher.cfg"), global);
    }

    #[test]
    fn disabling_stops_if_prism_changes_the_command_during_review() {
        let (root, mut app) = setup(None);
        app.update(Message::Inspect("ATM10".into()));
        click(&mut app, SHIELD_ON);
        fs::write(prism_file(&root, "prismlauncher.cfg"), "[General]\nWrapperCommand=other\n").unwrap();
        click(&mut app, "Turn off the sandbox");
        assert!(app.last.is_none());
        assert_eq!(read(&root, "instances/ATM10/instance.cfg"), "[General]\nname=All the Mods 10\n");
    }

    #[test]
    fn a_selection_turns_the_sandbox_off_and_on_together() {
        let (root, mut app) = setup(None);
        for name in ["B", "C"] {
            fs::create_dir(prism_file(&root, &format!("instances/{name}"))).unwrap();
            fs::write(prism_file(&root, &format!("instances/{name}/instance.cfg")), "[General]\n").unwrap();
        }
        let global = read(&root, "prismlauncher.cfg");
        app.update(Message::Refresh);
        click(&mut app, "Select all");
        click(&mut app, "Edit 3…");
        click(&mut app, "Turn off for 3…");
        assert_eq!(app.focus, Some(Message::CloseDialog));
        click(&mut app, "Turn off the sandbox");
        assert_eq!((app.last.as_ref().unwrap().changed(), app.prism.exposed()), (3, 3));
        click(&mut app, "Done");

        app.update(Message::Mark("ATM10".into()));
        app.update(Message::Mark("B".into()));
        click(&mut app, "Edit 2…");
        // Nothing to turn off, and no access to set without a sandbox.
        click(&mut app, "Turn off for 0…");
        assert!(matches!(app.dialog, Some(Dialog::Batch)));
        assert!(!try_click(&mut app, "Muted"));
        click(&mut app, "Turn on for 2…");
        click(&mut app, "Protect");
        assert_eq!(app.prism.exposed(), 1);
        assert!(matches!(app.instance("C").unwrap().guard, Guard::Exposed(_)));
        assert_eq!(read(&root, "prismlauncher.cfg"), global);
    }

    #[test]
    fn updating_an_older_script_never_opens_a_pack_that_had_no_access() {
        let (root, _) = setup(None);
        let wrapper = root.path().join(".local/bin/prism-sandbox");
        fs::create_dir_all(wrapper.parent().unwrap()).unwrap();
        fs::write(&wrapper, "#!/bin/sh\n").unwrap();
        fs::create_dir(prism_file(&root, "instances/B")).unwrap();
        fs::write(prism_file(&root, "instances/B/instance.cfg"), "OverrideCommands=true\n").unwrap();
        let mut app = App::new(root.path(), root.path());
        app.proc = root.path().join("proc");
        // What the installed script really does, and what protecting would give.
        assert_eq!(app.settings("ATM10"), Policy::default());
        assert_eq!(app.settings("B"), STANDARD.into());

        // Shown on a pack's page too.
        click(&mut app, "All the Mods 10");
        click(&mut app, "Update the sandbox…");
        click(&mut app, "Update script");
        assert_eq!(app.prism.installed, prism::Installed::Current);
        assert_eq!(app.prism.fallback, STANDARD);
        assert_eq!(app.settings("ATM10"), Policy::default());
        assert_eq!(app.settings("B"), STANDARD.into());
        assert_eq!(app.prism.exposed(), 1);
        click(&mut app, "Done");
        assert!(!try_click(&mut app, "Update the sandbox…"));
    }

    #[test]
    fn downloads_switch_between_none_read_only_and_writable() {
        let (root, mut app) = setup(None);
        click(&mut app, "All the Mods 10");
        click(&mut app, "Shared paths");
        click(&mut app, "Read only");
        assert!(app.page_error.is_some() && app.draft.is_empty());
        let path = root.path().join("Downloads");
        fs::create_dir(&path).unwrap();
        let path = path.display().to_string();
        for (label, writable) in [("Read only", false), ("Read/write", true)] {
            click(&mut app, label);
            save_review(&mut app);
            assert_eq!(app.settings("ATM10").mounts, vec![Mount { path: path.clone(), writable }]);
            assert!(try_click(&mut app, "No other paths shared."));
        }
        click(&mut app, "None");
        save_review(&mut app);
        assert_eq!(app.settings("ATM10"), STANDARD.into());
    }

    #[test]
    fn reset_does_not_move_a_file_fixed_during_confirmation() {
        let (_root, mut app) = setup(Some("broken"));
        click(&mut app, "Reset settings file…");
        fs::write(&app.config_path, "{}").unwrap();
        click(&mut app, "Reset settings file");
        assert_eq!(saved(&app), serde_json::json!({}));
        assert!(app.locked.is_none());
    }

    #[test]
    fn a_second_reset_keeps_the_first_backup() {
        let (_root, mut app) = setup(Some("broken"));
        app.update(Message::Reset);
        fs::write(&app.config_path, [0xff]).unwrap();
        app.update(Message::Refresh);
        app.update(Message::Reset);
        let dir = app.config_path.parent().unwrap();
        let kept: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().starts_with("instances.json.broken-"))
            .map(|entry| fs::read(entry.path()).unwrap())
            .collect();
        assert!(kept.iter().any(|raw| raw == b"broken"));
        assert!(kept.iter().any(|raw| raw == &[0xff]));
        assert_eq!(timestamp(1_766_246_400 + 3_723), "20251220-170203");
    }

    #[test]
    fn search_keeps_natural_order_and_never_selects_hidden_packs() {
        let (root, _) = setup(None);
        for (folder, name) in [("b", "Pack 10"), ("c", "Pack 2")] {
            fs::create_dir(prism_file(&root, &format!("instances/{folder}"))).unwrap();
            let cfg = format!("[General]\nname={name}\nOverrideCommands=true\nWrapperCommand=mangohud\n");
            fs::write(prism_file(&root, &format!("instances/{folder}/instance.cfg")), cfg).unwrap();
        }
        let mut app = App::new(root.path(), root.path());
        let names: Vec<_> = app.prism.instances.iter().map(|instance| instance.name.as_str()).collect();
        assert_eq!(names, ["All the Mods 10", "Pack 2", "Pack 10"]);
        click(&mut app, "Select all");
        assert_eq!(app.marked.len(), 3);
        app.update(Message::Search("all the".into()));
        assert!(app.marked.is_empty());
        click(&mut app, "Select all");
        assert_eq!(app.marked, BTreeSet::from(["ATM10".to_owned()]));
        app.update(Message::Search("nothing like this".into()));
        assert!(app.visible().is_empty());
        assert!(!try_click(&mut app, "Offline"));
        assert!(try_click(&mut app, "Clear search and filter"));
        assert_eq!(app.search, "");
    }

    #[test]
    fn online_filter_uses_effective_access_and_keeps_the_edited_pack_in_view() {
        let (root, mut app) = setup(None);
        for (folder, command) in
            [("private", "mangohud".into()), ("server", format!("{} --online", app.prism.wrapper.display()))]
        {
            fs::create_dir(prism_file(&root, &format!("instances/{folder}"))).unwrap();
            fs::write(
                prism_file(&root, &format!("instances/{folder}/instance.cfg")),
                format!("OverrideCommands=true\nWrapperCommand={command}\n"),
            )
            .unwrap();
        }
        fs::create_dir_all(app.config_path.parent().unwrap()).unwrap();
        let config = r#"{"private":{"online":true,"audio":false,"keep_saves":false},
                         "server":{"online":false,"audio":false,"keep_saves":false},
                         "ATM10":{"online":false,"audio":false,"keep_saves":false}}"#;
        fs::write(&app.config_path, config).unwrap();
        app.update(Message::Refresh);
        click(&mut app, "Online");
        assert_eq!(app.visible().iter().map(|i| i.folder.as_str()).collect::<Vec<_>>(), ["server"]);
        click(&mut app, "server");
        click(&mut app, "Profiles");
        click(&mut app, "Locked down");
        assert!(app.draft.is_empty());
        click(&mut app, "Multiplayer");
        save_review(&mut app);
        assert!(!app.settings("server").base.online);
        assert!(app.granted(app.instance("server").unwrap()).base.online);
        click(&mut app, "Back");
        click(&mut app, "All packs");
        click(&mut app, "Offline");
        save_review(&mut app);
        click(&mut app, "Online");
        app.update(Message::Toggle("ATM10".into(), 1));
        assert_eq!(app.visible().len(), 2);
        save_review(&mut app);
        assert_eq!(app.visible().len(), 1);
        press(&mut app, Key::Character("z".into()), Modifiers::CTRL);
        assert!(app.settings("ATM10").base.online);
    }

    #[test]
    fn unused_entries_are_counted_and_removed_after_a_confirm() {
        let config = r#"{"ATM10": {"keep_saves": true, "online": false, "audio": false},
                         "gone": {"keep_saves": true, "online": true, "audio": true}}"#;
        let (_root, mut app) = setup(Some(config));
        assert_eq!(app.unused(), ["gone"]);
        click(&mut app, "All the Mods 10");
        click(&mut app, "Remove unused entries…");
        assert!(matches!(app.dialog, Some(Dialog::RemoveUnused)));
        assert_eq!(app.focus, Some(Message::CloseDialog));
        click(&mut app, "Remove unused entries");
        assert_eq!(saved(&app), serde_json::json!({"ATM10": {"keep_saves": true, "online": false, "audio": false}}));
    }

    #[test]
    fn batch_edits_preserve_other_permissions_and_undo_as_a_unit() {
        let config = r#"{"ATM10":{"keep_saves":true,"online":true,"audio":true},"other":{"keep_saves":false,"online":true,"audio":true}}"#;
        let (root, mut app) = setup(Some(config));
        fs::create_dir(prism_file(&root, "instances/other")).unwrap();
        fs::write(prism_file(&root, "instances/other/instance.cfg"), "[General]\n").unwrap();
        app.update(Message::Refresh);
        click(&mut app, "Mic access");
        click(&mut app, "Select all");
        click(&mut app, "Edit 2…");
        click(&mut app, "Muted");
        assert_eq!(fs::read_to_string(&app.config_path).unwrap(), config);
        app.update(Message::Search("other".into()));
        assert_eq!(app.visible().len(), 1);
        click(&mut app, "Show edits");
        assert_eq!(app.visible().len(), 2);
        save_review(&mut app);
        assert_eq!(app.settings("ATM10").base, Options::new(true, true, false));
        assert_eq!(app.settings("other").base, Options::new(false, true, false));
        click(&mut app, "Undo");
        assert_eq!(saved(&app), serde_json::from_str::<serde_json::Value>(config).unwrap());
        assert!(app.undo_access.is_empty());
    }
}
