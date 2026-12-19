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

    private String run(Path game) {
        PrintStream original = System.out;
        var output = new ByteArrayOutputStream();
        try (var capture = new PrintStream(output)) {
            System.setOut(capture);
            SandboxCheck.run(game);
        } finally {
            System.setOut(original);
        }
        return output.toString();
    }
}
