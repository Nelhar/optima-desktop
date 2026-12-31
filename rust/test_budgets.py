"""Synthetic boundary tests only; never start a Windows client."""
import json
from pathlib import Path
import subprocess
import sys
import unittest


def evaluate(record):
    p = subprocess.run([sys.executable, '-I', '-B', '-S', '-X', 'utf8',
                        str(Path(__file__).with_name('budgets.py'))],
                       input=json.dumps(record), text=True, capture_output=True, check=False)
    if not p.stdout:
        raise AssertionError(p.stderr)
    return p.returncode, json.loads(p.stdout)


def boundary():
    return dict(scope='visible-v1', idle_ws_bytes=[50 << 20, 50 << 20],
                active_ws_bytes=100 << 20, private_bytes=30 << 20,
                idle_cpu_ppm=[1000, 1000], first_visible_ns=100_000_000,
                reaction_ns=[16_000_000] * 95 + [19_000_000] * 5)


class Budgets(unittest.TestCase):
    def test_exact_limits_and_nearest_rank(self):
        code, result = evaluate(boundary())
        self.assertEqual((code, result['status']), (0, 'within'))
        self.assertEqual(result['metrics']['reaction_ns']['value'], 16_000_000)

    def test_over_by_one(self):
        for field in ('idle_ws_bytes', 'active_ws_bytes', 'private_bytes', 'idle_cpu_ppm',
                      'first_visible_ns', 'reaction_ns'):
            with self.subTest(field=field):
                row = boundary()
                if isinstance(row[field], list):
                    row[field][94 if field == 'reaction_ns' else 1] += 1
                else:
                    row[field] += 1
                code, result = evaluate(row)
                self.assertEqual((code, result['metrics'][field]['status']), (1, 'over'))

    def test_duplicate_fields_invalid_not_over(self):
        p = subprocess.run([sys.executable, '-I', '-B', '-S', '-X', 'utf8',
                            str(Path(__file__).with_name('budgets.py'))],
                           input='{"private_bytes":1,"private_bytes":2}', text=True, capture_output=True)
        self.assertIn('duplicate field', p.stderr)
        self.assertEqual(p.returncode, 3)

    def test_hidden_or_incomplete_is_not_a_pass(self):
        for change in (dict(scope='hidden'), dict(idle_cpu_ppm=[0]), dict(private_bytes=None),
                       dict(reaction_ns=[1] * 99), dict(first_visible_ns=True),
                       dict(active_ws_bytes=0), dict(idle_ws_bytes=[-1, 1])):
            with self.subTest(change=change):
                code, result = evaluate(boundary() | change)
                self.assertEqual((code, result['status']), (2, 'not_measured'))
                if 'scope' in change:
                    self.assertEqual([m['status'] for m in result['metrics'].values()],
                                     ['not_measured'] * 6)
