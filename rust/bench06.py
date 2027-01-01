"""Paired comparison of hidden frame hosts; protocol: docs/native-06.md."""
import argparse
from contextlib import ExitStack
import ctypes
import hashlib
import json
import os
from pathlib import Path
import re
import runpy
import secrets
from statistics import median
import sys

BASE = '40aabd50c63e:81025e5d14a252064d8cb0f88106c9b05b4ac916ef44bbee4a83887fff286a83'
BASE06 = '2d54a4b89e6e:2445f316c8c72bf4af10e8aedd0545624ebdc0efec4f0724358298f5489f0be4'
BASE07 = '19dc9cebac28:8891babcec471a0eee41f1781a81fc16fa45d3df45a6a80d403e4f2294b40261'


def executable(target, spec, probe):
    fields = spec.split(':')
    if len(fields) != 2 + int(probe) or not re.fullmatch('[a-f0-9]{64}', fields[-1]) or not all(
            re.fullmatch('[a-f0-9]{12}', key) for key in fields[:-1]):
        raise ValueError('Expected [probe:]cache:sha256')
    if probe:
        target = target / ('probe06-' + fields[0]) / 'target'
    return target / ('rust-' + fields[-2]) / ('checks-' + fields[-1] + '.exe'), fields[-1]


def trace07(route, case, late_text):
    # Derive the contract from the planned scene, never from observed markers.
    if route not in ('glass', 'gdi') or case not in ('wide', 'min'):
        raise ValueError('Missing trace scenario')
    tags = 'start registered window controls ready dib'.split()
    if route == 'gdi':
        tags.append('background')
    else:
        text = ['write', 'format', 'glyphs']
        panels = ['before_target', 'target', 'bound', 'bound', 'background']
        tags.append('d2d')
        # Only offline replay of the discarded Draw experiment uses late_text.
        tags.extend(panels + text if late_text else text + panels)
        tags.extend(['before_target', 'target'])
        tags.extend(['bound'] * (6 if case == 'wide' else 4))
    return tags + ['children', 'copy', 'captured', 'closed']


def memory_x64(token):
    if not re.fullmatch(r'[0-9]{1,20}', token) or int(token) >= 1 << 64:
        raise ValueError('Invalid x64 memory counter')
    return int(token)


def decode(log, kind, *, control=None, route=None, case=None, late_text=False):
    if kind in ('warm', 'move'):
        extra = {}
        if kind == 'move':
            log, _, line = log.partition('inclusive ')
            if not re.fullmatch(r'\[\d+(?:, \d+){99}\]\n', line):
                raise ValueError('Missing inclusive timing')
            inclusive = json.loads(line)
            extra['first_focus_to_frame_ns'] = inclusive[0]  # Exact source for the gate.
            extra['first_focus_to_frame_ms'] = inclusive[0]/1_000_000
            extra['focus_to_frame_ms'] = median(inclusive[4:])/1e6
        m = re.fullmatch(r'times (\d+) (\d+) (\[\d+(?:, \d+)*\]) (\d+) (\d+) (\d+) (\d+)\n', log)
        if not m:
            raise ValueError('Missing warm sample or unexpected diagnostic')
        values = json.loads(m[3])
        if len(values) != (100 if kind == 'move' else 28):
            raise ValueError('Wrong number of captures')
        if not all(int(n) > 0 for n in (m[1], m[2], *values, *m.groups()[3:])):
            raise ValueError('Nonpositive time')
        if kind == 'move' and any(total < part for total, part in zip(inclusive, values, strict=True)):
            raise ValueError('Capture outside focus interval')
        return {**extra, 'setup_ms': int(m[1])/1e6, 'first_ms': int(m[2])/1e6,
                'second_ms': values[0]/1e6, 'warm_ms': median(values[4:])/1e6,
                'warm_private': memory_x64(m[4]), 'warm_ws': memory_x64(m[5]),
                'reset_private': memory_x64(m[6]), 'reset_ws': memory_x64(m[7])}, values
    if kind == 'trace':
        points = []
        for line in log.splitlines():
            tag, name, ns, private, ws = line.split()
            if tag != 'point':
                raise ValueError(line)
            points.append([name, int(ns), memory_x64(private), memory_x64(ws)])
        if control == '07':
            if [x[0] for x in points] != trace07(route, case, late_text):
                raise ValueError('Incomplete or out-of-order 07 trace')
            if points[0][1] != 0 or any(a[1] > b[1] for a, b in zip(points, points[1:])):
                raise ValueError('Invalid trace timeline')
        elif control in ('05', '06'):
            required = ['start', 'ready', 'dib', 'background', 'children', 'copy', 'captured', 'closed']
            if [x[0] for x in points if x[0] in required] != required:
                raise ValueError('Incomplete trace')
        else:
            raise ValueError('Missing trace control version')
        return {}, points
    if log:
        raise ValueError('Unexpected stderr')
    return {}, []


def schedule(runner, mode, locate_role=None):
    for route in ['gdi', 'glass']:
        for case in runner['FRAMES']:
            yield dict(route=route, case=case, host='ref', stage='reference', kind='cold')
        if mode == 'locate':
            for i in range(3):
                for case in runner['FRAMES']:
                    for kind in ['trace', 'warm']:
                        yield dict(route=route, case=case, host=locate_role, stage='locate', kind=kind, block=i)
        else:
            for row in runner['plan']():
                yield dict(row, route=route, kind=mode)


def run(b, r, api, dest, mode, paths, inputs, locate_role, control):
    checked, require = b['checked'], b['require']
    work = dest / 'work'
    work.mkdir()
    checked(work, 'dir')
    env = ctypes.create_unicode_buffer('\0'.join(f'{key}={work}' for key in sorted(r['DIR_ENV'] + ['PATH'])) + '\0')
    palette = api.palette()
    plan = list(schedule(r, mode, locate_role))
    for i, row in enumerate(plan, 1):
        prefix = '--' + row['kind'] + '-' if row['kind'] in ('trace', 'move') else '--'
        row.update(seq=i, flag=prefix + row['route'] + '-' + row['case'])
    r['write_json'](dest / 'plan.json', dict(inputs=inputs, mode=mode, plan=plan, control=control,
                                           os=list(sys.getwindowsversion()), python=sys.version))
    witnesses, rows = {}, []
    with (dest / 'raw.jsonl').open('x', encoding='utf8') as f:
        for item in plan:
            row = dict(item)
            case, route, kind = row['case'], row['route'], row['kind']
            w, h = r['FRAMES'][case]
            err = dest / f"{row['seq']:04d}.stderr"
            try:
                require(api.palette() == palette, 'Palette changed')
                n = w*h*4
                raw = r['capture'](api, paths[row['host']], row['flag'], work, env, err, n * (2 if kind == 'move' else 1), row)
                require(not any(checked(work, 'dir').iterdir()), 'Check host left files')
                row['sha256'] = hashlib.sha256(raw).hexdigest()
                if row['stage'] == 'reference':
                    b['validate'](raw, case, route, palette)
                    r['png'](dest / f'{route}-{case}.png', raw, w, h)
                    witnesses[case, route] = raw
                require(raw[:n] == witnesses[case, route], f'Different pixels: {case}/{route}')
                if kind == 'move':
                    other = raw[n:]
                    if (case, route, 'move') not in witnesses:
                        require(row['host'] == 'A', 'Need baseline first')
                        first = (8, 8, 100, 52) if case == 'wide' else (8, 222, 108, 266)
                        second = (8, 64, 100, 108) if case == 'wide' else (120, 222, 220, 266)
                        def focus(box):
                            x, y, right, bottom = box
                            return sum(other[(i*w+j)*4:(i*w+j)*4+3] == bytes(b['FOCUS'][::-1])
                                       for i in range(y, bottom) for j in range(x, right))
                        require(focus(first) < 10 and focus(second) > 50, 'Wrong second focus')
                        witnesses[case, route, 'move'] = other
                        r['png'](dest / f'{route}-{case}-202.png', other, w, h)
                    require(other == witnesses[case, route, 'move'], 'Different pixels after changing focus')
                metrics, row['diagnostics'] = decode(err.read_text(encoding='utf8'), kind,
                                                     control=control, route=route, case=case)
                if kind == 'cold':
                    measured = r['metrics'](row)
                    metrics = {k: measured[k] for k in b['CORE_METRICS']}
                    require(all(v is not None for v in metrics.values()), 'Missing process counters')
                row.update(metrics=metrics, status='ok')
                rows.append(row)
            except BaseException as e:
                row.update(status='failed', reason=str(e))
                raise
            finally:
                print(json.dumps(row), file=f, flush=True)
    require(len(rows) == len(plan) and api.palette() == palette, 'Incomplete series')
    print('Completed', len(rows), 'processes including reference')
    if mode == 'locate':
        return
    write_summary(r, rows, mode, dest)


def write_summary(r, rows, mode, dest):
    summary = {}
    for route in ['gdi', 'glass']:
        for case in r['FRAMES']:
            group = [v for v in rows if v['route'] == route and v['case'] == case]
            stats = r['summarize'](group, case)
            if mode == 'move':
                gate = stats.get('first_focus_to_frame_ms', {}).get('first_action_gate')
                r['require'](isinstance(gate, dict) and isinstance(gate.get('veto'), bool),
                             'Missing or invalid first_action_gate')
                print(route, case, 'first_action_gate', gate)
            if mode in ('warm', 'move'):
                for metric, value in stats.items():
                    if not metric.endswith('_ms') or value['status'] == 'insufficient_complete_pairs_or_zero_baseline':
                        continue
                    if value['status'] in ('higher_in_both_orders', 'lower_in_both_orders', 'repeated_regression_review_before_advancing'):
                        delta = [abs(value[k]['median']) for k in ['ab_b_minus_a', 'ba_b_minus_a']]
                        if min(abs(value['b_minus_a']), *delta) <= 0.02:
                            value['status'] = 'not_distinguished_in_both_orders'
                    value['distinguish_threshold'] = max(.02, value['distinguish_threshold'])
            summary[route + '-' + case] = stats
            for key, v in stats.items():
                print(route, case, key, v['a']['median'], v['b']['median'],
                      round(v.get('b_minus_a_percent', 0), 2), v['status'])
    r['write_json'](dest / 'summary.json', summary)


def verify_probe(b, src, path, digest, role, version='05'):
    # Bind the ordinary local build receipt to its EXE, original sources and
    # regenerated diagnostic copy. Not a signature against a malicious builder.
    checked, require = b['checked'], b['require']
    root = checked(path.parents[2], 'dir')
    recipe = runpy.run_path(str(src / 'profile06.py'))
    original_dir, expected = recipe['control'](version)
    origin = src.parent / 'target' / original_dir if role == 'A' else src
    record = json.loads(checked(root / 'build.json', 'file').read_bytes())
    require(record.get('role') == role, f'Wrong probe role: expected {role}')
    actual = json.loads(checked(root / 'inputs.json', 'file').read_bytes())
    probe = checked(src / 'probe06.rs', 'file').read_bytes()
    names = recipe['names_for'](checked(origin, 'dir'), checked)
    require(names == sorted(actual) == recipe['names_for'](checked(root / 'rust', 'dir'), checked),
            'Probe input set mismatch')
    for name in names:
        original = checked(origin / name, 'file').read_bytes()
        copy = checked(root / 'rust' / name, 'file').read_bytes()
        require(copy == recipe['instrument'](name, original, probe, version) and
                actual[name] == [hashlib.sha256(v).hexdigest() for v in (original, copy)],
                f'Probe input mismatch: {role}/{name}')
    source = recipe['source_digest'](actual)
    require((source == expected) == (role == 'A'), 'Unexpected source role')
    require(record == dict(role=role, exe=path.relative_to(root).as_posix(), sha256=digest, source=source),
            'Probe build mismatch')
    return record


def main():
    p = argparse.ArgumentParser()
    group = p.add_mutually_exclusive_group()
    for version in ('06', '07'):
        group.add_argument('--control' + version, dest='control', action='store_const', const=version)
    p.set_defaults(control='05')
    p.add_argument('--role', choices=['A','B'], help='Required for locate: A control, B candidate')
    p.add_argument('mode', choices=['locate', 'cold', 'warm', 'move'])
    p.add_argument('a', help='[probe:]cache:sha256')
    p.add_argument('b', nargs='?')
    args = p.parse_args()
    base = {'05': BASE, '06': BASE06, '07': BASE07}[args.control]
    src = Path(__file__).absolute().parent
    target = src.parent / 'target'
    if not (sys.flags.isolated and sys.flags.no_site and sys.flags.dont_write_bytecode and sys.flags.utf8_mode
            and src.parent == Path.cwd() and src.drive == 'F:' and src.resolve() == src
            and target.resolve(strict=True) == target and Path(sys.executable).resolve().drive in ('E:', 'F:')):
        sys.exit('Use isolated checkout on F: and Python -B -I -S -X utf8')
    b = runpy.run_path(str(src / 'bench05.py'))
    checked, require = b['checked'], b['require']
    checked(target, 'dir')
    checked(Path(sys.executable), 'file', ('E:', 'F:'))
    require(src.parent == b['ROOT'] and all(Path(os.environ[k]) == target for k in b['ENV_NAMES']), 'Need private environment')
    require(bool(args.b) == (args.mode != 'locate'), 'Two hosts required for comparison, one for locate')
    require(bool(args.role) == (args.mode == 'locate'), 'Specify --role A or B only for locate')
    hosts = [(args.role, args.a)] if args.role else [('A', args.a), ('B', args.b)]
    probes = [] if args.mode == 'cold' else [key for key, _ in hosts]
    with ExitStack() as stack:
        files = {}
        for name in ['compare.py', 'bench05.py', 'bench06.py', 'profile06.py', 'probe06.rs']:
            path = checked(src / name, 'file')
            files[name] = (b['lock_runner'](path, stack), path, None)
        r = runpy.run_path(str(src / 'compare.py'))
        api = r['Win']()
        paths = {}
        for key, spec in [('ref', base), *hosts]:
            path, digest = executable(target, spec, key != 'ref' and args.mode != 'cold')
            paths[key] = checked(path, 'file')
            stream = r['open_locked'](api, path, stack)
            files[key] = (stream, path, digest)
            r['console_pe'](stream, path)
        inputs = {k: r['fingerprint'](*args_) for k, args_ in files.items()}
        for key in probes:
            inputs['probe_' + key] = verify_probe(b, src, paths[key], inputs[key]['sha256'], key, args.control)
        if args.b:
            require(inputs['A']['sha256'] != inputs['B']['sha256'], 'Expected distinct hosts')
            if args.mode == 'cold':
                require(args.a == base, 'Expected selected control')
        dest = target / ('bench06-' + secrets.token_hex(6))
        dest.mkdir()
        print(checked(dest, 'dir'), flush=True)
        run(b, r, api, dest, args.mode, paths, inputs, args.role, args.control)
        require(all(inputs[k] == r['fingerprint'](*v) for k, v in files.items()), 'Input drift')
        for key in probes:
            require(inputs['probe_' + key] == verify_probe(b, src, paths[key], inputs[key]['sha256'], key, args.control),
                    'Probe changed during measurement')


if __name__ == '__main__':
    main()
