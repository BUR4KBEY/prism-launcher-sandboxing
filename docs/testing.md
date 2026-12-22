# Testing and releasing

## On your Arch desktop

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

## In-game checklist

Use a test instance of [All the Mods 10 8.8](https://www.curseforge.com/minecraft/modpacks/all-the-mods-10/files/10433859)
(Minecraft 1.21.1, NeoForge 21.1.268, Java 21). Get `sandboxcheck.jar` from
[Releases](https://github.com/BUR4KBEY/prism-launcher-sandboxing/releases)
or build the client mod from the repo root:

```sh
devenv shell -- gradle -p sandbox-check-mod build
```

With JDK 21 and Gradle installed, omit `devenv shell --`. Copy the downloaded
JAR or `sandbox-check-mod/build/libs/sandboxcheck.jar` into the instance's
`minecraft/mods/` and reinstall the [wrapper](guide.md#by-hand) so it labels each run.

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

### What the mod tries, in console order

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

## Release

Bump `version` in `prism-sandbox-gui/Cargo.toml` and `pkgver` in
`packaging/arch/PKGBUILD` together, then push a new Git tag. The
[workflow](../.github/workflows/release.yml) builds and tests the mod on Java 21,
and builds, tests and packages the app with `makepkg` in an Arch container. It
then publishes `sandboxcheck.jar`, the Arch package, `SHA256SUMS` and a
Sigstore attestation for that manifest on the tagged GitHub Release. The
public transparency log records signing metadata (including the workflow,
repository and ref). Nothing else runs on GitHub Actions: pull requests, branch
pushes and tag updates build nothing.

Last, the workflow pushes `prism-sandbox-bin` to the AUR, with a `PKGBUILD`
generated by `packaging/aur/pkgbuild.sh`. It skips this while the repository is
private. It needs the secret `AUR_SSH_PRIVATE_KEY`, whose public key is in the
AUR account that owns the package. If only this job fails, re-run it.

