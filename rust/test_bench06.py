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
