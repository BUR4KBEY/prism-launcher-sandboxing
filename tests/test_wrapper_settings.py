import hashlib
from importlib.machinery import SourceFileLoader
from importlib.util import module_from_spec, spec_from_loader
import json
import os
from pathlib import Path
import socket
import tempfile
import unittest
from unittest import mock
import zipfile

loader = SourceFileLoader('wrapper', str(Path(__file__).resolve().parent.parent / 'prism-sandbox'))
wrapper = module_from_spec(spec_from_loader('wrapper', loader))
loader.exec_module(wrapper)


class InstanceOptionsTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory(dir='/tmp')
        self.addCleanup(folder.cleanup)
        patch = mock.patch.dict(os.environ, {'XDG_CONFIG_HOME': folder.name})
        patch.start()
        self.addCleanup(patch.stop)
        self.config = Path(folder.name) / 'prism-sandbox/instances.json'
        self.config.parent.mkdir()

    def test_missing_file_and_unknown_instance_get_the_default_access(self):
        default = {'keep_saves': True, 'online': True, 'audio': True}
        self.assertEqual(wrapper.instance_options('ATM10'), default)
        self.config.write_text('{}')
        self.assertEqual(wrapper.instance_options('ATM10'), default)
        # Another instance's entry says nothing about this one.
        self.config.write_text(json.dumps({'Other': dict.fromkeys(default, False)}))
        self.assertEqual(wrapper.instance_options('ATM10'), default)
        self.assertEqual(wrapper.instance_options('Other'), dict.fromkeys(default, False))

    def test_reads_the_instance_entry(self):
        entry = {'keep_saves': True, 'online': False, 'audio': True}
        self.config.write_text(json.dumps({'ATM10': entry, 'Other': {**entry, 'online': True}}))
        self.assertEqual(wrapper.instance_options('ATM10'), entry)

    def policy(self, **options):
        entry = dict(keep_saves=False, online=False, audio=False, **options)
        self.config.write_text(json.dumps({'ATM10': entry}))
        return wrapper.instance_options('ATM10')

    def test_mounts_preserve_paths_and_access_modes(self):
        folder = self.config.parent / 'Custom files'
        folder.mkdir()
        mounts = [{'path': str(folder), 'writable': True}, {'path': str(self.config), 'writable': False}]
        policy = self.policy(allow=['ssh', 'wayland'], mounts=mounts)
        self.assertEqual(policy['allow'], ['ssh', 'wayland'])
        self.assertEqual(policy['mounts'], mounts)

    def test_rejects_raw_arguments_duplicate_grants_and_non_boolean_mounts(self):
        for allow in ('ssh', ['--bind'], ['ssh', 'ssh'], [False], [{}], None):
            with self.subTest(allow=allow), self.assertRaises(SystemExit):
                self.policy(allow=allow)
        mount = {'path': str(self.config), 'writable': False}
        for mounts in (None, {}, [False], [{'path': mount['path']}], [{**mount, 'writable': 1}],
                       [{**mount, 'target': '/usr'}], [{**mount, 'path': 1}]):
            with self.subTest(mounts=mounts), self.assertRaises(SystemExit):
                self.policy(mounts=mounts)
        self.config.write_text('{"ATM10":{"online":false,"keep_saves":false,"audio":false,"audio":true}}')
        with self.assertRaises(SystemExit):
            wrapper.instance_options('ATM10')

    def test_rejects_unsafe_paths_and_overlapping_mounts(self):
        root = self.config.parent
        link = root / 'link'
        link.symlink_to(root)
        fifo = root / 'fifo'
        os.mkfifo(fifo)
        prism = root / '.local/share/PrismLauncher'
        prism.mkdir(parents=True)
        (prism / 'instances').mkdir()
        paths = ['/', 'relative', '//usr', '/etc/../tmp', f'{root}/./instances.json', f'{root}/../{root.name}',
                 f'{root}/bad\nname', f'{root}/bad\x80name', f'{root}/missing', link, link / 'instances.json',
                 fifo, prism.parent, prism, prism / 'instances', '/dev', '/proc', '/sys', '/run', '/etc', '/usr',
                 '/bin', '/sbin', '/lib', '/lib64', '/usr/bin', '/etc/passwd']
        with mock.patch.dict(os.environ, HOME=str(root)):
            for path in paths:
                with self.subTest(path=path), self.assertRaises(SystemExit):
                    self.policy(mounts=[{'path': str(path), 'writable': False}])
        for pair in ((root, root), (root, self.config), (self.config, root)):
            with self.subTest(pair=pair), self.assertRaises(SystemExit):
                self.policy(mounts=[{'path': str(path), 'writable': False} for path in pair])

    def test_unexpected_content_refuses_to_launch(self):
        for raw in ('not json', '[]', '{"ATM10": true}', '{"ATM10": {"online": true}}',
                    '{"ATM10": {"keep_saves": false, "online": 1, "audio": false}}',
                    '{"ATM10": {"keep_saves": false, "online": false, "audio": false, "extra": false}}',
                    '{"Other": {"online": "yes"}}'):
            with self.subTest(raw=raw):
                self.config.write_text(raw)
                with self.assertRaises(SystemExit):
                    wrapper.instance_options('ATM10')


class FakePrism(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory(dir='/tmp')
        self.addCleanup(folder.cleanup)
        self.home = Path(folder.name)
        self.prism = self.home / '.local/share/PrismLauncher'
        self.game = self.prism / 'instances/ATM10/minecraft'
        self.java = self.prism / 'java/test/bin/java'
        for path in (self.game / 'saves', self.game / 'backups', self.java.parent, self.prism / 'libraries',
                     self.prism / 'assets', self.home / 'Documents', self.home / '.ssh'):
            path.mkdir(parents=True)
        self.enterContext(mock.patch.dict(os.environ, HOME=str(self.home), INST_DIR=str(self.game.parent),
                                          INST_MC_DIR=str(self.game), WAYLAND_DISPLAY='wayland-0',
                                          XDG_RUNTIME_DIR=str(self.home), XDG_CONFIG_HOME=str(self.home),
                                          HYPRLAND_INSTANCE_SIGNATURE=''))
        self.popen = self.enterContext(mock.patch.object(wrapper.subprocess, 'Popen'))
        self.popen.return_value.__enter__.return_value.stdout.readline.return_value = b'7\n'
        self.enterContext(mock.patch.object(wrapper.select, 'select', return_value=([1], [], [])))
        self.landlock = self.enterContext(mock.patch.object(wrapper, 'isolate_abstract_sockets'))
        self.process = self.enterContext(mock.patch.object(wrapper.subprocess, 'run'))
        self.process.return_value.returncode = 0
        (self.home / 'pulse').mkdir()
        self.pulse = self.enterContext(socket.socket(socket.AF_UNIX))
        self.pulse.bind(str(self.home / 'pulse/native'))


class LaunchTest(FakePrism):
    def test_a_new_instance_without_settings_or_saves_starts_with_the_default_access(self):
        (self.game / 'saves').rmdir()
        with mock.patch('sys.argv', ['prism-sandbox', str(self.java)]):
            self.assertEqual(wrapper.main(), 0)
        cmd = self.process.call_args.args[0]
        self.assertEqual(cmd[cmd.index('PRISM_SANDBOX_MODE') + 1], 'keep-saves+online+audio')
        self.assertEqual(cmd[cmd.index(str(self.game / 'saves')) - 1], '--bind')
        self.assertTrue((self.game / 'saves').is_dir())
        self.assertNotIn(str(self.home / '.ssh'), cmd)

    def test_without_a_sound_server_the_game_starts_silent(self):
        (self.home / 'pulse/native').unlink()
        with mock.patch('sys.argv', ['prism-sandbox', str(self.java)]), mock.patch('sys.stderr'):
            self.assertEqual(wrapper.main(), 0)
        cmd = self.process.call_args.args[0]
        self.assertEqual(cmd[cmd.index('PRISM_SANDBOX_MODE') + 1], 'keep-saves+online')
        self.assertNotIn('/run/game/pulse/native', cmd)

    def test_a_linked_saves_folder_is_refused(self):
        (self.game / 'saves').rmdir()
        for target in (self.home / 'Documents', self.home / 'missing'):
            (self.game / 'saves').symlink_to(target)
            with mock.patch('sys.argv', ['prism-sandbox', str(self.java)]), self.assertRaises(SystemExit):
                wrapper.main()
            (self.game / 'saves').unlink()
        self.assertFalse((self.home / 'missing').exists())

    def launch(self, allow, mounts=(), flags=()):
        policy = dict(keep_saves=False, online=False, audio=True, allow=allow, mounts=mounts)
        config = self.home / 'prism-sandbox/instances.json'
        config.parent.mkdir()
        config.write_text(json.dumps({'ATM10': policy}))
        with mock.patch('sys.argv', ['prism-sandbox', *flags, str(self.java)]):
            self.assertEqual(wrapper.main(), 0)
        return self.process.call_args.args[0]

    def test_standard_and_host_namespace_settings(self):
        sealed = wrapper.base_sandbox()
        self.assertIn('--unshare-all', sealed)
        self.assertIn('--dev', sealed)
        self.assertIn('--assert-userns-disabled', sealed)
        self.assertIn('--clearenv', sealed)
        shared = wrapper.base_sandbox({'devices', 'userns', 'environment', 'host_pid', 'host_uts', 'host_cgroup'})
        self.assertIn('--unshare-user', shared)
        self.assertIn('--unshare-net', shared)
        self.assertIn('--unshare-ipc', shared)
        self.assertIn('--dev-bind', shared)
        for flag in ('--dev', '--unshare-all', '--unshare-pid', '--unshare-uts', '--unshare-cgroup',
                     '--disable-userns', '--assert-userns-disabled', '--clearenv'):
            self.assertNotIn(flag, shared)

    def test_named_grants_bind_only_the_expected_files_read_only(self):
        other = self.prism / 'instances/Other'
        other.mkdir()
        accounts = self.prism / 'accounts.json'
        accounts.touch()
        browser = self.home / '.mozilla'
        browser.mkdir()
        grants = wrapper.file_grants({'accounts', 'instances', 'browsers'}, self.prism, self.game.parent, [])
        self.assertEqual(grants, {str(path): False for path in (other, accounts, browser)})
        self.assertEqual(wrapper.file_grants({'home'}, self.prism, self.game.parent, []), {str(self.home): False})

    def test_grants_do_not_disable_unrelated_protections(self):
        documents = str(self.home / 'Documents')
        cmd = self.launch(['ssh', 'wayland', 'host_ipc'], [{'path': documents, 'writable': True}], ['--online'])
        self.assertEqual(self.process.call_count, 2)
        self.landlock.assert_called_once()
        for call in self.process.call_args_list:
            args = call.args[0]
            for flag in ('--seccomp', '--disable-userns', '--clearenv', '--unshare-pid', '--unshare-uts',
                         '--unshare-cgroup', '/run/game/wayland', '/run/game/pulse/native',
                         '--overlay', 'online+audio'):
                self.assertIn(flag, args)
            self.assertNotIn('--unshare-ipc', args)
            self.assertNotIn('--unshare-net', args)
            self.assertNotIn('--share-net', args)  # Only valid with --unshare-all.
            self.assertNotIn('--unshare-all', args)
            self.assertEqual(args[args.index(str(self.game / 'saves')) - 1], '--tmpfs')
            self.assertEqual(args[args.index(str(self.game / 'backups')) - 1], '--tmpfs')
            for path, flag in ((str(self.home / '.ssh'), '--ro-bind-fd'), (documents, '--bind-fd')):
                index = args.index(path)
                self.assertEqual(args[index - 2], flag)
                self.assertIn(int(args[index - 1]), call.kwargs['pass_fds'])
        for helper in self.popen.call_args_list:
            self.assertNotIn(documents, helper.args[0])
            self.assertIn('--unshare-all', helper.args[0])
        self.assertEqual(cmd[-2:], ['--', str(self.java)])

    def test_direct_writes_do_not_grant_saves_or_disable_preflight(self):
        cmd = self.launch(['write_game', 'write_runtime', 'no_seccomp', 'session_bus', 'host_tmp'])
        self.assertEqual(self.process.call_count, 2)
        for call in self.process.call_args_list:
            self.assertNotIn('--seccomp', call.args[0])
        self.assertIn('unix:path=/run/game/bus', cmd)
        self.assertNotIn('--share-net', cmd)
        self.assertNotIn('--overlay', cmd)
        for path in (self.game, self.prism / 'libraries'):
            self.assertEqual(cmd[cmd.index(str(path), cmd.index('--bind')) - 1], '--bind')
        for name in ('saves', 'backups'):
            self.assertEqual(cmd[cmd.index(str(self.game / name)) - 1], '--tmpfs')

    def test_preflight_opt_out_keeps_seccomp_and_command_flags(self):
        cmd = self.launch(['no_self_check', 'abstract_sockets', 'backups'], flags=['--online', '--keep-saves'])
        self.process.assert_called_once()
        self.landlock.assert_not_called()
        self.assertIn('--seccomp', cmd)
        self.assertIn('--overlay', cmd)
        self.assertEqual(cmd[cmd.index(str(self.game / 'saves')) - 1], '--bind')
        self.assertNotIn(str(self.game / 'backups'), cmd)


class InstallLoaderTest(FakePrism):
    VERSION = '26.1.2.130'

    def setUp(self):
        super().setUp()
        self.libraries = self.prism / 'libraries'
        self.output = Path('net/neoforged/minecraft-client-patched/26.1.2.130/minecraft-client-patched-26.1.2.130.jar')
        self.jar = self.libraries / self.output
        self.tool = 'net.neoforged.installertools:installertools:4.0.12:fatjar'
        self.profile = {
            'minecraft': '26.1.2',
            'data': {'BINPATCH': {'client': '/data/client.lzma'},
                     'PATCHED': {'client': f'[net.neoforged:minecraft-client-patched:{self.VERSION}]'}},
            'processors': [{'sides': ['server'], 'jar': self.tool, 'classpath': [self.tool], 'args': []},
                           {'jar': self.tool, 'classpath': [self.tool], 'args': wrapper.INSTALL_STEP}],
        }
        self.components = [{'uid': 'net.minecraft', 'version': '26.1.2'},
                           {'uid': 'net.neoforged', 'version': self.VERSION}]
        self.write_files()
        # Stands in for bwrap: the install sandbox writes the jar, the game sees what is in libraries/ by then.
        self.installs, self.jar_at_start = [], []
        self.install = self.write_output
        self.process.side_effect = self.run_process

    def library(self, coordinate, content=b'library'):
        path = self.libraries / wrapper.artifact_path(coordinate)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(content)
        return {'name': coordinate, 'downloads': {'artifact': {'sha1': hashlib.sha1(content).hexdigest()}}}

    def write_files(self):
        installer = f'net.neoforged:neoforge:{self.VERSION}:installer'
        self.installer = self.libraries / wrapper.artifact_path(installer)
        self.installer.parent.mkdir(parents=True, exist_ok=True)
        with zipfile.ZipFile(self.installer, 'w') as archive:
            archive.writestr('install_profile.json', json.dumps(self.profile))
            archive.writestr('data/client.lzma', b'patches')
        metas = {f'net.neoforged/{self.VERSION}': {
                     'mainClass': wrapper.FORGE_WRAPPER,
                     'mavenFiles': [self.library(installer, self.installer.read_bytes()), self.library(self.tool)]},
                 'net.minecraft/26.1.2': {'mainJar': self.library('com.mojang:minecraft:26.1.2:client')}}
        for name, meta in metas.items():
            path = self.prism / f'meta/{name}.json'
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(json.dumps(meta))
        (self.game.parent / 'mmc-pack.json').write_text(json.dumps({'components': self.components}))

    def run_process(self, cmd, **kwargs):
        if 'PROCESS_MINECRAFT_JAR' in cmd:
            self.installs.append((cmd, kwargs))
            code, output = self.install(Path(cmd[cmd.index('--overlay') + 1])) or (0, '')
            return mock.Mock(returncode=code, stdout=output)
        self.jar_at_start.append(self.jar.exists())
        return mock.Mock(returncode=0)

    def write_output(self, upper):
        path = upper / self.output
        path.parent.mkdir(parents=True)
        path.write_bytes(b'patched')

    def start(self):
        """Returns what the wrapper printed. The game started if jar_at_start is not empty."""
        with mock.patch('sys.argv', ['prism-sandbox', str(self.java), '-Dpack.argument']), \
                mock.patch('sys.stderr') as stderr:
            self.assertEqual(wrapper.main(), 0)
        return ''.join(call.args[0] for call in stderr.write.call_args_list)

    def assert_refused(self, pattern):
        with self.assertRaisesRegex(SystemExit, pattern):
            self.start()
        self.assertEqual(self.jar_at_start, [])
        self.popen.assert_not_called()

    def files(self):
        return {path for path in self.libraries.rglob('*') if not path.is_dir() or path.is_symlink()}

    def test_a_missing_jar_is_installed_before_the_game_starts(self):
        before = self.files()
        self.assertIn('First launch of NeoForge 26.1.2.130', self.start())
        self.assertEqual(len(self.installs), 1)
        self.assertEqual(self.jar_at_start, [True, True])  # The self-check, then the game.
        self.assertEqual(self.files() - before, {self.jar})
        self.assertEqual(self.jar.read_bytes(), b'patched')
        game = self.process.call_args.args[0]
        self.assertEqual(game[game.index(str(self.libraries)) - 1], '--ro-bind')
        self.assertEqual(self.start(), '')
        self.assertEqual(len(self.installs), 1)

    def test_a_present_jar_skips_the_step(self):
        self.jar.parent.mkdir(parents=True)
        self.jar.write_bytes(b'present')
        self.assertEqual(self.start(), '')
        self.assertEqual(self.installs, [])
        self.assertEqual(self.jar.read_bytes(), b'present')

    def test_vanilla_fabric_and_a_disabled_loader_start_as_before(self):
        minecraft, neoforge = self.components
        for components in ([minecraft], [minecraft, {'uid': 'net.fabricmc.fabric-loader', 'version': '0.18.0'}],
                           [minecraft, {**neoforge, 'disabled': True}]):
            with self.subTest(components=components):
                self.components = components
                self.write_files()
                self.assertEqual(self.start(), '')
        self.assertEqual(self.installs, [])

    def test_the_install_sandbox_gets_nothing_from_the_instance(self):
        documents = str(self.home / 'Documents')
        policy = dict(keep_saves=True, online=True, audio=True, mounts=[{'path': documents, 'writable': True}],
                      allow=sorted(wrapper.ALLOW_KEYS))
        for name in ('wayland-0', 'bus'):
            (self.home / name).touch()
        config = self.home / 'prism-sandbox/instances.json'
        config.parent.mkdir()
        config.write_text(json.dumps({'ATM10': policy}))
        self.start()
        (cmd, kwargs), = self.installs
        for flag in ('--unshare-all', '--seccomp', '--clearenv', '--disable-userns', '--new-session'):
            self.assertIn(flag, cmd)
        for flag in ('--share-net', '--bind', '--bind-fd', '--ro-bind-fd', '-Dpack.argument', '/etc/resolv.conf',
                     'DISPLAY', 'WAYLAND_DISPLAY', 'PULSE_SERVER', 'DBUS_SESSION_BUS_ADDRESS'):
            self.assertNotIn(flag, cmd)
        self.assertEqual(kwargs['stdin'], wrapper.subprocess.DEVNULL)  # Prism's launch script is for the game.
        self.assertEqual(len(kwargs['pass_fds']), 1)  # Only the seccomp filter.
        # From the home folder it only sees Java and libraries/, with writes going to the overlay.
        sources = {cmd[i + 1] for i, arg in enumerate(cmd) if arg in ('--ro-bind', '--overlay-src')}
        self.assertEqual({path for path in sources if Path(path).is_relative_to(self.home)},
                         {str(self.java.parent.parent), str(self.libraries)})
        self.assertFalse(any(str(self.game.parent) in arg for arg in cmd))
        # The last /dev mount is the empty one, without GPU nodes.
        self.assertNotIn('--dev-bind', cmd[len(cmd) - 1 - cmd[::-1].index('--dev'):])

    def test_a_failed_installer_stops_the_launch_and_shows_its_output(self):
        def fail(upper):
            self.write_output(upper)
            return 1, 'java.io.IOException: broken'
        self.install = fail
        self.assert_refused('java.io.IOException: broken')
        self.assertFalse(self.jar.exists())

    def test_links_and_odd_files_from_the_installer_are_refused(self):
        secret = self.home / '.ssh/id_ed25519'
        secret.write_text('secret')

        def output(create):
            def install(upper):
                (upper / self.output.parent).mkdir(parents=True)
                create(upper / self.output)
            return install

        def linked_folder(upper):
            (upper / self.output.parent.parent).mkdir(parents=True)
            (self.home / '.ssh' / self.output.name).write_text('secret')
            (upper / self.output.parent).symlink_to(self.home / '.ssh')

        before = self.files()
        for install in (output(lambda path: path.symlink_to(secret)), output(os.mkfifo), output(Path.mkdir),
                        output(lambda path: None), linked_folder):
            with self.subTest(install=install):
                self.install = install
                self.assert_refused('Cannot install NeoForge')
                self.assertEqual(self.files(), before)

    def test_unexpected_files_from_the_installer_are_not_copied(self):
        def install(upper):
            self.write_output(upper)
            (upper / 'com').mkdir()
            (upper / 'com/evil.jar').touch()
            (upper / self.output).with_name('evil.jar').touch()
            (upper / wrapper.artifact_path(self.tool)).parent.mkdir(parents=True)
            (upper / wrapper.artifact_path(self.tool)).write_bytes(b'evil')
        self.install = install
        before = self.files()
        self.start()
        self.assertEqual(self.files() - before, {self.jar})
        self.assertEqual((self.libraries / wrapper.artifact_path(self.tool)).read_bytes(), b'library')

    def test_an_output_that_appears_during_the_install_is_kept(self):
        def install(upper):
            self.write_output(upper)
            self.jar.parent.mkdir(parents=True)
            self.jar.write_bytes(b'other launch')
        self.install = install
        self.start()
        self.assertEqual(self.jar.read_bytes(), b'other launch')
        self.assertEqual(list(self.jar.parent.iterdir()), [self.jar])

    def test_a_linked_folder_in_libraries_is_not_followed(self):
        self.jar.parent.parent.mkdir(parents=True)
        self.jar.parent.symlink_to(self.home / 'Documents')
        self.assert_refused('Cannot install NeoForge')
        self.assertEqual(list((self.home / 'Documents').iterdir()), [])

    def test_an_interrupted_copy_leaves_no_file(self):
        before = self.files()
        with mock.patch.object(wrapper.os, 'fsync', side_effect=OSError('disk full')):
            self.assert_refused('disk full')
        self.assertEqual(self.files(), before)

    def test_files_that_differ_from_the_official_ones_are_not_run(self):
        for name in (self.installer, self.libraries / wrapper.artifact_path(self.tool),
                     self.libraries / wrapper.artifact_path('com.mojang:minecraft:26.1.2:client')):
            with self.subTest(name=name.name):
                self.write_files()
                with open(name, 'ab') as stream:
                    stream.write(b'changed')
                self.assert_refused('not the official file')
        self.assertEqual(self.installs, [])

    def test_a_fake_installer_never_leads_to_the_workaround(self):
        # The workaround runs the installer without the sandbox.
        self.profile['processors'] = []
        with zipfile.ZipFile(self.installer, 'w') as archive:
            archive.writestr('install_profile.json', json.dumps(self.profile))
        self.assert_refused('not the official file')
        self.installer.write_bytes(b'not a zip')
        self.assert_refused('not the official file')

    def test_malformed_versions_are_not_used_in_a_path(self):
        # A path built from this version would reach a valid metadata file.
        reachable = f'../net.neoforged/{self.VERSION}'
        self.assertTrue((self.prism / f'meta/net.neoforged/{reachable}.json').exists())
        for version in (reachable, '..', '.', '', '/etc/passwd', '-jar', '26..1', '26.1.2.130\n', '26.1\0',
                        '２６.1', 'a' * 101, None, 26, ['26.1.2.130']):
            with self.subTest(version=version):
                self.components[1]['version'] = version
                self.write_files()
                self.assertIn('unexpected version', self.start())
        self.assertEqual(self.installs, [])
        for version in ('26.1.2.130', '26.4.1.5-beta', '26.1.0.0-alpha.1+snapshot-1', '0.25w14craftmine.5-beta'):
            self.assertEqual(wrapper.coordinate_part(version), version)

    def test_an_unsupported_installer_prints_the_workaround_until_it_is_installed(self):
        step = self.profile['processors'][1]
        download = {**step, 'args': ['--task', 'DOWNLOAD_MOJMAPS']}
        for processors in ([download, step], [download], [{**step, 'args': [*step['args'], '--extra']}], []):
            with self.subTest(processors=processors):
                self.profile['processors'] = processors
                self.write_files()
                self.jar_at_start.clear()
                self.assertIn('create an empty instance', self.start())
                self.assertEqual(self.jar_at_start, [False, False])
        self.assertEqual(self.installs, [])
        self.jar.parent.mkdir(parents=True)
        self.jar.touch()
        self.assertEqual(self.start(), '')


class KeepSettingsTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.upper, self.game, self.host = self.root / 'upper', self.root / 'game', self.root / 'host'
        for path in (self.upper, self.game, self.host):
            path.mkdir()
        self.secret = self.host / 'id_ed25519'
        self.secret.write_text('secret')

    def write(self, relative, text):
        path = self.upper / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)

    def keep(self):
        with mock.patch('sys.stderr'):
            wrapper.keep_settings(self.upper, self.game)

    def test_copies_settings_and_nothing_else(self):
        (self.game / 'options.txt').write_text('old')
        kept = {'options.txt': 'fullscreen:true', 'servers.dat': 'servers', 'config/oculus.properties': 'shader',
                'config/jei/jei-client.ini': 'jei', 'shaderpacks/BSL.zip.txt': 'options'}
        for relative, text in kept.items():
            self.write(relative, text)
        for relative in ('mods/evil.jar', 'kubejs/startup_scripts/evil.js', 'logs/latest.log',
                         'shaderpacks/BSL.zip', 'shaderpacks/sub/options.txt', 'options.txt.bak'):
            self.write(relative, 'discard')
        self.keep()
        found = {str(path.relative_to(self.game)): path.read_text()
                 for path in self.game.rglob('*') if path.is_file()}
        self.assertEqual(found, kept)

    def test_does_not_copy_a_link_the_game_made(self):
        (self.upper / 'config').mkdir()
        (self.upper / 'config/leak.json').symlink_to(self.secret)
        (self.upper / 'servers.dat').symlink_to(self.secret)
        (self.upper / 'config/linked').symlink_to(self.host, target_is_directory=True)
        self.keep()
        self.assertEqual(list(self.game.iterdir()), [])

    def test_does_not_write_through_links_in_the_instance(self):
        self.write('options.txt', 'game')
        self.write('config/sub/a.toml', 'game')
        (self.game / 'options.txt').symlink_to(self.secret)
        (self.game / 'config').symlink_to(self.host, target_is_directory=True)
        self.keep()
        self.assertEqual(self.secret.read_text(), 'secret')
        self.assertEqual(sorted(path.name for path in self.host.iterdir()), ['id_ed25519'])
        self.assertFalse((self.game / 'options.txt').is_symlink())
        self.assertEqual((self.game / 'options.txt').read_text(), 'game')

    def test_a_hard_link_in_the_instance_is_replaced_not_written_through(self):
        self.write('servers.dat', 'game')
        os.link(self.secret, self.game / 'servers.dat')
        self.keep()
        self.assertEqual(self.secret.read_text(), 'secret')
        self.assertEqual((self.game / 'servers.dat').read_text(), 'game')


if __name__ == '__main__':
    unittest.main()
