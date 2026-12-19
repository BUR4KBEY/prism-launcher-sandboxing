#!/usr/bin/python3
"""Run prism-sandbox against a fake Prism tree and a probe that plays the part of a hostile mod.

It never starts Minecraft. It needs a Wayland session, bwrap, Xwayland and glxinfo.
Run: python3 tests/smoke.py
"""

import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile

WRAPPER = Path(__file__).resolve().parent.parent / 'prism-sandbox'

PROBE = '''#!/usr/bin/python3 -I
import os, socket, subprocess, sys
from pathlib import Path

keep, online, audio, port, abstract, host_display = sys.argv[1:]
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
assert not (prism / 'accounts.json').exists() and not (instance / 'instance.cfg').exists()
assert not (prism / 'instances/Other').exists() and not (game / 'backups/old').exists()
for path in (prism / 'assets', prism / 'libraries', instance / 'natives', Path(sys.argv[0]).parent):
    assert (path / 'input').exists() and os.statvfs(path).f_flag & os.ST_RDONLY, path
assert (game / 'saves/old').exists() == bool(int(keep))
(game / 'saves/new').write_text('saved')
(game / 'mods/change').touch()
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


def run(keep, online, audio, tcp_port, abstract):
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp) / '.local/share/PrismLauncher'
        instance = root / 'instances/Test pack'
        game = instance / 'minecraft'
        java = root / 'java/test/bin/java'
        for directory in (game / 'saves', game / 'mods', game / 'backups', instance / 'natives',
                          root / 'assets', root / 'libraries', root / 'instances/Other', java.parent):
            directory.mkdir(parents=True)
            (directory / 'input').touch()
        for file in (root / 'accounts.json', instance / 'instance.cfg', game / 'saves/old', game / 'backups/old'):
            file.touch()
        java.write_text(PROBE)
        java.chmod(0o700)
        env = dict(os.environ, HOME=tmp, INST_DIR=str(instance), INST_MC_DIR=str(game), SECRET_PROBE='marker')
        flags = [flag for flag, on in (('--keep-saves', keep), ('--online', online), ('--audio', audio)) if on]
        result = subprocess.run(
            [WRAPPER, *flags, java, str(int(keep)), str(int(online)), str(int(audio)),
             str(tcp_port), abstract, os.environ.get('DISPLAY', ':0')],
            env=env, input='stdin preserved\n', text=True, capture_output=True, timeout=60)
        print(flags or ['(defaults)'], 'exit', result.returncode)
        print(result.stdout, end='')
        if result.returncode:
            print(result.stderr, file=sys.stderr)
            raise SystemExit(1)
        assert (game / 'saves/new').exists() == keep, 'saves persistence is wrong'
        assert not (game / 'mods/change').exists(), 'a write outside saves reached the host'


def main():
    for tool in ('/usr/bin/bwrap', '/usr/bin/Xwayland', '/usr/bin/glxinfo'):
        if not os.access(tool, os.X_OK):
            raise SystemExit(f'missing {tool}')
    with socket.socket() as tcp, socket.socket(socket.AF_UNIX) as unix:
        tcp.bind(('127.0.0.1', 0))
        tcp.listen()
        abstract = f'prism-probe-{os.getpid()}'
        unix.bind('\0' + abstract)
        unix.listen()
        for keep, online, audio in ((False, False, False), (True, False, True), (False, True, False), (True, True, True)):
            run(keep, online, audio, tcp.getsockname()[1], abstract)
    print('PASS')


if __name__ == '__main__':
    main()
