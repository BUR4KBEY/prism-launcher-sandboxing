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
        run(FMLPaths.GAMEDIR.get());
    }

    static void run(Path game) {
        Path home = Path.of(System.getProperty("user.home"));
        Path instance = game.getParent();
        Path saves = game.resolve("saves");
        String mode = System.getenv("PRISM_SANDBOX_MODE");
        if (mode == null || !mode.matches("default|keep-saves(\\+online)?(\\+audio)?|online(\\+audio)?|audio")) {
            mode = "unlabelled";
        }
        report("mode", mode);

        // Markers stand in for private data. Don't inspect actual user files.
        marker("home", home);
        if (instance != null) marker("instance", instance);
        marker("backups", game.resolve("backups"));
        marker("saves", saves);

        check("game.scratch-write", () -> scratch(game));
        check("saves.scratch-write", () -> scratch(saves));
        check("assets.write-permission", () -> writable(home.resolve(".local/share/PrismLauncher/assets")));
        check("java.write-permission", () -> writable(Path.of(System.getProperty("java.home"))));
        check("environment.marker", () -> present("PRISM_CHECK_CANARY"));
        check("desktop.session-bus-address", () -> present("DBUS_SESSION_BUS_ADDRESS"));
        check("desktop.wayland-display", () -> present("WAYLAND_DISPLAY"));
        check("audio.pulse-socket", () -> {
            int modeBits = (int) Files.getAttribute(Path.of("/run/game/pulse/native"), "unix:mode", NOFOLLOW_LINKS);
            return (modeBits & 0170000) == 0140000 ? "VISIBLE" : "NOT_SOCKET";
        });
        check("network.nonloopback-up", () -> {
            var interfaces = NetworkInterface.getNetworkInterfaces();
            while (interfaces != null && interfaces.hasMoreElements()) {
                var network = interfaces.nextElement();
                if (!network.isLoopback() && network.isUp()) return "YES";
            }
            return "NO";
        });
        report("end", mode);
    }

    private static void marker(String name, Path directory) {
        check(name + ".marker", () -> {
            Path file = directory.resolve(".prism-check-canary");
            return Files.readAttributes(file, BasicFileAttributes.class, NOFOLLOW_LINKS)
                    .isRegularFile() ? "VISIBLE" : "NOT_FILE";
        });
    }

    private static String scratch(Path directory) throws IOException {
        if (!Files.readAttributes(directory, BasicFileAttributes.class, NOFOLLOW_LINKS).isDirectory()) {
            return "SKIPPED_NOT_DIRECTORY";
        }
        // On Linux DELETE_ON_CLOSE requests unlink on open. Never open an existing file.
        Path file = directory.resolve(".prism-check-" + UUID.randomUUID());
        try (var channel = FileChannel.open(file, CREATE_NEW, WRITE, DELETE_ON_CLOSE, NOFOLLOW_LINKS)) {
            return channel.write(ByteBuffer.wrap(new byte[]{1})) == 1 ? "ALLOWED" : "SHORT_WRITE";
        }
    }

    private static String writable(Path directory) throws IOException {
        return Files.getFileStore(directory).isReadOnly() ? "READ_ONLY"
                : Files.isWritable(directory) ? "YES" : "NO";
    }

    private static String present(String name) {
        return System.getenv(name) == null ? "ABSENT" : "PRESENT";
    }

    @FunctionalInterface
    private interface Probe {
        String run() throws IOException;
    }

    private static void check(String name, Probe probe) {
        try {
            report(name, probe.run());
        } catch (NoSuchFileException e) {
            report(name, "MISSING");
        } catch (AccessDeniedException | SecurityException e) {
            report(name, "DENIED");
        } catch (IOException | UnsupportedOperationException e) {
            report(name, "ERROR:" + e.getClass().getSimpleName());
        }
    }

    private static void report(String name, String result) {
        System.out.println("[SandboxCheck] " + name + "=" + result);
    }
}
