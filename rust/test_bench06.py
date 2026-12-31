"""Offline decoder tests. No Win32 calls or binaries required."""
from pathlib import Path
import runpy
import unittest


decode = runpy.run_path(str(Path(__file__).with_name('bench06.py')))['decode']
START = 'start registered window controls ready dib'
TEXT = 'write format glyphs'
DESK = 'before_target target bound bound background'
END = 'children copy captured closed'


def trace(names):
    return ''.join(f'point {name} {i} 4096 8192\n' for i, name in enumerate(names))


class Trace07(unittest.TestCase):
    def test_x64_counters(self):
        opts = dict(control='07', route='gdi', case='wide')
        log = trace(f'{START} background {END}'.split())
        for field in ('4096', '8192'):
            for value in ('0', str(2**64 - 1)):
                decode(log.replace(field, value, 1), 'trace', **opts)
            for value in ('-1', '+1', str(2**64), '1_2', '１２', '1.0'):
                with self.subTest(field=field, value=value), self.assertRaises(ValueError):
                    decode(log.replace(field, value, 1), 'trace', **opts)

    def test_first_action_gate(self):
        import sys
        import types
        from unittest.mock import patch
        import subprocess  # Load before stubbing msvcrt on non-Windows.
        modules = {} if sys.platform == 'win32' else {'msvcrt': types.ModuleType('msvcrt')}
        with patch.dict(sys.modules, modules):
            r = runpy.run_path(str(Path(__file__).with_name('compare.py')))
        for a, noise, ab, ba, veto in [(10, 2, 1, 1, True), (10, .5, 0, 0, True),
                                      (10, 0, .5, .5, False), (10, 0, .6, -.6, True),
                                      (10, 0, -.6, .6, True), (20, 0, .8, .8, False)]:
            rows = r['plan']()
            metric = 'first_focus_to_frame_ms'
            for row in rows:
                delta = (noise if row['stage'] == 'aa' and row['position'] == 2 else
                         (ab if row['order'] == 'AB' else ba) if row['host'] == 'B' else 0)
                row['metrics'] = {metric: a + delta}
            result = r['summarize'](rows, 'wide')[metric]
            self.assertIn('first_action_gate', result)
            self.assertEqual(result['first_action_gate']['veto'], veto)
            self.assertEqual(result['first_action_gate']['budget_ms'], max(.5, .05 * a))
            if noise == 2:
                self.assertEqual(result['status'], 'not_distinguished_in_both_orders')

    def test_exact_sequences(self):
        for case, buttons in [('wide', 6), ('min', 4)]:
            for route, late in [('gdi', False), ('glass', False), ('glass', True)]:
                middle = 'background'
                if route == 'glass':
                    layout = f'{DESK} {TEXT}' if late else f'{TEXT} {DESK}'
                    middle = f'd2d {layout} before_target target' + ' bound' * buttons
                tags = f'{START} {middle} {END}'.split()
                opts = dict(control='07', route=route, case=case, late_text=late)
                with self.subTest(**opts):
                    log = trace(tags)
                    self.assertEqual([p[0] for p in decode(log, 'trace', **opts)[1]], tags)
                    for i in range(len(tags)):
                        for n in (0, 2):
                            changed = tags[:i] + [tags[i]] * n + tags[i+1:]
                            with self.assertRaises(ValueError, msg=f'{i}: {tags[i]} x{n}'):
                                decode(trace(changed), 'trace', **opts)
                        if i and tags[i] != tags[i-1]:
                            changed = tags.copy()
                            changed[i-1], changed[i] = tags[i], tags[i-1]
                            with self.assertRaises(ValueError):
                                decode(trace(changed), 'trace', **opts)
                    with self.assertRaises(ValueError):
                        decode(log.replace('ready 4 ', 'ready 1 '), 'trace', **opts)
                    if route == 'glass':
                        with self.assertRaises(ValueError):
                            decode(log, 'trace', **dict(opts, late_text=not late))
                        with self.assertRaises(ValueError):
                            decode(log, 'trace', **dict(opts, route='gdi'))

    def test_legacy_requires_explicit_control(self):
        old = trace('start ready dib background children copy captured closed'.split())
        for control in ('05', '06'):
            self.assertEqual(len(decode(old, 'trace', control=control)[1]), 8)
        with self.assertRaises(ValueError):
            decode(old, 'trace')
        with self.assertRaises(ValueError):
            decode(old, 'trace', control='07', route='gdi', case='wide')


if __name__ == '__main__':
    unittest.main()
