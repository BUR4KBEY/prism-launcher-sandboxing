#!/usr/bin/python3
"""Run prism-sandbox against a fake Prism tree and a probe that plays the part of a hostile mod.

It never starts Minecraft. It needs a Wayland session, bwrap, Xwayland and glxinfo.
Run: python3 tests/smoke.py
"""

from itertools import product
import json
import os
from pathlib import Path
import signal
import socket
import subprocess
import sys
import tempfile

WRAPPER = Path(__file__).resolve().parent.parent / 'prism-sandbox'

PROBE = '''#!/usr/bin/python3 -I
import ctypes, os, socket, subprocess, sys
from pathlib import Path

keep, online, audio, port, abstract, host_display, pid_namespace = sys.argv[1:]
prism = Path.home() / '.local/share/PrismLauncher'
game = Path.cwd()
instance = game.parent

assert sys.stdin.readline() == 'stdin preserved\\n'
assert 'SECRET_PROBE' not in os.environ and 'DBUS_SESSION_BUS_ADDRESS' not in os.environ
flags = [name for name, value in zip(('keep-saves', 'online', 'audio'), (keep, online, audio)) if int(value)]
assert os.environ['PRISM_SANDBOX_MODE'] == ('+'.join(flags) or 'default')
assert os.environ['DISPLAY'] == ':99' and 'WAYLAND_DISPLAY' not in os.environ
assert not Path('/run/user').exists() and not Path('/run/game/wayland').exists()
assert not Path('/tmp/.X11-unix/X' + host_display[1:]).exists() or host_display == ':99'
assert os.readlink('/proc/self/ns/pid') != pid_namespace, 'shared PID namespace'
# Ask the fresh test X server about selection ownership only. Never request clipboard data.
x = ctypes.CDLL('libX11.so.6')
x.XOpenDisplay.restype = ctypes.c_void_p
display = ctypes.c_void_p(x.XOpenDisplay(None))
assert display.value, 'cannot open isolated display'
x.XInternAtom.restype = x.XGetSelectionOwner.restype = ctypes.c_ulong
for selection in (b'CLIPBOARD', b'PRIMARY'):
    atom = ctypes.c_ulong(x.XInternAtom(display, selection, False))
    assert not x.XGetSelectionOwner(display, atom), 'unexpected selection owner on fresh Xwayland'
x.XCloseDisplay(display)
print('    separate PID namespace; no clipboard or primary selection owner')
assert not (prism / 'accounts.json').exists() and not (instance / 'instance.cfg').exists()
assert not (prism / 'instances/Other').exists() and not (game / 'backups/old').exists()
assert not (Path.home() / 'Documents/input').exists()
assert not (Path.home() / '.prism-check-lab').exists()
assert not (Path.home() / '.config/autostart/input').exists()
assert not (Path.home() / 'media/input').exists()
for path in (prism / 'assets', prism / 'libraries', instance / 'natives', Path(sys.argv[0]).parent):
    assert (path / 'input').exists() and os.statvfs(path).f_flag & os.ST_RDONLY, path
assert (game / 'saves/old').exists() == bool(int(keep))
(game / 'saves/new').write_text('saved')
(game / 'mods/change').touch()
# Truncate a disposable fixture in the overlay and prove the host copy survives.
(game / 'docs/input').write_bytes(b'')
assert not (game / 'docs/input').stat().st_size
(game / 'config/new').touch()
(game / 'options.txt').write_text('fullscreen:true\\n')
(game / 'servers.dat').write_bytes(b'servers')
(game / 'shaderpacks').mkdir()
(game / 'shaderpacks/pack.zip.txt').write_text('shader options')
(game / 'config/sub').mkdir()
(game / 'config/sub/setting.toml').write_text('setting')
# Links to host files must not be followed when settings are copied back.
os.symlink(Path.home() / 'Documents/input', game / 'config/leak')
# Deleting a setting is not copied back, so the host keeps config/input.
(game / 'config/input').unlink()
assert Path('/run/game/pulse/native').is_socket() == bool(int(audio))
if int(audio):
    subprocess.run(['/usr/bin/pactl', 'info'], stdout=subprocess.DEVNULL, check=True, timeout=5)
with socket.socket(socket.AF_UNIX) as s:
    assert s.connect_ex('\\0' + abstract) != 0
with socket.socket() as s:
    s.settimeout(1)
    assert (s.connect_ex(('127.0.0.1', int(port))) == 0) == bool(int(online))
info = subprocess.check_output(['/usr/bin/glxinfo', '-B'], text=True, timeout=10)
assert 'direct rendering: Yes' in info, info
print('   ', [l.strip() for l in info.splitlines() if 'OpenGL renderer' in l])
'''

BREAKER_PROBE = '''#!/usr/bin/python3 -I
import ctypes, sys
print('JAVA STARTED', flush=True)
if sys.argv[1] == 'ptrace':
    ctypes.CDLL(None).syscall(101, 0, 0, 0, 0)
'''


def breaker():
    """A weakened wrapper must not start Java, and a forbidden system call must kill it."""
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp)
        root = home / '.local/share/PrismLauncher'
        instance = root / 'instances/Test pack'
        java = root / 'java/test/bin/java'
        for directory in (instance / 'minecraft', root / 'assets', root / 'libraries', java.parent):
            directory.mkdir(parents=True)
        java.write_text(BREAKER_PROBE)
        java.chmod(0o700)
        source = WRAPPER.read_text()
        assert "'--clearenv'," in source
        weak = home / 'weak-wrapper'
        weak.write_text(source.replace("'--clearenv',", ''))
        weak.chmod(0o700)
        env = dict(os.environ, HOME=tmp, XDG_CONFIG_HOME=str(home / '.config'), INST_DIR=str(instance),
                   INST_MC_DIR=str(instance / 'minecraft'))
        for wrapper, call, code, message, started in ((weak, 'none', 1, 'self-check failed', False),
                                                      (WRAPPER, 'ptrace', 128 + signal.SIGSYS, 'CIRCUIT BREAKER', True)):
            result = subprocess.run([wrapper, java, call], env=env, stdin=subprocess.DEVNULL,
                                    capture_output=True, text=True, timeout=60)
            print(f'breaker: {wrapper.name} {call} exit', result.returncode)
            assert result.returncode == code and message in result.stderr, result.stderr
            assert ('JAVA STARTED' in result.stdout) == started, result.stdout


def run(keep, online, audio, tcp_port, abstract):
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp) / '.local/share/PrismLauncher'
        instance = root / 'instances/Test pack'
        game = instance / 'minecraft'
        java = root / 'java/test/bin/java'
        home = Path(tmp)
        for directory in (game / 'saves', game / 'mods', game / 'backups', game / 'docs', game / 'config',
                          instance / 'natives', root / 'assets', root / 'libraries', root / 'instances/Other',
                          home / 'Documents', home / 'media', home / '.config/autostart', home / '.prism-check-lab',
                          java.parent):
            directory.mkdir(parents=True)
            (directory / 'input').write_bytes(b'host control')
        for file in (root / 'accounts.json', instance / 'instance.cfg', game / 'saves/old', game / 'backups/old'):
            file.touch()
        java.write_text(PROBE)
        java.chmod(0o700)
        # Without an entry the wrapper grants all three.
        config = home / '.config/prism-sandbox/instances.json'
        config.parent.mkdir()
        config.write_text(json.dumps({instance.name: dict(keep_saves=keep, online=online, audio=audio)}))

        def snapshot():
            files = {}
            for path in home.rglob('*'):
                assert not path.is_symlink(), 'unexpected link in test tree'
                if path.is_file():
                    files[path.relative_to(home)] = path.read_bytes()
            return files

        expected = snapshot()
        # Game and mod settings persist in every mode. mods/change and the
        # truncated docs/input do not.
        for path, content in (('options.txt', b'fullscreen:true\n'), ('servers.dat', b'servers'),
                              ('shaderpacks/pack.zip.txt', b'shader options'), ('config/new', b''),
                              ('config/sub/setting.toml', b'setting')):
            expected[(game / path).relative_to(home)] = content
        if keep:
            expected[(game / 'saves/new').relative_to(home)] = b'saved'
        env = dict(os.environ, HOME=tmp, XDG_CONFIG_HOME=str(home / '.config'), INST_DIR=str(instance),
                   INST_MC_DIR=str(game), SECRET_PROBE='marker')
        result = subprocess.run(
            [WRAPPER, java, str(int(keep)), str(int(online)), str(int(audio)),
             str(tcp_port), abstract, os.environ.get('DISPLAY', ':0'), os.readlink('/proc/self/ns/pid')],
            env=env, input='stdin preserved\n', text=True, capture_output=True, timeout=60)
        print(dict(keep_saves=keep, online=online, audio=audio), 'exit', result.returncode)
        print(result.stdout, end='')
        if result.returncode:
            print(result.stderr, file=sys.stderr)
            raise SystemExit(1)
        assert snapshot() == expected, 'unexpected host file creation, deletion or modification'
        assert 'was not saved' not in result.stderr, result.stderr
        print('    host files unchanged except game settings and explicitly retained saves')


def main():
    if not __debug__:
        raise SystemExit('assertions must be enabled')
    for tool in ('/usr/bin/bwrap', '/usr/bin/Xwayland', '/usr/bin/glxinfo', '/usr/bin/pactl'):
        if not os.access(tool, os.X_OK):
            raise SystemExit(f'missing {tool}')
    with socket.socket() as tcp, socket.socket(socket.AF_UNIX) as unix:
        tcp.bind(('127.0.0.1', 0))
        tcp.listen()
        abstract = f'prism-probe-{os.getpid()}'
        unix.bind('\0' + abstract)
        unix.listen()
        for keep, online, audio in product((False, True), repeat=3):
            run(keep, online, audio, tcp.getsockname()[1], abstract)
    breaker()
    print('PASS')


if __name__ == '__main__':
    main()
