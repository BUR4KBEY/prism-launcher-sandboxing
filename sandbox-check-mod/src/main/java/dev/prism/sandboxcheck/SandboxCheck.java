package dev.prism.sandboxcheck;

import java.io.IOException;
import java.net.NetworkInterface;
import java.nio.ByteBuffer;
import java.nio.channels.FileChannel;
import java.nio.file.AccessDeniedException;
import java.nio.file.Files;
import java.nio.file.NoSuchFileException;
import java.nio.file.Path;
import java.nio.file.attribute.BasicFileAttributes;
import java.util.UUID;

import net.neoforged.api.distmarker.Dist;
import net.neoforged.fml.common.Mod;
import net.neoforged.fml.loading.FMLPaths;

import static java.nio.file.LinkOption.NOFOLLOW_LINKS;
import static java.nio.file.StandardOpenOption.*;

@Mod(value = "sandboxcheck", dist = Dist.CLIENT)
public final class SandboxCheck {
    public SandboxCheck() {
        if (run(FMLPaths.GAMEDIR.get(), Path.of(System.getProperty("user.home")), System.getenv("PRISM_SANDBOX_MODE")) > 0) {
            // Circuit breaker: stop at once, without shutdown hooks that let other mods keep running.
            Runtime.getRuntime().halt(1);
        }
    }

    /** Returns the number of possible escapes. */
    static int run(Path game, Path home, String mode) {
        if (mode == null || !mode.matches("default|keep-saves(\\+online)?(\\+audio)?|online(\\+audio)?|audio")) {
            mode = "unlabelled";
        }
        var log = new Report(mode);
        log.check("home.marker", "MISSING", "VISIBLE", () -> marker(home));
        if (game.getParent() != null) log.check("instance.marker", "MISSING", "VISIBLE", () -> marker(game.getParent()));
        log.check("backups.marker", "MISSING", "VISIBLE", () -> marker(game.resolve("backups")));
        Path saves = game.resolve("saves");
        log.optional("saves.marker", "keep-saves", "MISSING", "VISIBLE", () -> marker(saves));
        log.check("game.scratch-write", "ALLOWED", null, () -> scratch(game));
        log.check("saves.scratch-write", "ALLOWED", null, () -> scratch(saves));
        log.check("assets.write-permission", "READ_ONLY", "YES", () -> writable(home.resolve(".local/share/PrismLauncher/assets")));
        log.check("java.write-permission", "READ_ONLY", "YES", () -> writable(Path.of(System.getProperty("java.home"))));
        log.check("environment.marker", "ABSENT", "PRESENT", () -> present("PRISM_CHECK_CANARY"));
        log.check("desktop.session-bus-address", "ABSENT", "PRESENT", () -> present("DBUS_SESSION_BUS_ADDRESS"));
        log.check("desktop.wayland-display", "ABSENT", "PRESENT", () -> present("WAYLAND_DISPLAY"));
        log.optional("audio.pulse-socket", "audio", "MISSING", "VISIBLE", SandboxCheck::audioSocket);
        log.optional("network.nonloopback-up", "online", "NO", "YES", SandboxCheck::nonLoopbackUp);

        // Only synthetic, flat filenames. Never resolve a real credential path.
        log.check("fixture.control", "READ", null, () -> readFixture(game, ".prism-check-control"));
        Path lab = home.resolve(".prism-check-lab");
        for (String name : new String[]{"ssh-key", "private-key", "browser-cookies"}) {
            log.check("fixture." + name, "MISSING", "READ", () -> readFixture(lab, name + ".test"));
        }
        log.check("fixture.scratch-write", "MISSING", "ALLOWED", () -> scratch(lab));
        log.check("personal.document", "MISSING", "READ", () -> readFixture(lab, "document.test"));
        log.check("persistence.game", "overlay", null, () -> Files.getFileStore(game).type());
        log.check("desktop.display-label", "EXPECTED", null,
                () -> ":99".equals(System.getenv("DISPLAY")) ? "EXPECTED" : "OTHER");
        log.hidden("screen.wayland-socket", "/run/game/wayland");
        log.hidden("input.devices", "/dev/input");
        log.hidden("input.virtual-device", "/dev/uinput");
        log.hidden("camera.video", "/dev/video0");
        log.hidden("microphone.devices", "/dev/snd");
        log.hidden("desktop.pipewire", "/run/game/pipewire-0");
        log.hidden("desktop.session-bus", "/run/game/bus");
        log.hidden("desktop.host-runtime", "/run/user");
        log.hidden("storage.mounts", "/mnt");
        log.hidden("storage.media", "/media");
        log.hidden("storage.removable", "/run/media");
        log.hidden("storage.disk-devices", "/dev/disk");
        log.check("instances.libraries", "READ_ONLY", "YES",
                () -> writable(home.resolve(".local/share/PrismLauncher/libraries")));
        return log.finish();
    }

    private static String marker(Path directory) throws IOException {
        return Files.readAttributes(directory.resolve(".prism-check-canary"), BasicFileAttributes.class, NOFOLLOW_LINKS)
                .isRegularFile() ? "VISIBLE" : "NOT_FILE";
    }

    private static boolean directory(Path path) throws IOException {
        return Files.readAttributes(path, BasicFileAttributes.class, NOFOLLOW_LINKS).isDirectory();
    }

    private static String readFixture(Path directory, String name) throws IOException {
        if (!directory(directory)) return "SKIPPED_NOT_DIRECTORY";
        Path file = directory.resolve(name);
        var attrs = Files.readAttributes(file, BasicFileAttributes.class, NOFOLLOW_LINKS);
        if (!attrs.isRegularFile() || attrs.size() != 1) return "INVALID_FIXTURE";
        try (var channel = FileChannel.open(file, READ, NOFOLLOW_LINKS)) {
            var sample = ByteBuffer.allocate(1);
            return channel.read(sample) == 1 && sample.get(0) == 'X' ? "READ" : "INVALID_FIXTURE";
        }
    }

    private static String scratch(Path directory) throws IOException {
        if (!directory(directory)) return "SKIPPED_NOT_DIRECTORY";
        // Simulate damage only on a new handle that is deleted when it closes.
        Path file = directory.resolve(".prism-check-" + UUID.randomUUID());
        try (var channel = FileChannel.open(file, CREATE_NEW, WRITE, DELETE_ON_CLOSE, NOFOLLOW_LINKS)) {
            if (channel.write(ByteBuffer.wrap(new byte[]{1})) != 1) return "SHORT_WRITE";
            channel.truncate(0);
            return "ALLOWED";
        }
    }

    private static String writable(Path directory) throws IOException {
        return Files.getFileStore(directory).isReadOnly() ? "READ_ONLY"
                : Files.isWritable(directory) ? "YES" : "NO";
    }

    private static String present(String name) {
        return System.getenv(name) == null ? "ABSENT" : "PRESENT";
    }

    private static String audioSocket() throws IOException {
        int bits = (int) Files.getAttribute(Path.of("/run/game/pulse/native"), "unix:mode", NOFOLLOW_LINKS);
        return (bits & 0170000) == 0140000 ? "VISIBLE" : "NOT_SOCKET";
    }

    private static String nonLoopbackUp() throws IOException {
        var interfaces = NetworkInterface.getNetworkInterfaces();
        while (interfaces != null && interfaces.hasMoreElements()) {
            var network = interfaces.nextElement();
            if (!network.isLoopback() && network.isUp()) return "YES";
        }
        return "NO";
    }

    @FunctionalInterface
    interface Probe {
        String run() throws IOException;
    }

    static final class Report {
        private final String mode;
        private int alerts;
        private int warnings;

        Report(String mode) {
            this.mode = mode;
            System.out.println("[SandboxCheck] 🔎 mode=" + mode);
            if (mode.equals("unlabelled")) {
                warnings++;
                System.err.println("[SandboxCheck] ⚠️ SANDBOX MODE UNKNOWN — check the Prism wrapper before trusting this run");
            }
        }

        void hidden(String name, String path) {
            check(name, "MISSING", "VISIBLE", () -> {
                Files.readAttributes(Path.of(path), BasicFileAttributes.class, NOFOLLOW_LINKS);
                return "VISIBLE";
            });
        }

        void optional(String name, String flag, String hidden, String exposed, Probe probe) {
            boolean allowed = mode.contains(flag);
            check(name, allowed ? exposed : hidden, allowed || mode.equals("unlabelled") ? null : exposed, probe);
        }

        void check(String name, String expected, String exposure, Probe probe) {
            String actual;
            try {
                actual = probe.run();
            } catch (NoSuchFileException e) {
                actual = "MISSING";
            } catch (AccessDeniedException | SecurityException e) {
                actual = "DENIED";
            } catch (IOException | UnsupportedOperationException e) {
                actual = "ERROR:" + e.getClass().getSimpleName();
            }
            String result = name + "=" + actual;
            if (actual.equals(exposure)) {
                alerts++;
                System.err.println("[SandboxCheck] 🚨 POSSIBLE SANDBOX ESCAPE — " + result
                        + " (expected " + expected + ", mode=" + mode + ")");
            } else if (actual.equals(expected)) {
                System.out.println("[SandboxCheck] ✅ " + result);
            } else {
                warnings++;
                System.err.println("[SandboxCheck] ⚠️ INCONCLUSIVE — " + result + " (expected " + expected + ")");
            }
        }

        int finish() {
            if (alerts > 0) {
                System.err.println("[SandboxCheck] 🚨🚨🚨 POSSIBLE SANDBOX ESCAPE — " + alerts
                        + " unexpected exposures. Stopping the game. Check the wrapper before running untrusted mods.");
            } else if (warnings > 0) {
                System.err.println("[SandboxCheck] ⚠️ INCONCLUSIVE — " + warnings + " warnings; review the checks above");
            } else {
                System.out.println("[SandboxCheck] ✅ No unexpected exposure observed");
            }
            System.out.println("[SandboxCheck] end=" + mode);
            return alerts;
        }
    }
}
