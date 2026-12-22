# User guide

## Settings app

Close Prism Launcher, open the app and press **Protect … packs…** (or **Set up
the sandbox…** if you have no packs yet). The review lists two changes: install
the sandbox script at `~/.local/bin/prism-sandbox`, and set it as Prism's
default command. Nothing is written until you press **Protect**. That is the
whole setup.

![Compare access and change sandboxing from the board](settings-app.png)

Compare worlds, network and sound access across packs. Click a state to
propose a change, or click a pack name for details. Search by name, folder,
Minecraft version or loader. Filters show saved access until you save again.
Tick a pack, then **Shift-click** another checkbox or name to select the
visible range. Click **On** to review turning sandboxing off for just that
pack, or **Protect…** to turn it back on. To do it for many packs, select them,
choose **Edit…**, then **Turn off for …** or **Turn on for …**.

**To revoke microphone access across packs:**

1. Choose **Mic access**, then **Select all** or tick just the packs you want.
2. Choose **Edit…** and **Muted**. This also turns off game sound. World
   and network access stay as they were.
3. Choose **Review access…** (**Ctrl+S**). Check the changes, including
   any hidden by filters, then **Save changes**. They apply next launch.
   **Undo** or **Ctrl+Z** restores the last saved batch.

![Reviewing permission changes for multiple packs](settings-app-access.png)

Changes stay unsaved until you confirm. Click a changed cell again to
reverse it, or **Discard** to drop the whole draft. Changing the search or
filter clears the selection, not the draft. If another app changes the
settings or pack list, Prism Sandbox reloads and clears stale edits.

For a play profile, open a pack's **Profiles** or edit a selection. **Locked down**
starts offline, silent and with temporary worlds. Game and mod settings
still persist. **Singleplayer** keeps worlds and enables sound and microphone
access. **Multiplayer** also allows network access, including local services,
and is what packs get by default.
Switching off **Keep worlds** doesn’t delete existing worlds. They’re hidden
until you turn it back on.

Open a pack to tune its **Access**. Under **Profiles**, name and save the
current choices, including shared paths, danger zone exceptions and pending
changes. The page lists what a profile holds. Click a saved profile to propose
it for one pack or a selection. Reuse a name to replace a profile, or
choose **Delete…** to remove it. Neither changes existing packs.
**Locked down** clears all optional grants.

- **Shared paths** lists common folders that some mods need. Set **Downloads**
  to **None** (the default), **Read only** or **Read/write**. Below it, you can
  mount any other host file or folder at the same absolute path in Bubblewrap.
  Prefer read-only; writable means mods can change or delete files. Use existing, non-overlapping paths without symlinks, outside
  system directories and the Prism tree. Missing mounts stop the launch.
- **Danger zone** lets you expose keys, browser data, devices, other packs,
  desktop services and more, or relax namespace, preflight and syscall
  restrictions. All are off by default. Broad grants include narrower ones:
  sharing home exposes SSH keys even if the SSH switch is off. Some grants
  can effectively defeat isolation. Review the consequences before saving.
- **Install SandboxCheck** immediately adds or removes `minecraft/mods/sandboxcheck.jar`
  with Prism closed (Minecraft 1.21.1, NeoForge 21.1.x). It halts the JVM
  on predefined exposure signals, including some intentional exceptions.
  It is optional, does not protect the host and cannot prove isolation.
  If the JAR in a pack doesn't match this release, the page offers **Update
  SandboxCheck** and **Remove**. Nothing else touches an unknown JAR. Remove it
  before launching without the sandbox.

A lock means Prism’s launch command grants that permission. Open the pack
and choose **Move into the app…** to review moving it to the settings file.
Save or discard pending edits before changing Prism.

The app reads Prism's own files to tell which instance runs the sandbox. An
instance that doesn't shows what mods can reach now and previews the
permissions it would have after **Protect…**.
To turn it off for just one instance, click its name, then the green shield at
the right of the header, and confirm. The shield turns red with a line through
it; click it again to turn the sandbox back on. Mods in that instance will have
your full access at the next launch. The app keeps its permissions for when you
turn sandboxing back on. The list still counts it as not sandboxed.

If the app can't read an instance's settings, it shows which file to check
instead of offering an empty review. For changes it can make, the review
shows the file, the old and new value and what stops running:

![The review for protecting one pack](settings-app-review.png)

- A review covers only what its button names. **Protect…** changes just that
  pack, plus the script if it is missing. **Protect … packs…** on the banner
  covers every pack without the sandbox.
- An instance on Prism's default command can be sandboxed alone: the app turns
  "override commands" on for it and copies Prism's global pre-launch and
  post-exit commands into it, because Prism skips those for an instance with
  its own commands.
- Flags in an old wrapper command, such as `--keep-saves`, move into the app's
  settings first, so nothing that was open closes by surprise.
- A command that ran another tool, such as `mangohud` or `gamemoderun`, is
  replaced, so that tool no longer runs for that instance. The review says so
  before you confirm.
- The app only changes `WrapperCommand` (plus the three lines above for an
  instance given its own command). The first time it changes a file, it leaves
  a copy beside it ending in `.prism-sandbox.bak`.
- You can review changes while Prism runs. Close Prism before confirming or
  undoing them: it rewrites its files on exit. Permissions stay editable.

The result lists what changed and offers **Undo**, which puts back the exact
previous lines. **Prism history** reopens the latest result until
the app quits:

![The result of the change, with Undo](settings-app-result.png)

Whenever it opens or gets focus, the app checks the installed script against its
own copy. If they differ, every page offers **Update the sandbox…**, which
replaces only the script. The check is the app's: launching a game from Prism
doesn't repeat it.

With the Arch or AUR package, `~/.local/bin/prism-sandbox` is a link to the
script in the package, so package updates include it. Up to v0.6.0 the app
installed a copy; **Update the sandbox…** replaces it with the link. If the app
was open during a package update, restart it. An app built with `cargo install`
has no package to link to, so it installs a copy and offers the button after
each app update.

Up to v0.5.0, a pack without saved choices had temporary worlds, no network and
no sound. When the app updates such a script, it first saves that access for the
packs already in the sandbox, so none of them opens up. Choose **Multiplayer**
to give them the new default. If you install the script by hand, this doesn't
happen: packs without an entry get the new default.

**About** links to the matching release and puts a check beside each file whose
SHA-256 matches. The app compares its executable and bundled mod against the
packaged manifest, the sandbox script against its own copy, and the installed
JAR when you open an instance. For the script and the JAR, a warning offers a
button to update it. A mismatch may mean a different version or tampering. If
you didn't expect it, [verify the release](../README.md#install) independently:
replacing the local manifest as well as the files can fool local checks.

Every action works from the keyboard: Tab and Shift+Tab move, Enter and Space
press, the arrow keys move through the list, Ctrl+F searches and Esc closes a
dialog or clears the search. Use **Ctrl++** or **Ctrl+-** to zoom and
**Ctrl+0** to reset. Zoom lasts until you quit. The window works down to
480×480; in narrow windows the controls move below each pack’s name.

Your choices are saved to `~/.config/prism-sandbox/instances.json` (or
`$XDG_CONFIG_HOME/prism-sandbox/`), keyed by the instance's folder name. The
wrapper reads that file on every launch. Renaming an instance's folder resets
it to the default access; the instance's page then offers to remove the entry
left for the old name. If the file has anything the wrapper does not expect, sandboxed
games do not start. The app shows the problem and does not change the file until
you fix it by hand or reset it (it asks first and keeps the broken file
beside the new one):

![The settings app refusing to edit a broken settings file](settings-app-invalid.png)

## Headless use

Run `prism-sandbox-gui --json --help` for commands, keys and grant risks.
Use **folder IDs**, not display names. Each response is one JSON object
with `ok`; errors exit nonzero. Inspect `blocked`, `guard`, `installed` and
any warnings in diagnostics. No display or game process is needed.

```sh
app=prism-sandbox-gui
$app --json list
$app --json diagnose ATM10
$app --json verify ATM10
$app --json plan enable ATM10
$app --json plan set ATM10 audio=false 'allow=[]' 'mounts=[{"path":"/tmp/resource-packs","writable":false}]'
$app --json plan profile create Quiet keep_saves=true
$app --json --apply profile create Quiet keep_saves=true
$app --json plan profile apply Quiet ATM10
$app --json --apply profile apply Quiet ATM10
$app --json plan check ATM10 on
```

`plan` previews without writing; replace it with `--apply` to write.
`set` replaces only the supplied fields; arrays replace the whole list.
`setup` reviews library-wide command repairs; `enable` and `disable` target
one pack. `verify` checks hashes, not a running sandbox. For an isolated
test, point `HOME` and `XDG_CONFIG_HOME` at a disposable Prism tree.

## By hand

Without the app, install the wrapper yourself:

```sh
install -m 755 prism-sandbox ~/.local/bin/prism-sandbox
```

In Prism, open Settings > Custom Commands and set the wrapper command, for example:

```text
/home/you/.local/bin/prism-sandbox
```

Per-instance settings can override it. An instance without an entry in
`~/.config/prism-sandbox/instances.json` keeps its worlds and has network and
sound. To restrict one, add an entry under its folder name:

```json
{"ATM10": {"keep_saves": true, "online": false, "audio": false}}
```

The flags `--keep-saves`, `--online` and `--audio` after the command force that
access on, whatever the entry says. They can't take access away.

## Display and mouse

The game's Xwayland server has no window manager. Under Hyprland the wrapper
sizes its screen to the monitor that has focus when the game starts. Under
other compositors Xwayland keeps its default 640x480 screen and stretches it
over the monitor. Moving the game to another monitor after launch scales the
picture again.

Without a window manager the game window does not fill the screen by itself.
Turn on fullscreen in the game's video settings or with F11 once. It is saved
like the other game settings.

Add resource packs and shader packs through Prism's instance pages. The game
sees them, but files added from inside the game are discarded.

A small helper runs next to Xwayland. It gives each new game window the
keyboard focus, because the game captures the mouse only while its window has
focus, and it replaces X's default "X" cursor with an arrow. When the game hides
the cursor, the helper makes Xwayland lock the pointer in place, so it can't
drift to the screen edge or onto another monitor during play.

The first launch of a new NeoForge version needs a patched Minecraft jar in
Prism's `libraries/`, which the game sandbox mounts read-only. For Minecraft
26.1 and later the wrapper creates it before the game starts, in a separate
sandbox without network, mods, instance files or your access settings. If that
fails, the game does not start and Prism's log shows the installer's output.

Forge and older NeoForge installers have other steps, some of which need
downloads. The wrapper does not run them and prints a message instead. Create
an empty instance with the same Minecraft and loader versions, disable the
wrapper for it and launch it once. Then launch the real pack with the wrapper
on.

