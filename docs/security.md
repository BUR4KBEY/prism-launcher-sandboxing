# Security model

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

  It copies only plain files. It does not follow links on either side, so a mod cannot copy a host file into the instance or write through a link to one. Deleted settings are not deleted on the host. Code folders such as `mods/` and `kubejs/` never persist, because you can launch the same instance without the sandbox. If the game is killed instead of quit, that session's settings are lost. After the circuit breaker fires, nothing is copied back.
- A new NeoForge version adds one patched Minecraft jar to the shared libraries before the game starts. Its installer step runs in its own sandbox with no network, display, sound, instance files or access you granted to the pack. The wrapper first compares the files it runs with the checksums in Prism's `meta/` folder, then copies only that jar out and never replaces an existing file.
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
- **Refused, not killed.** `perf_event_open`, `io_uring`, the kernel keyring and `process_vm_readv`/`writev` fail with "permission denied". Libraries probe these and fall back, for example spark's profiler in ATM10, and Docker blocks the same calls. `/spark profiler` should still work in its slower timer mode. This has not been tested in game.

The breaker cannot see a mod trying to read a file outside the sandbox: such files don't exist inside it, so the read simply fails like any missing file. With the test mod installed, any 🚨 result also stops the game at once.

## What it does not protect

- **The Minecraft session token.** Prism passes it to Java, so a mod can read it. Unless the pack is offline, a mod can also send it out. This is accepted, not fixed.
- **Worlds you keep, which is the default.** A mod can corrupt or delete that instance's saves. Back them up.
- **Game and mod settings.** A mod can rewrite the settings above, for example your key bindings, another mod's config or a server's address in the server list, and the change persists. That can break the instance but not reach the rest of the computer.
- **Your LAN and localhost, unless the pack is offline.** The game shares the host network namespace, so it can reach local services.
- **Your microphone, unless the pack is muted.** The PulseAudio socket allows recording as well as playback.
- **Prism itself.** The wrapper protects the game process only. A modpack archive can carry its own `instance.cfg`, so check an imported instance's custom commands before launching it. This has not been tested with a malicious import.
- **Resource exhaustion.** The wrapper sets no CPU, memory, process or disk quotas. Disposable storage can still consume memory.

