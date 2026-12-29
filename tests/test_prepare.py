"""Run from the root with -B -I -S, using the same environment as prepare03."""
import os
from pathlib import Path
import runpy
import sys
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path.cwd()
OUT = ROOT / 'target'
VARS = ('TMPDIR', 'TEMP', 'TMP')
if sys.flags.optimize or not OUT.is_dir() or any(Path(os.environ[k]) != OUT for k in VARS):
    raise SystemExit('Set TMPDIR, TEMP and TMP to the existing repository target/')


class Prepare(unittest.TestCase):
    def run_setup(self, *version):
        # Stop exactly at the input boundary: no output file needed for this test.
        with patch.object(sys, 'argv', ['prepare03.py', *version, '--suite', 'acceptance']), \
             patch.object(tempfile, 'gettempdir', side_effect=AssertionError('implicit temp search')), \
             patch.object(Path, 'read_bytes', autospec=True, side_effect=self.stop_at_input), \
             patch.object(Path, 'mkdir') as mkdir:
            self.addCleanup(mkdir.assert_not_called)
            runpy.run_path(str(ROOT / 'tests' / 'prepare03.py'), run_name='__main__')

    def stop_at_input(self, path):
        raise ReachedInput(path.name)

    def test_explicit_version(self):
        for flag, version in [('--baseline', '02'), ('--candidate', '03.1'), ('--concept04', '04')]:
            with self.subTest(flag=flag):
                with self.assertRaises(ReachedInput) as found:
                    self.run_setup(flag)
                self.assertEqual(str(found.exception), f'Optima-Desktop-Concept-{version}.html')

    def test_allowed_without_search(self):
        with self.assertRaises(ReachedInput):
            self.run_setup()

    @unittest.skipUnless(sys.platform == 'win32', 'Windows environment boundary')
    def test_inconsistent_environment(self):
        for key in VARS:
            with self.subTest(key=key), patch.dict(os.environ, {key: str(ROOT)}):
                with self.assertRaisesRegex(SystemExit, 'target'):
                    self.run_setup()

    def test_unavailable_target(self):
        original = Path.is_dir
        with patch.object(Path, 'is_dir', lambda p: p != OUT and original(p)):
            with self.assertRaisesRegex(SystemExit, 'target'):
                self.run_setup()


class ReachedInput(Exception):
    pass


if __name__ == '__main__':
    unittest.main(verbosity=2)
