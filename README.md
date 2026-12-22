<div align="center">

<img src="packaging/arch/prism-sandbox.svg" alt="" width="128">

# Prism Sandbox

**Play modpacks without giving every mod your home folder.**

A [Bubblewrap](https://github.com/containers/bubblewrap) sandbox for [Prism Launcher](https://prismlauncher.org/) on Arch Linux, with an app to control what each pack can reach.

[![Release](https://img.shields.io/github/v/release/BUR4KBEY/prism-launcher-sandboxing?style=flat-square&color=4fe3b0&labelColor=19232a)](https://github.com/BUR4KBEY/prism-launcher-sandboxing/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-4fe3b0?style=flat-square&labelColor=19232a)](LICENSE)
![Arch Linux, Wayland](https://img.shields.io/badge/Arch_Linux-Wayland-4fe3b0?style=flat-square&labelColor=19232a&logo=archlinux&logoColor=white)

[Install](#install) · [User guide](docs/guide.md) · [Security model](docs/security.md) · [Testing](docs/testing.md)

<img src="docs/settings-app.png" alt="The settings app listing four modpacks with their sandbox, world, network and sound access" width="840">

</div>

## Why

A Minecraft mod is a Java program that runs as you. It can read your SSH keys, copy your browser cookies and edit your startup files. In 2023, the [fractureiser](https://github.com/trigram-mrp/fractureiser) malware reached players on Windows and Linux through infected CurseForge mods, some of them in popular modpacks.

Prism Sandbox starts the game in an empty root filesystem and adds back only what it needs to run.

## What a mod gets

| A mod tries to | By default |
| --- | --- |
| Read your home folder, SSH keys or browser profiles | They don't exist in the sandbox |
| Read other instances or Prism's `accounts.json` | They don't exist in the sandbox |
| Infect Java, shared libraries or `/usr` | Read-only |
| Plant a file in `mods/` for next time | Discarded when the game exits |
| Log keys or capture the screen through your desktop | The game gets its own X server, with no Wayland socket or input devices |
| Send commands to desktop services over D-Bus | No session bus |
| Call `ptrace`, `mount`, `bpf` or load a kernel module | The kernel kills the game |
| Change this pack's worlds, or game and mod settings | **Allowed**; worlds can be made temporary |
| Use the internet, your LAN or localhost | **Allowed**; can be turned off |
| Play sound and record your microphone | **Allowed**; can be turned off |
| Read your Minecraft session token | **Allowed**; Java needs it to log in |

Worlds, network and sound are on by default so that most packs work right away. Everything else stays closed until you open it.

Before each launch, a self-check runs inside the same sandbox. If something that should be hidden is visible, Java never starts.

> [!IMPORTANT]
> This protects your computer, not the Minecraft instance. A malicious mod can still wreck that pack's worlds or, while online, send out your session token. Back up your worlds, and read the [security model](docs/security.md) for the full list of limits.

## Install

You need:

- Arch Linux x86-64 with a Wayland session
- Linux 6.12 or later, with Landlock enabled
- Prism's data in `~/.local/share/PrismLauncher`, using a Java version that Prism downloaded

Install [`prism-sandbox-bin`](https://aur.archlinux.org/packages/prism-sandbox-bin) from the AUR, for example with `yay`:

```sh
yay -S prism-sandbox-bin
```

Or download `prism-sandbox-*.pkg.tar.zst` from the [latest release](https://github.com/BUR4KBEY/prism-launcher-sandboxing/releases/latest) and run `sudo pacman -U` on it. The AUR package installs the same files.

Then:

1. Close Prism Launcher and open **Prism Sandbox**.
2. Press **Protect … packs…**, or **Set up the sandbox…** if you have no packs yet.
3. Check the changes and confirm. Nothing is written before that, and **Undo** restores Prism's previous commands.

Launch your packs from Prism as usual. Package updates include the sandbox script. If you used v0.6.0 or earlier, open the app after updating and press **Update the sandbox…** once to turn this on.

> [!NOTE]
> The first launch of a new NeoForge version for Minecraft 26.1 or later takes a little longer, because its installer runs in a separate sandbox first. Forge and older NeoForge versions cannot be installed this way, and their first launch still fails. Create an empty instance with the same Minecraft and loader versions, disable the wrapper for it and launch it once. Then launch your pack with the wrapper on.

<details>
<summary><b>Verify the download</b></summary>

Releases after v0.4.0 have a Sigstore attestation. Download the package, `SHA256SUMS` and `SHA256SUMS.sigstore.json` into an empty folder, install [cosign](https://github.com/sigstore/cosign), and set `tag` to the release you downloaded:

```sh
tag=v0.6.0
repo=BUR4KBEY/prism-launcher-sandboxing
cosign verify-blob-attestation --type custom --bundle SHA256SUMS.sigstore.json \
  --certificate-identity "https://github.com/$repo/.github/workflows/release.yml@refs/tags/$tag" \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com SHA256SUMS &&
  sha256sum --check --ignore-missing SHA256SUMS
```

The package must report `OK`.

</details>

<details>
<summary><b>Build from source</b></summary>

With `base-devel`, Java 21 and Gradle installed:

```sh
git clone https://github.com/BUR4KBEY/prism-launcher-sandboxing
cd prism-launcher-sandboxing
gradle -p sandbox-check-mod build
cd packaging/arch
makepkg -si
```

You can also use the wrapper script [without the app](docs/guide.md#by-hand).

</details>

<details>
<summary><b>Uninstall</b></summary>

Turn the sandbox off for your packs in the app and clear the wrapper command in Prism under **Settings > Custom Commands**. Then run:

```sh
sudo pacman -R prism-sandbox-bin # prism-sandbox if you didn't use the AUR
rm ~/.local/bin/prism-sandbox
```

If Prism still points at the script once the package is gone, those packs won't launch.

</details>

## Control each pack

| Profile | Worlds | Network | Sound and mic |
| --- | --- | --- | --- |
| **Multiplayer** (default) | Kept | On | On |
| **Singleplayer** | Kept | Off | On |
| **Locked down** | Temporary | Off | Off |

Change one pack or many at once, save your own profiles, and share a folder such as Downloads with a mod that needs it. The **Danger zone** can open anything else, and explains what each switch exposes.

There is also a JSON command line for scripts:

```sh
prism-sandbox-gui --json list
prism-sandbox-gui --json plan set ATM10 online=false    # preview
prism-sandbox-gui --json --apply set ATM10 online=false # write
```

The [user guide](docs/guide.md) covers the app, the command line and manual setup.

## How it works

```mermaid
flowchart LR
  prism[Prism Launcher] --> wrapper[prism-sandbox]
  wrapper --> check{Self-check}
  check -- fails --> stop[Game never starts]
  check -- passes --> game
  subgraph box [Game sandbox]
    game[Java, Minecraft and mods]
  end
  subgraph display [Display sandbox]
    xwayland[Private Xwayland]
  end
  game --> xwayland --> desktop[Your Wayland desktop]
```

- [`prism-sandbox`](prism-sandbox) is the sandbox: one Python script with no dependencies outside the standard library. Prism runs it as its wrapper command. It uses Bubblewrap for isolation, seccomp to filter system calls and Landlock to block abstract sockets.
- [`prism-sandbox-gui`](prism-sandbox-gui) is the settings app, written in Rust with [iced](https://iced.rs/). It installs the script and edits its settings. It doesn't need to be running while you play.
- [`sandbox-check-mod`](sandbox-check-mod) is SandboxCheck, an optional NeoForge 1.21.1 mod that tries to reach things it shouldn't and reports what it finds. It is a test tool, not part of the protection.

## Known limits

This is a young project. Expect rough edges:

- The GPU setup is tested only on an NVIDIA RTX 4070 Ti SUPER with the proprietary driver.
- Testing isn't finished. For example, a full All the Mods 10 launch with the current system call filter has not been tested. [You can help](#contributing).
- The game picks up your monitor's resolution only on Hyprland. Other compositors stretch a 640×480 screen.
- Turn on fullscreen once in the game's video settings. The private X server has no window manager to do it for you.
- Add resource packs and shaders through Prism. Files added from inside the game are discarded.
- The camera once stopped following the mouse until the game lost and regained focus. The cause is unknown.

## Contributing

The most useful thing you can do is play your packs in the sandbox and report what happens. Big modpacks, AMD and Intel GPUs, and compositors other than Hyprland need testing most.

[Open an issue](https://github.com/BUR4KBEY/prism-launcher-sandboxing/issues) with the pack, your GPU, driver, compositor and the Prism console output, with any tokens removed. Reports that a pack works help too. Pull requests are welcome.

Found a way out of the sandbox? Don't open an issue. Follow [SECURITY.md](SECURITY.md) to report it privately.

Before changing the app, read [DESIGN.md](DESIGN.md) and [SPEC.md](SPEC.md). [docs/testing.md](docs/testing.md) explains how to test the sandbox and publish a release.

## License

[MIT](LICENSE). The [bundled fonts and icons](prism-sandbox-gui/fonts/README.md) keep their own licenses, OFL and ISC.

This project is not affiliated with Prism Launcher or Mojang.
