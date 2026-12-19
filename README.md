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

## Not yet tested

- A real modpack launch. Both instances use Forge 1.20.1 and Java 17.
- Window placement. The game now runs in a fullscreen Xwayland window, so Hyprland's `Minecraft.*` window rule no longer matches it.
