from importlib.machinery import SourceFileLoader
from importlib.util import module_from_spec, spec_from_loader
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest import mock

loader = SourceFileLoader('wrapper', str(Path(__file__).resolve().parent.parent / 'prism-sandbox'))
wrapper = module_from_spec(spec_from_loader('wrapper', loader))
loader.exec_module(wrapper)


class InstanceOptionsTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        patch = mock.patch.dict(os.environ, {'XDG_CONFIG_HOME': folder.name})
        patch.start()
        self.addCleanup(patch.stop)
        self.config = Path(folder.name) / 'prism-sandbox/instances.json'
        self.config.parent.mkdir()

    def test_missing_file_and_unknown_instance_grant_nothing(self):
        self.assertEqual(wrapper.instance_options('ATM10'), {})
        self.config.write_text('{}')
        self.assertEqual(wrapper.instance_options('ATM10'), {})

    def test_reads_the_instance_entry(self):
        entry = {'keep_saves': True, 'online': False, 'audio': True}
        self.config.write_text(json.dumps({'ATM10': entry, 'Other': {**entry, 'online': True}}))
        self.assertEqual(wrapper.instance_options('ATM10'), entry)

    def test_unexpected_content_refuses_to_launch(self):
        for raw in ('not json', '[]', '{"ATM10": true}', '{"ATM10": {"online": true}}',
                    '{"ATM10": {"keep_saves": false, "online": 1, "audio": false}}',
                    '{"ATM10": {"keep_saves": false, "online": false, "audio": false, "extra": false}}',
                    '{"Other": {"online": "yes"}}'):
            with self.subTest(raw=raw):
                self.config.write_text(raw)
                with self.assertRaises(SystemExit):
                    wrapper.instance_options('ATM10')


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
