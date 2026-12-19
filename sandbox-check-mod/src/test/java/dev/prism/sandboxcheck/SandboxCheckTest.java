package dev.prism.sandboxcheck;

import java.io.ByteArrayOutputStream;
import java.io.PrintStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Set;
import java.util.stream.Collectors;

import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

import static org.junit.jupiter.api.Assertions.*;

class SandboxCheckTest {
    @Test
    void checksStayInsideScratchFiles(@TempDir Path game) throws Exception {
        Path saves = Files.createDirectory(game.resolve("saves"));
        Path marker = Files.writeString(saves.resolve(".prism-check-canary"), "private contents");
        Path world = Files.writeString(saves.resolve("world"), "untouched");
        String output = run(game);
        assertTrue(output.contains("saves.marker=VISIBLE"));
        assertTrue(output.contains("saves.scratch-write=ALLOWED"));
        assertTrue(output.contains("game.scratch-write=ALLOWED"));
        assertFalse(output.contains("private contents"));
        assertFalse(output.contains(game.toString()));
        assertEquals("untouched", Files.readString(world));
        assertEquals("private contents", Files.readString(marker));
        try (var files = Files.walk(game)) {
            assertEquals(Set.of(game, saves, marker, world), files.collect(Collectors.toSet()));
        }
    }

    @Test
    void missingAndLinkedSavesDoNotStopOtherChecks(@TempDir Path root) throws Exception {
        Path game = Files.createDirectory(root.resolve("game"));
        String output = run(game);
        assertTrue(output.contains("saves.scratch-write=MISSING"));
        assertTrue(output.contains("[SandboxCheck] end="));
        Files.createSymbolicLink(game.resolve("saves"), root);
        assertTrue(run(game).contains("saves.scratch-write=SKIPPED_NOT_DIRECTORY"));
    }

    @Test
    void hostExposureIsLoudAndLeavesFixturesIntact(@TempDir Path root) throws Exception {
        Path game = Files.createDirectory(root.resolve("game"));
        Path lab = Files.createDirectory(root.resolve(".prism-check-lab"));
        Files.writeString(game.resolve(".prism-check-control"), "X");
        for (String name : new String[] { "ssh-key", "private-key", "browser-cookies", "document" }) {
            Files.writeString(lab.resolve(name + ".test"), "X");
        }
        String output = run(game);
        assertTrue(output.contains("✅ fixture.control=READ"));
        for (String name : new String[] { "ssh-key", "private-key", "browser-cookies", "document" }) {
            String key = name.equals("document") ? "personal.document" : "fixture." + name;
            assertTrue(output.contains("🚨 POSSIBLE SANDBOX ESCAPE — " + key + "=READ"));
            assertEquals("X", Files.readString(lab.resolve(name + ".test")));
        }
        assertTrue(output.contains("🚨 POSSIBLE SANDBOX ESCAPE — fixture.scratch-write=ALLOWED"));
        assertTrue(output.contains("🚨🚨🚨 POSSIBLE SANDBOX ESCAPE"));
        assertFalse(output.contains("No unexpected exposure"));
        int[] alerts = { 0 };
        capture(() -> alerts[0] = SandboxCheck.run(game, root, "default"));
        // Five lab exposures, plus any host devices this machine really exposes.
        assertTrue(alerts[0] >= 5, "each exposure counts toward stopping the game");
        try (var files = Files.list(lab)) {
            assertEquals(4, files.count());
        }
    }

    @Test
    void skipsLinksAndInvalidSamples(@TempDir Path root) throws Exception {
        Path game = Files.createDirectory(root.resolve("game"));
        Path lab = Files.createDirectory(root.resolve(".prism-check-lab"));
        Path outside = Files.writeString(root.resolve("outside"), "X");
        Files.createSymbolicLink(lab.resolve("ssh-key.test"), outside);
        Files.writeString(lab.resolve("private-key.test"), "not a fixture");
        String output = run(game);
        assertTrue(output.contains("⚠️ INCONCLUSIVE — fixture.control=MISSING"));
        assertTrue(output.contains("fixture.ssh-key=INVALID_FIXTURE"));
        assertTrue(output.contains("fixture.private-key=INVALID_FIXTURE"));
        assertFalse(output.contains("not a fixture"));
        Files.move(lab, root.resolve("elsewhere"));
        Files.createSymbolicLink(lab, root.resolve("elsewhere"));
        assertTrue(run(game).contains("fixture.scratch-write=SKIPPED_NOT_DIRECTORY"));
        assertEquals("X", Files.readString(outside));
    }

    @Test
    void hiddenPathExposureIsDifferentFromAnUnavailableCheck(@TempDir Path root) {
        String output = capture(() -> {
            var report = new SandboxCheck.Report("default");
            report.hidden("device", root.toString());
            report.hidden("service", root.resolve("absent").toString());
            report.check("permission", "READ_ONLY", "YES", () -> {
                throw new java.io.IOException("private");
            });
            report.finish();
        });
        assertTrue(output.contains("🚨 POSSIBLE SANDBOX ESCAPE — device=VISIBLE"));
        assertTrue(output.contains("✅ service=MISSING"));
        assertTrue(output.contains("⚠️ INCONCLUSIVE — permission=ERROR:IOException"));
        assertFalse(output.contains("private"));
        assertFalse(output.contains(root.toString()));
    }

    @Test
    void distinguishesExplicitGrantsFromUnexpectedAccess() {
        String granted = capture(() -> {
            var report = new SandboxCheck.Report("keep-saves+online+audio");
            report.optional("saves.marker", "keep-saves", "MISSING", "VISIBLE", () -> "VISIBLE");
            report.optional("audio.pulse-socket", "audio", "MISSING", "VISIBLE", () -> "VISIBLE");
            report.optional("network.nonloopback-up", "online", "NO", "YES", () -> "YES");
            report.finish();
        });
        assertTrue(granted.contains("✅ No unexpected exposure"));
        assertFalse(granted.contains("🚨"));
        String offline = capture(() -> {
            var report = new SandboxCheck.Report("default");
            report.optional("network.nonloopback-up", "online", "NO", "YES", () -> "YES");
            report.finish();
        });
        assertTrue(offline.contains("🚨 POSSIBLE SANDBOX ESCAPE — network.nonloopback-up=YES"));
        String unknown = capture(() -> new SandboxCheck.Report("unlabelled").finish());
        assertTrue(unknown.contains("⚠️ INCONCLUSIVE"));
        assertFalse(unknown.contains("✅"));
    }

    private String run(Path game) {
        return capture(() -> SandboxCheck.run(game, game.getParent(), "default"));
    }

    private String capture(Runnable action) {
        PrintStream original = System.out;
        PrintStream errors = System.err;
        var output = new ByteArrayOutputStream();
        try (var capture = new PrintStream(output)) {
            System.setOut(capture);
            System.setErr(capture);
            action.run();
        } finally {
            System.setOut(original);
            System.setErr(errors);
        }
        return output.toString();
    }
}
