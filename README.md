# prism-launcher-sandboxing

A Bubblewrap wrapper for Prism Launcher on Arch Linux. It limits what a malicious Java mod can do to the rest of the computer.

## What it protects

The game runs in an empty root with only the files it needs:

- Your home directory, SSH keys, browser profiles, other instances, `accounts.json` and `instance.cfg` do not exist inside the sandbox.
- `/usr`, Java, assets, libraries and natives are mounted read-only.
- Every write to the instance's `minecraft/` directory goes to a tmpfs and disappears on exit.
- Saves are empty and disposable by default. `--keep-saves` mounts only this instance's `saves/` directory as writable.
- There is no network by default. `--online` shares the host network.
- There is no D-Bus socket and the environment is cleared. A mod cannot reach your session bus or read your environment variables.
- The game cannot create further user namespaces.
- Only render GPU nodes are exposed, not the display card nodes.
- Landlock blocks connections to abstract Unix sockets outside the sandbox. This matters with `--online` because a shared network namespace also shares abstract sockets.
- The game gets its own Xwayland server. Only that server sees the Wayland socket, so the game cannot use compositor protocols such as screen capture. Xwayland runs in its own sandbox with a private `/tmp` and cannot touch the desktop's X11 sockets.

## What it does not protect

- **The Minecraft session token.** Prism passes it to Java, so a mod can read it. With `--online` a mod can also send it out. This is accepted, not fixed.
- **Worlds you keep.** With `--keep-saves`, a mod can corrupt or delete that instance's saves. Back them up.
- **Your LAN and localhost with `--online`.** The game shares the host network namespace, so it can reach local services.
- **Audio with `--audio`.** The PulseAudio socket allows recording as well as playback.
- **Prism itself.** The wrapper protects the game process only. A modpack archive can carry its own `instance.cfg`, so check an imported instance's custom commands before launching it. [INFERENCE: not tested with a malicious import.]

## Requirements

Arch Linux x86-64, a Wayland session, a kernel with Landlock ABI 6 (Linux 6.12 or later), and these packages: `bubblewrap`, `xorg-xwayland`, `python`. Prism must use its managed Java under `~/.local/share/PrismLauncher/java`. The wrapper rejects any other layout.

The GPU setup is tested on an NVIDIA RTX 4070 Ti SUPER with the proprietary driver (`/sys/module/nvidia` is needed for EGL). Other GPUs are untested.

## Install

```sh
install -m 755 prism-sandbox ~/.local/bin/prism-sandbox
```

In Prism, open Settings > Custom Commands and set the wrapper command, for example:

```text
/home/burak/.local/bin/prism-sandbox
```

Per-instance settings can override it. Add flags after the command:

| Flags | Meaning |
| --- | --- |
| (none) | Offline, no audio, nothing persists |
| `--keep-saves` | Offline, saves persist |
| `--keep-saves --audio` | Offline, saves persist, with sound |
| `--keep-saves --online --audio` | Saves persist, network and sound |

## Test

```sh
python3 tests/smoke.py
```

The test builds a fake Prism tree and runs a probe in place of Java. It checks the display, read-only inputs, hidden files, which writes persist, network, audio, abstract sockets and OpenGL. It does not start Minecraft.

### In-game checklist

Use a test instance of [All the Mods 10 8.8](https://www.curseforge.com/minecraft/modpacks/all-the-mods-10/files/10433859)
(Minecraft 1.21.1, NeoForge 21.1.268, Java 21). Build the client mod from the repo root:

```sh
devenv shell -- gradle -p sandbox-check-mod build
```

With JDK 21 and Gradle installed, omit `devenv shell --`. Add
`sandbox-check-mod/build/libs/sandboxcheck.jar` to the instance's `minecraft/mods/`
and reinstall the wrapper above so it labels each run.

For the file visibility checks, run this **once from the instance's `minecraft/` directory**
on the host. These empty markers stand in for private files; no real accounts, keys
or worlds are inspected. The command won't overwrite existing files.

```sh
mkdir -p saves backups
(set -C; for dir in "$HOME" .. backups saves; do : > "$dir/.prism-check-canary"; done)
```

Launch from Prism with each set of flags. No world is needed. Filter the Prism
console for `[SandboxCheck]` and save the lines from `mode=` through `end=` for
each run; the sandbox discards the game's own log. `unlabelled` means no known
wrapper label, not proof of isolation. Compare the observations:

- Home, instance and backup markers should be `MISSING`. The saves marker should
  be `VISIBLE` only with `--keep-saves`. Without markers, `MISSING` is inconclusive.
- Both scratch writes should be `ALLOWED` even when disposable. Each writes one
  byte to a new random file opened with delete-on-close. This proves a write,
  not persistence. Assets and Java should report `READ_ONLY`.
- The session bus and Wayland environment entries should be `ABSENT`. To test
  environment filtering, start a fresh Prism process with `PRISM_CHECK_CANARY=1`;
  `environment.marker` should still be `ABSENT`.
- `--audio` exposes the PulseAudio socket. `--online` normally exposes an active
  non-loopback interface. These checks don't record sound or send traffic, and
  don't prove recording or Internet access.

`DENIED` means an explicit refusal; `ERROR` is inconclusive. Remove the mod and
only the `.prism-check-canary` files you created when finished.

## Not yet tested

- A full ATM10 launch through Prism with the wrapper.
- Window placement. The game now runs in a fullscreen Xwayland window, so Hyprland's `Minecraft.*` window rule no longer matches it.
