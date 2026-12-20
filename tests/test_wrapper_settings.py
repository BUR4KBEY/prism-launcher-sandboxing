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


class SettingsFileTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)
        self.options = self.folder / 'options.txt'

    def test_creates_a_missing_file_and_keeps_an_existing_one(self):
        self.assertEqual(wrapper.settings_file(self.options), str(self.options))
        self.assertEqual(self.options.read_bytes(), b'')
        self.options.write_text('fullscreen:true\n')
        wrapper.settings_file(self.options)
        self.assertEqual(self.options.read_text(), 'fullscreen:true\n')

    def test_refuses_links_that_would_bind_another_file(self):
        target = self.folder / 'bashrc'
        target.write_text('host')
        for name, make in (('symlink', lambda path: path.symlink_to(target)),
                           ('dangling symlink', lambda path: path.symlink_to(self.folder / 'gone')),
                           ('hard link', lambda path: path.hardlink_to(target)),
                           ('directory', Path.mkdir)):
            with self.subTest(name):
                options = self.folder / name / 'options.txt'
                options.parent.mkdir()
                make(options)
                with self.assertRaises(SystemExit):
                    wrapper.settings_file(options)
        self.assertEqual(target.read_text(), 'host')
        self.assertFalse((self.folder / 'gone').exists())


if __name__ == '__main__':
    unittest.main()
