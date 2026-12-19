import contextlib
import io
import os
from pathlib import Path
import tempfile
import unittest

import host_check


class HostCheckTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.config = self.root / 'instance.cfg'

    def test_command_review_lists_keys_not_values_and_never_runs_them(self):
        sentinel = self.root / 'unexpected'
        self.config.write_text(f'[General]\nOverrideCommands=true\nPreLaunchCommand=touch {sentinel}\n'
                               'WrapperCommand=private\nOverrideJavaArgs=false\nJvmArgs=\n')
        self.assertEqual(host_check.launch_settings(self.root),
                         ['OverrideCommands', 'PreLaunchCommand', 'WrapperCommand'])
        self.assertFalse(sentinel.exists())

    def test_disabled_overrides_are_not_findings(self):
        self.config.write_text('[General]\nOverrideCommands=false\nOverrideLaunchCmd=0\nJavaPath=\n')
        self.assertEqual(host_check.launch_settings(self.root), [])

    def test_links_and_special_files_are_rejected(self):
        other = self.root / 'other'
        other.write_text('PreLoadCommand=secret')
        self.config.symlink_to(other)
        with self.assertRaises(ValueError):
            host_check.launch_settings(self.root)
        self.config.unlink()
        os.mkfifo(self.config)
        with self.assertRaises(ValueError):
            host_check.launch_settings(self.root)

    def test_limits_distinguish_unavailable_unlimited_and_finite(self):
        (self.root / 'cpu.max').write_text('max 100000\n')
        (self.root / 'memory.max').write_text('1048576\n')
        self.assertEqual(list(host_check.limits(self.root)), [
            ('cpu.max', 'max 100000', False), ('memory.max', '1048576', True),
            ('pids.max', 'unavailable', False)])

    def test_shared_namespaces_raise_alarm(self):
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            self.assertEqual(host_check.runtime(os.getpid()), 1)
        self.assertIn('🚨 SHARED pid namespace', output.getvalue())
        self.assertIn('🚨 SHARED mnt namespace', output.getvalue())


if __name__ == '__main__':
    unittest.main()
