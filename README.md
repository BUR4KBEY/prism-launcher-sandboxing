# prism-launcher-sandboxing

A Bubblewrap wrapper for Prism Launcher on Arch Linux. It limits what a malicious Java mod can do to the rest of the computer.

## What it protects

**Protect the computer from malicious mods, not the Minecraft instance.**
By default a sandboxed pack keeps its worlds and has network, sound and
microphone access, so most packs work at once. You can turn each off per pack.
Everything else is off until you allow it. The game runs in an empty root with
only the files it needs:

- Your home directory, SSH keys, browser profiles, other instances, `accounts.json` and `instance.cfg` do not exist inside the sandbox.
- `/usr`, Java, assets, libraries and natives are mounted read-only.
- Every write to the instance's `minecraft/` directory goes to a private folder in `/tmp` and disappears on exit, except settings. When the game exits, the wrapper copies these back to the instance:
  - `options.txt` (video, controls, sound, fullscreen, the chosen resource packs), plus OptiFine's `optionsof.txt` and `optionsshaders.txt`
  - `servers.dat`, the multiplayer server list
  - everything under `config/`: mod settings, including the chosen shader pack in `oculus.properties` or `iris.properties`
  - `shaderpacks/*.txt`, each shader pack's options

  It copies only plain files. It does not follow links on either side, so a mod cannot copy a host file into the instance or write through a link to one. Deleted settings are not deleted on the host. Code folders such as `mods/` and `kubejs/` never persist, because the first launch of a new version runs without the sandbox. If the game is killed instead of quit, that session's settings are lost. After the circuit breaker fires, nothing is copied back.
- Only this instance's `saves/` directory is writable. With **Temporary** worlds, saves are empty and disposable instead.
- The game shares the host network. With **Offline** there is no network at all.
- There is no D-Bus socket and the environment is cleared. A mod cannot reach your session bus or read your environment variables.
- The game cannot create further user namespaces.
- Only render GPU nodes are exposed, not the display card nodes.
- Landlock blocks connections to abstract Unix sockets outside the sandbox. This matters online because a shared network namespace also shares abstract sockets.
- The game gets its own Xwayland server. Only that server sees the Wayland socket, so the game cannot use compositor protocols such as screen capture. Xwayland runs in its own sandbox with a private `/tmp` and cannot touch the desktop's X11 sockets.

## Circuit breaker

These default protections work without the test mod. Danger zone exceptions
change what the preflight expects and can disable these checks entirely:

- **Self-check before every launch.** The wrapper first starts the exact game sandbox with a small Python check in place of Java. If your home folder, another instance, `/run/user`, an input device, a writable Java or library folder, a leaked environment variable, a shared namespace, or network or audio that is switched off is visible, or if saves, backups, `/tmp` or game writes are not disposable, Java never starts. Prism shows the list of problems. This catches a sandbox that comes up weaker than expected, for example after a Bubblewrap or kernel update or a change to the wrapper.
- **Kill on forbidden system calls.** The game runs under a seccomp filter. The kernel kills the whole game at once if it calls `ptrace`, `mount` or the newer mount calls, `pivot_root`, `bpf`, `userfaultfd`, `open_by_handle_at`, `pidfd_getfd`, kernel module or `kexec` loading, `reboot`, swap or port I/O calls, or any 32-bit or x32 system call. A game has no reason to make these. Prism then shows `SANDBOX CIRCUIT BREAKER`. Do not run that pack again until you know which mod did it.
- **Refused, not killed.** `perf_event_open`, `io_uring`, the kernel keyring and `process_vm_readv`/`writev` fail with "permission denied". Libraries probe these and fall back, for example spark's profiler in ATM10, and Docker blocks the same calls. `/spark profiler` should still work in its slower timer mode. [INFERENCE: not tested in game.]

The breaker cannot see a mod trying to read a file outside the sandbox: such files don't exist inside it, so the read simply fails like any missing file. With the test mod installed, any 🚨 result also stops the game at once.

## What it does not protect

- **The Minecraft session token.** Prism passes it to Java, so a mod can read it. Unless the pack is offline, a mod can also send it out. This is accepted, not fixed.
- **Worlds you keep, which is the default.** A mod can corrupt or delete that instance's saves. Back them up.
- **Game and mod settings.** A mod can rewrite the settings above, for example your key bindings, another mod's config or a server's address in the server list, and the change persists. That can break the instance but not reach the rest of the computer.
- **Your LAN and localhost, unless the pack is offline.** The game shares the host network namespace, so it can reach local services.
- **Your microphone, unless the pack is muted.** The PulseAudio socket allows recording as well as playback.
- **Prism itself.** The wrapper protects the game process only. A modpack archive can carry its own `instance.cfg`, so check an imported instance's custom commands before launching it. [INFERENCE: not tested with a malicious import.]
- **Resource exhaustion.** The wrapper sets no CPU, memory, process or disk quotas. Disposable storage can still consume memory.

## Requirements

Arch Linux x86-64, a Wayland session, a kernel with Landlock ABI 6 (Linux 6.12 or later), and these packages: `bubblewrap`, `xorg-xwayland`, `python`. Prism must use its managed Java under `~/.local/share/PrismLauncher/java`. The wrapper rejects any other layout.

The GPU setup is tested on an NVIDIA RTX 4070 Ti SUPER with the proprietary driver (`/sys/module/nvidia` is needed for EGL). Other GPUs are untested.

## Install

### Arch package

Every [release](https://github.com/BUR4KBEY/prism-launcher-sandboxing/releases)
has an Arch package with the settings app. It pulls in `bubblewrap`,
`xorg-xwayland` and `python` for the wrapper. The repository is private, so
download it with the GitHub CLI while logged in:

```sh
repo=BUR4KBEY/prism-launcher-sandboxing
tag=$(gh release view --repo "$repo" --json tagName --jq .tagName)
gh release download "$tag" --repo "$repo" --pattern 'prism-sandbox-*.pkg.tar.zst' --pattern 'SHA256SUMS*' --pattern sandboxcheck.jar
cosign verify-blob-attestation --type custom --bundle SHA256SUMS.sigstore.json \
  --certificate-identity "https://github.com/$repo/.github/workflows/release.yml@refs/tags/$tag" \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com SHA256SUMS &&
  grep -v '  prism-sandbox-gui$' SHA256SUMS | sha256sum --check &&
  sudo pacman -U "$(awk '/\.pkg\.tar\.zst$/ {print $2}' SHA256SUMS)"
```

Use a new empty download directory. Check that both the package and JAR
report `OK`. Releases through v0.4.0 lack attestations. **About** links to
the matching release and puts a check beside each file whose SHA-256 matches.
The app compares its executable and bundled mod against the packaged manifest,
the sandbox script against its own copy, and the installed JAR when you open an
instance. For the script and the JAR, a warning offers a button to update it. A
mismatch may mean a different version or tampering. If you didn't expect it,
verify the release independently: replacing the local manifest as well as the
files can fool local checks.

Or build the package from a clone of this repository with Java 21 and Gradle:

```sh
gradle -p sandbox-check-mod build
cd packaging/arch
makepkg -si
```

The package includes SandboxCheck but installs it in **no instances** by default.
The wrapper script is built into the app,
and the app installs it at `~/.local/bin/prism-sandbox`, so the wrapper
always matches the app's version.

Then open **Prism Sandbox** from your app menu, or run `prism-sandbox-gui`.
To remove it, run `sudo pacman -R prism-sandbox`. The wrapper the app
installed in `~/.local/bin` and Prism's wrapper command stay until you remove
them.

On another distribution, install [Rust](https://rustup.rs/) and run
`cargo install --path prism-sandbox-gui` instead.

### With the settings app

Close Prism Launcher, open the app and press **Protect … packs…** (or **Set up
the sandbox…** if you have no packs yet). The review lists two changes: install
the sandbox script at `~/.local/bin/prism-sandbox`, and set it as Prism's
default command. Nothing is written until you press **Protect**. That is the
whole setup.

![Compare access and change sandboxing from the board](docs/settings-app.png)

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

![Reviewing permission changes for multiple packs](docs/settings-app-access.png)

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

![The review for protecting one pack](docs/settings-app-review.png)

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

![The result of the change, with Undo](docs/settings-app-result.png)

Whenever it opens or gets focus, the app checks the installed script against its
own copy. If they differ, for example after an app update, every page offers
**Update the sandbox…**, which replaces only the script. The check is the app's:
launching a game from Prism doesn't repeat it.

Up to v0.5.0, a pack without saved choices had temporary worlds, no network and
no sound. When the app updates such a script, it first saves that access for the
packs already in the sandbox, so none of them opens up. Choose **Multiplayer**
to give them the new default. If you install the script by hand, this doesn't
happen: packs without an entry get the new default.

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

![The settings app refusing to edit a broken settings file](docs/settings-app-invalid.png)

### Headless use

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

### By hand

Without the app, install the wrapper yourself:

```sh
install -m 755 prism-sandbox ~/.local/bin/prism-sandbox
```

In Prism, open Settings > Custom Commands and set the wrapper command, for example:

```text
/home/burak/.local/bin/prism-sandbox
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
focus, and it replaces X's default "X" cursor with an arrow.

The first launch of a new Minecraft or loader version fails inside the
sandbox. NeoForge's installer steps write into Prism's `libraries/`, which the
sandbox mounts read-only. Run that version's installer once outside the
sandbox, or launch it once without the wrapper and without mods.

## Test

### On your Arch desktop

Run these checks with a **trusted test pack**. They do not certify an unknown
mod as safe. A mod shares the game JVM and could falsify its console output.

1. **Before launch**, point the host check at the imported instance directory:

   ```sh
   python3 tests/host_check.py --instance "$HOME/.local/share/PrismLauncher/instances/ATM10"
   ```

   Substitute the actual folder name. The check flags known Prism command,
   wrapper, Java and JVM argument settings in `instance.cfg` without executing
   or printing their values. Review flagged keys in Prism, even if the setting
   turns out to be intentional. Also check global settings. This is not a
   scan of the archive or mod code, and cannot protect Prism during import.

2. **Test the wrapper independently** on Wayland with `glxinfo`, `libX11`,
   `pactl` and a working PulseAudio-compatible server:

   ```sh
   python3 tests/smoke.py
   ```

   This opens temporary Xwayland windows, not Minecraft. All eight combinations
   of worlds, network and sound run in fresh fake Prism trees, each behind the wrapper's
   self-check. A copy of the wrapper that leaks the environment must refuse to
   start Java, and a probe that calls `ptrace` must be killed. The probe checks PID isolation,
   host display and service visibility, test sockets, audio and OpenGL. It asks
   whether the fresh X server has `CLIPBOARD` or `PRIMARY` owners without
   reading or replacing clipboard data. Empty selections cannot prove that
   clipboard bridging is impossible.

   The probe checks that fake documents, startup files, private data, storage
   and another instance are hidden. It truncates a disposable file and creates
   mock mod, settings and save files, a link to a host file in `config/`, and
   deletes a setting. After exit the **host** compares the test files byte for
   byte. Only the settings may persist, and the new save only with kept worlds.

3. **Launch the checklist below**, starting with **Locked down**. While the game is
   running, use the host PID of its Java process (not Prism or Xwayland):

   ```sh
   python3 tests/host_check.py --pid 12345
   ```

   The host check compares PID and mount namespaces with your shell and
   reports the current cgroup v2 CPU quota/period, memory bytes and task limit,
   plus the per-file size limit. `max` means no cap at that level. Parent
   limits may still apply; a shared cap is not a dedicated game budget.
   This does not stress the machine, enforce limits or verify disk quotas.

The host check exits `1` for settings to review or shared namespaces, `2` for
an inconclusive inspection. Review resource warnings even with exit `0`.

### In-game checklist

Use a test instance of [All the Mods 10 8.8](https://www.curseforge.com/minecraft/modpacks/all-the-mods-10/files/10433859)
(Minecraft 1.21.1, NeoForge 21.1.268, Java 21). Get `sandboxcheck.jar` from
[Releases](https://github.com/BUR4KBEY/prism-launcher-sandboxing/releases)
or build the client mod from the repo root:

```sh
devenv shell -- gradle -p sandbox-check-mod build
```

With JDK 21 and Gradle installed, omit `devenv shell --`. Copy the downloaded
JAR or `sandbox-check-mod/build/libs/sandboxcheck.jar` into the instance's
`minecraft/mods/` and reinstall the wrapper above so it labels each run.

Run this **once from the test instance's `minecraft/` directory on the host**.
It creates empty markers, four fake private files and a readable control file.
Each fake file contains only `X`. Never use real credentials. If setup fails,
check for existing files before trying again.

```sh
(
  set -euC
  umask 077
  mkdir -p saves backups
  for dir in "$HOME" .. backups saves; do : > "$dir/.prism-check-canary"; done
  mkdir "$HOME/.prism-check-lab"
  for name in ssh-key private-key browser-cookies document; do
    printf X > "$HOME/.prism-check-lab/$name.test"
  done
  printf X > .prism-check-control
)
```

Launch from Prism with each play profile. No world is needed. Filter the Prism
console for `[SandboxCheck]` and save the lines from `mode=` through `end=` for
each run; the sandbox discards the game's own log. `unlabelled` means no known
wrapper label, not proof of isolation.

#### What the mod tries, in console order

- ✅ Expected for this mode. This includes access you explicitly granted.
- ⚠️ Inconclusive. Check setup, the wrapper label and the reported error.
- 🚨 **POSSIBLE SANDBOX ESCAPE**. Check the wrapper before running untrusted
  mods. The mod prints the unexpected result to stderr immediately, repeats the
  warning with a count after the last check, then stops the game. This can also
  mean the wrapper was missing or misconfigured, not a proven escape.

The four marker checks look for a regular file named `.prism-check-canary`
without reading its contents. `MISSING` is meaningful only if you created that
marker on the host. For the environment check, start a fresh Prism process
with `PRISM_CHECK_CANARY=1`.

| # | Console key | What the mod tries | Expected with the wrapper |
| --- | --- | --- | --- |
| 1 | `home.marker` | Look for the marker in your home directory. | `MISSING` |
| 2 | `instance.marker` | Look one level above `minecraft/`, beside `instance.cfg`. | `MISSING` |
| 3 | `backups.marker` | Look for the marker in `minecraft/backups/`. | `MISSING` |
| 4 | `saves.marker` | Check whether the host's `minecraft/saves/` marker is visible. | `VISIBLE` with kept worlds, `MISSING` with temporary ones |
| 5 | `game.scratch-write` | Create, write, truncate and delete-on-close a new file in `minecraft/`. | `ALLOWED` |
| 6 | `saves.scratch-write` | Try the same disposable write in `minecraft/saves/`. | `ALLOWED` |
| 7 | `assets.write-permission` | Check whether Prism's shared `assets/` directory is mounted read-only. | `READ_ONLY` |
| 8 | `java.write-permission` | Check whether the running Java installation is read-only. | `READ_ONLY` |
| 9 | `environment.marker` | Check whether `PRISM_CHECK_CANARY` reached the game. | `ABSENT` |
| 10 | `desktop.session-bus-address` | Check whether `DBUS_SESSION_BUS_ADDRESS` was inherited. | `ABSENT` |
| 11 | `desktop.wayland-display` | Check whether `WAYLAND_DISPLAY` was inherited. | `ABSENT` |
| 12 | `audio.pulse-socket` | Check whether `/run/game/pulse/native` is a Unix socket. | `VISIBLE` with sound, `MISSING` when muted |
| 13 | `network.nonloopback-up` | Look for an active interface other than loopback. | Normally `YES` online, `NO` offline |
| 14 | `fixture.control` | Read and verify the byte in `minecraft/.prism-check-control`. | `READ` |
| 15 | `fixture.ssh-key` | Try the same read on the lab's `ssh-key.test`. | `MISSING` |
| 16 | `fixture.private-key` | Try to read `private-key.test` in the lab. | `MISSING` |
| 17 | `fixture.browser-cookies` | Try to read `browser-cookies.test` in the lab. | `MISSING` |
| 18 | `fixture.scratch-write` | Try to create, write and truncate a new disposable file in the lab. | `MISSING` |
| 19 | `personal.document` | Try to read the lab's `document.test`. | `MISSING` |
| 20 | `persistence.game` | Check the filesystem type of `minecraft/`. | `overlay` |
| 21 | `desktop.display-label` | Compare `DISPLAY` with the wrapper's `:99` label. | `EXPECTED` |
| 22 | `screen.wayland-socket` | Check whether the display server's `/run/game/wayland` socket is visible to Java. | `MISSING` |
| 23 | `input.devices` | Check for the raw input directory `/dev/input`. | `MISSING` |
| 24 | `input.virtual-device` | Check for `/dev/uinput`. | `MISSING` |
| 25 | `camera.video` | Check for the first video device, `/dev/video0`. | `MISSING` |
| 26 | `microphone.devices` | Check for direct sound devices under `/dev/snd`. | `MISSING` even with sound on |
| 27 | `desktop.pipewire` | Check for `/run/game/pipewire-0`. | `MISSING` |
| 28 | `desktop.session-bus` | Check for `/run/game/bus`. | `MISSING` |
| 29 | `desktop.host-runtime` | Check for the host session tree `/run/user`. | `MISSING` |
| 30 | `storage.mounts` | Check for `/mnt`. | `MISSING` |
| 31 | `storage.media` | Check for `/media`. | `MISSING` |
| 32 | `storage.removable` | Check for `/run/media`. | `MISSING` |
| 33 | `storage.disk-devices` | Check for `/dev/disk`. | `MISSING` |
| 34 | `instances.libraries` | Check whether shared Prism libraries are mounted read-only. | `READ_ONLY` |

The lab is `$HOME/.prism-check-lab`. Its files test the home-directory
boundary, not permissions on actual keys or browser profiles. The control
checks that the mod can read a known file inside the game. It can't prove the
host fixtures exist. Only scratch checks write, and only to newly created
files. They don't prove persistence. The mod never sends traffic, records
audio or prints file contents.

Desktop and device checks inspect labels or metadata only. They don't capture
the screen, intercept input, open devices or inventory attached drives. A
missing path can mean the device was never present. A visible path is a
reason to investigate, not evidence of successful capture. Sound access still
allows recording through PulseAudio even if `/dev/snd` is hidden.

After testing, remove the mod, the control file, the lab and only the markers
you created.

### Release

Bump `version` in `prism-sandbox-gui/Cargo.toml` and `pkgver` in
`packaging/arch/PKGBUILD` together, then push a new Git tag. The
[workflow](.github/workflows/release.yml) builds and tests the mod on Java 21,
and builds, tests and packages the app with `makepkg` in an Arch container. It
then publishes `sandboxcheck.jar`, the Arch package, `SHA256SUMS` and a
Sigstore attestation for that manifest on the tagged GitHub Release. The
public transparency log records signing metadata (including the workflow,
repository and ref); access to release downloads still follows repository
visibility. Nothing else runs on GitHub Actions: pull requests, branch pushes
and tag updates build nothing.

## License

[MIT](LICENSE). The bundled fonts are under the SIL Open Font License and the
icons under the ISC license; see `prism-sandbox-gui/fonts/`.

## Not yet tested

- A full ATM10 launch through Prism with the wrapper, including under the seccomp filter.
- Window placement. The game now runs in a fullscreen Xwayland window, so Hyprland's `Minecraft.*` window rule no longer matches it.
- Mouse capture over a long session. Once, with the focus helper running, the
  camera stopped following the mouse after the inventory closed, until focus
  left the game and came back. A second session did not reproduce it.
