#!/usr/bin/python3 -I
"""Check a Prism instance before launch, or a running game's isolation from the host."""

import argparse
import os
from pathlib import Path
import stat


COMMANDS = {'PreLoadCommand', 'PreLaunchCommand', 'WrapperCommand', 'PostExitCommand', 'JavaPath', 'JvmArgs'}
OVERRIDES = {'OverrideCommands', 'OverrideLaunchCmd', 'OverrideJavaLocation', 'OverrideJavaArgs'}


def launch_settings(instance):
    # Untrusted pack input: never follow a config link, block on a FIFO or print command values.
    config = instance / 'instance.cfg'
    if instance.is_symlink() or not stat.S_ISREG(config.lstat().st_mode):
        raise ValueError('expected a regular instance.cfg in a real instance directory')
    with os.fdopen(os.open(config, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK), 'rb') as stream:
        data = stream.read(1024 * 1024 + 1)
    if not data or len(data) > 1024 * 1024 or b'\0' in data:
        raise ValueError('invalid or oversized instance.cfg')
    findings = set()
    assignments = 0
    for line in data.decode('utf-8-sig').splitlines():
        line = line.strip()
        if not line or line.startswith(('#', ';', '[')):
            continue
        key, sep, value = line.partition('=')
        key = key.strip()
        if not sep or not key:
            raise ValueError('malformed instance.cfg')
        assignments += 1
        value = value.strip().strip('"')
        if (key in COMMANDS and value) or (key in OVERRIDES and value.lower() not in ('', 'false', '0')):
            findings.add(key)
    if not assignments:
        raise ValueError('no settings in instance.cfg')
    return sorted(findings)


def limits(group):
    for name in ('cpu.max', 'memory.max', 'pids.max'):
        try:
            value = (group / name).read_text().strip()
        except FileNotFoundError:
            value = 'unavailable'
        yield name, value, value.split()[0].isdigit()


def runtime(pid):
    process = Path('/proc') / str(pid)
    if pid <= 0 or process.stat().st_uid != os.getuid():
        raise ValueError('choose your own running game process')
    # Read only kernel metadata for the supplied PID, never its arguments or environment.
    isolated = True
    for namespace in ('pid', 'mnt'):
        shared = (process / 'ns' / namespace).samefile(Path('/proc/self/ns') / namespace)
        print('🚨 SHARED' if shared else '✅ separate', namespace, 'namespace')
        isolated &= not shared
    path = next((line[3:] for line in (process / 'cgroup').read_text().splitlines() if line.startswith('0::/')), None)
    if not path or '..' in Path(path).parts:
        raise ValueError('cannot determine cgroup v2 limits')
    for name, value, capped in limits(Path('/sys/fs/cgroup') / path.lstrip('/')):
        print('✅' if capped else '⚠️', name, value)
    # prlimit can be refused across user namespaces; procfs also reports the soft limit.
    entry = next(line for line in (process / 'limits').read_text().splitlines() if line.startswith('Max file size'))
    size = entry.split()[3]
    print('⚠️ no per-file size limit' if size == 'unlimited' else f'Per-file limit: {size} bytes')
    print('Limits apply to the current group or file, not necessarily just the game. Check storage quotas separately.')
    return 0 if isolated else 1


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    target = parser.add_mutually_exclusive_group(required=True)
    target.add_argument('--instance', type=Path, help='instance directory containing instance.cfg')
    target.add_argument('--pid', type=int, help='host PID of the game JVM')
    args = parser.parse_args()
    try:
        if args.pid is not None:
            return runtime(args.pid)
        findings = launch_settings(args.instance)
        if findings:
            print('⚠️ Review before launching:', ', '.join(findings))
            return 1
        print('✅ No known launch overrides found. Check global Prism settings separately.')
        return 0
    except (OSError, ValueError) as error:
        print('⚠️ INCONCLUSIVE:', type(error).__name__)
        return 2


if __name__ == '__main__':
    raise SystemExit(main())
