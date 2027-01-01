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

    @staticmethod
    def comparison(script='compare.py'):
        import sys
        import types
        from unittest.mock import patch
        import subprocess  # Load before stubbing msvcrt on non-Windows.
        modules = {} if sys.platform == 'win32' else {'msvcrt': types.ModuleType('msvcrt')}
        with patch.dict(sys.modules, modules):
            return runpy.run_path(str(Path(__file__).with_name(script)))

    @staticmethod
    def move_sample(ns):
        log = (f'times 1 1 {[1] * 100} 31 32 33 34\n'
               f'inclusive {[ns] + [1] * 99}\n')
        return decode(log, 'move')[0]

    def test_exact_first_action_boundaries(self):
        r = self.comparison()
        key = 'first_focus_to_frame_ms'
        for a, noise, ab, ba, expected in [
            (3_500_100, 500_000, 0, 0, ['AA']),
            (3_500_100, 499_999, 500_000, 500_000, []),
            (3_500_200, 0, 500_000, 500_000, []),
            (3_500_200, 0, 500_001, 0, ['AB']),
            (3_500_200, 0, 0, 500_001, ['BA']),
            (11_000_000, 550_000, 550_000, 550_000, ['AA']),
            (11_000_000, 549_999, 550_001, 550_001, ['overall', 'AB', 'BA']),
            # A median 10,000,009.5 ns: 500,000.5 is above 5%, not equal.
            (10_000_009, 0, 500_000, 500_001, ['overall', 'BA']),
            (10_000_010, 0, 500_000, 500_001, ['BA']),
        ]:
            with self.subTest(a=a, noise=noise, ab=ab, ba=ba):
                rows = r['plan']()
                for row in rows:
                    ns = a + int(a == 10_000_009 and row['order'] == 'BA')
                    if row['stage'] == 'aa' and row['position'] == 2:
                        ns += noise
                    if row['host'] == 'B':
                        ns += ab if row['order'] == 'AB' else ba
                    row['metrics'] = self.move_sample(ns)
                for legacy in (False, True):
                    if legacy:
                        for row in rows:
                            row['metrics'] = {key: row['metrics'][key]}
                    result = r['summarize'](rows, 'wide')
                    self.assertNotIn('first_focus_to_frame_ns', result)
                    gate = result[key]['first_action_gate']
                    self.assertEqual(gate['reasons'], expected)
                    self.assertEqual(gate['veto'], bool(expected))

    def test_first_action_integer_source(self):
        r = self.comparison()
        rows = r['plan']()
        for row in rows:
            row['metrics'] = self.move_sample(3_500_200)
        sample = next(row['metrics'] for row in rows if row['stage'] == 'aa')
        self.assertEqual(sample.get('first_focus_to_frame_ns'), 3_500_200)
        sample['first_focus_to_frame_ns'] += 1
        with self.assertRaises(ValueError):
            r['summarize'](rows, 'wide')

    def test_first_action_gate(self):
        r = self.comparison()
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

    def test_move_requires_first_action_in_each_slot(self):
        runner = self.comparison()
        key = 'first_focus_to_frame_ms'
        rows = [dict(t, kind='move', route='gdi', metrics={key: 3, 'frame_ms': 5})
                for t in runner['plan']() if t['case'] == 'wide' and t['stage'] in ('aa', 'abba')]
        self.assertFalse(runner['summarize'](rows, 'wide')[key]['first_action_gate']['veto'])
        for i in (0, -1):
            for bad in ({'frame_ms': 5}, {'frame_ms': 5, 'first_focus_to_frame_ns': 3000000}):
                with self.subTest(i=i, bad=bad), self.assertRaises(ValueError):
                    runner['summarize']([dict(t, metrics=bad) if t is rows[i] else t for t in rows], 'wide')
        for row in rows:
            del row['metrics'][key]
        with self.assertRaises(ValueError):
            runner['summarize'](rows, 'wide')

    def test_historical_move_without_gate_is_descriptive_only(self):
        runner = self.comparison()
        key = 'first_focus_to_frame_ms'
        for extra in ({}, {'focus_to_frame_ms': 4}):
            sample = dict.fromkeys('first_ms second_ms setup_ms warm_ms warm_private warm_ws reset_private reset_ws'.split(), 3)
            sample.update(extra)
            rows = [dict(t, kind='move', route='gdi', metrics=sample.copy()) for t in runner['plan']()]
            stats = runner['summarize'](rows, 'wide')
            self.assertEqual(stats['first_ms']['a']['n'], 24)
            self.assertEqual(stats[key]['a']['n'], 0)
            self.assertEqual(stats[key]['first_action_gate'],
                             dict(veto=True, budget_ms=None, reasons=['insufficient_data']))
            self.assertTrue(all(key not in row['metrics'] for row in rows))
            first = next(t for t in rows if t['stage'] == 'aa' and t['case'] == 'wide')
            for k in (key, 'first_focus_to_frame_ns'):
                first['metrics'][k] = 3
                with self.assertRaises(ValueError):
                    runner['summarize'](rows, 'wide')
                del first['metrics'][k]

    def scored_metric_samples(self):
        bench = self.comparison('bench05.py')
        warm, _ = decode(f'times 1 1 {[1] * 28} 31 32 33 34\n', 'warm')
        return {'cold': dict.fromkeys(bench['CORE_METRICS'], 3), 'warm': warm,
                'move': self.move_sample(3_500_200)}

    def test_scored_metrics_reject_wrong_numeric_types(self):
        runner = self.comparison()
        samples = self.scored_metric_samples()
        for kind, keys in [('cold', ('cpu_ms', 'working_set_peak_bytes')),
                           ('warm', ('setup_ms', 'warm_private')),
                           ('move', ('focus_to_frame_ms', 'reset_ws'))]:
            rows = [dict(t, kind=kind, route='gdi', metrics=samples[kind].copy())
                    for t in runner['plan']() if t['case'] == 'wide' and t['stage'] in ('aa', 'abba')]
            for key in keys:
                invalid = (True, False, '3', [])
                if not key.endswith('_ms'):
                    invalid += (3.5,)
                for value in invalid:
                    bad = rows[:-1] + [dict(rows[-1], metrics=dict(samples[kind], **{key: value}))]
                    with self.subTest(kind=kind, key=key, value=value), self.assertRaises(ValueError):
                        runner['summarize'](bad, 'wide')

    def test_scored_modes_reject_metric_missing_in_every_slot(self):
        runner = self.comparison()
        for kind, sample in self.scored_metric_samples().items():
            rows = [dict(t, kind=kind, route='gdi', metrics=sample.copy())
                    for t in runner['plan']() if t['case'] == 'wide' and t['stage'] in ('aa', 'abba')]
            stats = runner['summarize'](rows, 'wide')
            self.assertEqual(stats, runner['summarize'](rows[::-1], 'wide'))
            for key in sample.keys() - {'first_focus_to_frame_ns'}:
                missing = {name: value for name, value in sample.items() if name != key}
                with self.subTest(kind=kind, key=key), self.assertRaises(ValueError):
                    runner['summarize']([dict(t, metrics=missing) for t in rows], 'wide')

    def test_move_mixed_precision_and_incomplete_gate(self):
        runner = self.comparison()
        ms, ns = 'first_focus_to_frame_ms', 'first_focus_to_frame_ns'
        for sample in (self.move_sample(3_500_200), {ms: 3.5002, ns: 3_500_200}):
            rows = [dict(t, kind='move', route='gdi', metrics=sample.copy())
                    for t in runner['plan']() if t['case'] == 'wide' and t['stage'] in ('aa', 'abba')]
            complete = runner['summarize'](rows, 'wide')
            self.assertFalse(complete[ms]['first_action_gate']['veto'])
            for row in rows[::2]:
                del row['metrics'][ns]
            self.assertEqual(runner['summarize'](rows[::-1], 'wide'), complete)
            rows[0]['metrics'][ms] = None
            self.assertEqual(runner['summarize'](rows, 'wide')[ms]['first_action_gate'],
                             dict(veto=True, budget_ms=None, reasons=['insufficient_data']))
            for value in (True, '3500200', 3_500_201):
                rows[1]['metrics'][ns] = value
                with self.subTest(value=value), self.assertRaises(ValueError):
                    runner['summarize'](rows, 'wide')

    def test_move_consumer_keeps_incomplete_veto(self):
        from contextlib import redirect_stdout
        import io

        r = self.comparison()
        writer = self.comparison('bench06.py')['write_summary']
        key = 'first_focus_to_frame_ms'
        rows = [dict(v, route=route, kind='move', status='ok', metrics={key: 3})
                for route in ('gdi', 'glass') for v in r['plan']()
                if v['stage'] in ('aa', 'abba')]
        rows[0]['metrics'][key] = None
        saved = {}
        r['write_json'] = lambda path, data: saved.update(data)
        with redirect_stdout(io.StringIO()):
            writer(r, rows, 'move', Path('unused'))
        case = rows[0]['case']
        incomplete = saved['gdi-' + case][key]
        self.assertIs(incomplete['first_action_gate']['veto'], True)
        self.assertIn('insufficient_data', incomplete['first_action_gate']['reasons'])
        self.assertNotIn('distinguish_threshold', incomplete)
        self.assertIn('distinguish_threshold', saved['glass-' + case][key])
        saved.clear()
        r['summarize'] = lambda group, case: {key: {}}
        with self.assertRaisesRegex(ValueError, 'first_action_gate'):
            writer(r, rows, 'move', Path('unused'))
        self.assertFalse(saved)

    def test_move_rejects_boolean_time(self):
        runner = self.comparison()
        key = 'first_focus_to_frame_ms'
        rows = [dict(t, metrics={key: 3}) for t in runner['plan']()]
        slot = next(t for t in rows if t['case'] == 'wide' and t['order'] == 'AB' and t['host'] == 'B' and t['stage'] == 'abba')
        for value in (True, False):
            for raw in ({}, {'first_focus_to_frame_ns': int(value) * 1000000}):
                slot['metrics'] = {key: value, **raw}
                with self.subTest(value=value, raw=raw), self.assertRaises(ValueError):
                    runner['summarize'](rows, 'wide')
        slot['metrics'] = {key: None}
        self.assertTrue(runner['summarize'](rows, 'wide')[key]['first_action_gate']['veto'])

    def test_archive_pair_identity(self):
        r = self.comparison()
        key = 'first_focus_to_frame_ms'
        rows = [dict(row, metrics={key: 3 if row['host'] == 'A' else 4})
                for row in r['plan']() if row['case'] == 'wide']
        original = r['summarize'](rows, 'wide')
        self.assertEqual(original[key]['first_action_gate']['reasons'], ['overall', 'AB', 'BA'])
        self.assertEqual(r['summarize'](rows[::-1], 'wide'), original)
        i = next(i for i, row in enumerate(rows) if row['stage'] == 'abba')
        for field, value in [('position', 2), ('position', True), ('host', 'B'), ('order', 'BA'),
                             ('stage', 'aa'), ('pair', 'unknown'), ('block', -1), ('case', 'min')]:
            bad = rows.copy()
            bad[i] = dict(rows[i], **{field: value})
            with self.subTest(field=field, value=value), self.assertRaises(ValueError):
                r['summarize'](bad, 'wide')
        for bad in [rows[:i] + rows[i+1:], rows + [rows[i]],
                    [rows[j-1] if v['position'] == 2 else v for j, v in enumerate(rows)]]:
            with self.subTest(size=len(bad)), self.assertRaises(ValueError):
                r['summarize'](bad, 'wide')

    def test_failed_archive_slot_with_metrics(self):
        runner = self.comparison()
        rows = [dict(t, metrics={'frame_ms': 30}) for t in runner['plan']()]
        last = rows[-1]
        case = last['case']
        self.assertEqual(last['stage'], 'abba')
        original = runner['summarize'](rows, case)
        self.assertEqual(original['frame_ms']['a']['n'], 24)
        for row in rows:
            row['status'] = 'ok'
        self.assertEqual(runner['summarize'](rows, case), original)
        for row in (last, next(t for t in rows if t['case'] == case and t['stage'] == 'aa')):
            for status in ('error', 'skipped', None, False):
                row['status'] = status
                with self.subTest(slot=row['pair'], status=status), self.assertRaisesRegex(
                        ValueError, f"{row['pair']}.*position {row['position']}"):
                    runner['summarize'](rows, case)
            row['status'] = 'ok'

    def test_legacy_failed_pair_remains_incomplete(self):
        runner = self.comparison()
        bench = self.comparison('bench05.py')
        rows = bench['make_schedule'](runner)
        for row in rows:
            row.update(status='ok', metrics=dict.fromkeys(bench['METRICS'], 3))
        bad = next(r for r in rows if r['stage'] == 'abba' and r['route'] == 'glass')
        bad['status'] = 'error'
        result = bench['summarize'](runner, rows[::-1], bad['case'], 'glass', True)
        self.assertEqual(result['runs_by_status']['error'], 1)
        self.assertEqual(result['pairs'][bad['order']]['frame_complete_pairs'], 11)
        for key in bench['CORE_METRICS']:
            metric = result['metrics'][key]
            self.assertEqual((metric['a']['n'], metric['b']['n']), (23, 23))
            self.assertIn('insufficient', metric['status'])
        self.assertEqual(bad['status'], 'error')
        self.assertEqual(bad['metrics'], dict.fromkeys(bench['METRICS'], 3))

    def test_archive_routes(self):
        runner = self.comparison()
        bench = runpy.run_path(str(Path(__file__).with_name('bench06.py')))
        rows = [dict(v, metrics={'first_focus_to_frame_ms': 3})
                for v in bench['schedule'](runner, 'move')
                if v['route'] == 'gdi' and v['case'] == 'wide']
        index = next(i for i, v in enumerate(rows) if v['stage'] == 'abba' and v['host'] == 'B')
        runner['summarize'](rows, 'wide')
        for field, value in [('route', 'glass'), ('kind', 'warm')]:
            bad = rows.copy()
            bad[index] = dict(rows[index], **{field: value})
            with self.subTest(field=field), self.assertRaises(ValueError):
                runner['summarize'](bad, 'wide')

    def test_legacy_projection(self):
        runner = self.comparison()
        bench = self.comparison('bench05.py')
        rows = bench['make_schedule'](runner)
        for row in rows:
            row.update(status='ok', metrics=dict.fromkeys(bench['METRICS'], 3 if row['route'] == 'A' else 5))
        for case in runner['FRAMES']:
            for mode in ('glass', 'gdi'):
                result = bench['summarize'](runner, rows, case, mode, True)
                self.assertEqual(result['core_metrics_missing_pairs'], [])
                with self.subTest(case=case, mode=mode):
                    self.assertEqual(bench['summarize'](runner, rows[::-1], case, mode, True), result)
                    i = next(i for i, v in enumerate(rows) if v['comparison'] == mode
                             and v['case'] == case and v['stage'] == 'abba' and v['position'] == 2)
                    for replacement in [rows[i-1], dict(rows[i], route='gdi' if mode == 'glass' else 'glass')]:
                        bad = rows.copy()
                        bad[i] = replacement
                        with self.assertRaises(ValueError):
                            bench['summarize'](runner, bad, case, mode, True)
        sample = next(row for row in rows if row['stage'] == 'abba' and row['route'] == 'glass')
        sample['route'] = 'gdi'
        with self.assertRaises(ValueError):
            bench['summarize'](runner, rows, sample['case'], 'glass', True)

    def test_cargo_additional_reports(self):
        import contextlib
        import io
        build = runpy.run_path(str(Path(__file__).with_name('build.py')))
        names = build['REQUIRED']
        summary = 'test result: ok. {} passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s\n'
        log = ''.join(f'test {name} ... ok\n' for name in names) + summary.format(len(names))
        empty = summary.format(0)
        with contextlib.redirect_stdout(io.StringIO()):
            build['verify_tests'](empty + log + empty)
            for field in ('ignored', 'failed', 'measured', 'filtered out', 'passed'):
                with self.subTest(field=field), self.assertRaises(SystemExit):
                    build['verify_tests'](log + empty.replace('0 ' + field, '1 ' + field))
            with self.assertRaises(SystemExit):
                build['verify_tests'](log + 'test result: FAILED.\n')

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
