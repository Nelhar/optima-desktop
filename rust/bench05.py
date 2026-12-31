"""Native 05: compare only the pinned, hidden Rust check hosts (Windows AMD64)."""

import argparse
from collections import Counter
from contextlib import ExitStack
import ctypes as C
from ctypes import wintypes as W
import hashlib
import json
import msvcrt
import os
from pathlib import Path
import re
import runpy
import secrets
import stat
import subprocess
import sys
import sysconfig
import threading
import time


ROOT = Path('F:/Users/Эд/Documents/GitHub/optima-desktop')
A_CACHE = '4471564a198a'
A_SHA = '4409f5b76ea4da5ef732ebca069944c5a0e806a1a3e644ec4417a7298f8137d3'
FRAMES = {'wide': (900, 560), 'min': (400, 320)}
ROUTES = {'A': ('frame', 'Rust 04 GDI'), 'glass': ('glass', 'Rust 05 Direct2D+DirectWrite'),
          'gdi': ('gdi', 'Rust 05 forced GDI')}
ENV_NAMES = 'TMP TEMP TMPDIR HOME USERPROFILE APPDATA LOCALAPPDATA'.split()
METRICS = ('frame_ms', 'cpu_ms', 'private_commit_peak_bytes', 'working_set_peak_bytes',
           'private_bytes_live', 'working_set_bytes_live',
           'private_commit_peak_live_lower_bound_bytes', 'working_set_peak_live_lower_bound_bytes')
CORE_METRICS = METRICS[:4]
FOCUS = (0x8c, 0xe5, 0xd2)
INK = (0xf4, 0xf8, 0xfa)
BAND = (0x10, 0x1b, 0x28)
GLASS = (0xed, 0xf2, 0xf5)
GLASS_NAV = (0x22, 0x2c, 0x38)
CYCLE_WARMUP, CYCLES = 4, 24  # Two actions per cycle; OP04 permits up to 64.
RESOURCE_FLAGS = {'A': '--steps', 'glass': '--glass-steps', 'gdi': '--steps'}


class IsolationError(ValueError):
    """Stop all remaining invocations, not just this series."""


def require(ok, message):
    if not ok:
        raise ValueError(message)


def checked(path, kind, drives=('F:',)):
    # Bootstrap: compare.py itself cannot be trusted to validate its load path.
    require(path.is_absolute() and path.drive.upper() in drives and '..' not in path.parts,
            f'Expected an absolute local path: {path}')
    for node in (*reversed(path.parents), path):
        info = node.lstat()
        require(not info.st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT,
                f'Reparse point refused: {node}')
        mode = stat.S_IFREG if node == path and kind == 'file' else stat.S_IFDIR
        require(stat.S_IFMT(info.st_mode) == mode, f'Unexpected file type: {node}')
    require(path.resolve(strict=True) == path, f'Unexpected physical path: {path}')
    return path


def lock_runner(path, stack):
    # Hold the physically checked file without write/delete sharing across runpy.
    kernel = C.WinDLL('kernel32.dll', use_last_error=True, winmode=0x800)
    open_file = kernel.CreateFileW
    open_file.argtypes = [W.LPCWSTR, W.DWORD, W.DWORD, C.c_void_p, W.DWORD, W.DWORD, W.HANDLE]
    open_file.restype = W.HANDLE
    close = kernel.CloseHandle
    close.argtypes, close.restype = [W.HANDLE], W.BOOL
    handle = open_file(str(path), 0x80000000, 1, None, 3, 0x80, None)
    if not handle or handle == C.c_void_p(-1).value:
        raise C.WinError(C.get_last_error())
    try:
        fd = msvcrt.open_osfhandle(handle, os.O_RDONLY | os.O_BINARY)
    except BaseException:
        close(handle)
        raise
    try:
        stream = stack.enter_context(os.fdopen(fd, 'rb'))
    except BaseException:
        os.close(fd)
        raise
    require(os.fstat(stream.fileno()).st_nlink == 1, f'Hard-linked input refused: {path}')
    return stream


def rgb_text(rgb):
    return '#' + bytes(rgb).hex().upper()


def contrast_count(colors):
    counts = Counter(colors)
    base = counts.most_common(1)[0][0]
    return sum(n for rgb, n in counts.items() if max(abs(x - y) for x, y in zip(rgb, base)) >= 40)


def validate(raw, case, route, window):
    width, height = FRAMES[case]
    require(len(raw) == width * height * 4 and not any(raw[3::4]), 'Invalid BGRX length or X channel')

    def pixel(x, y):
        i = 4 * (y * width + x)
        return raw[i + 2], raw[i + 1], raw[i]

    def colors(box):
        x0, y0, x1, y1 = box
        return [pixel(x, y) for y in range(y0, y1) for x in range(x0, x1)]

    # layout.rs: the 48px system band is always at the bottom. Min moves the
    # island band to y=200..271, enables 16px captions, and leaves 200px for settings.
    if case == 'wide':
        xy = (450, 280)
        probe = (442, 272, 458, 288)
        dock_xy = (8, 280)
        receipt, book = (8, 8, 100, 52), (8, 64, 100, 108)
        regions = {'workspace_label': (116, 8, 285, 30),
                   'workspace_receipt': (125, 43, 243, 89),
                   'workspace_book': (269, 43, 387, 89),
                   'windows_label': (116, 446, 285, 468)}
    else:
        xy = (4, 160)
        probe = (1, 152, 7, 168)
        dock_xy = (375, 260)
        receipt, book = (8, 222, 108, 266), (120, 222, 220, 266)
        # Exclude native combo values: WM_PRINT does not guarantee they are visible.
        # Probe each column independently so
        # one visible label/button cannot stand in for its missing neighbour.
        regions = {'system_label_211': (8, 8, 197, 29), 'island_label_212': (203, 8, 392, 29),
                   'system_combo_205': (8, 29, 197, 51), 'island_combo_206': (203, 29, 392, 51),
                   'separate_207': (8, 59, 197, 83), 'captions_208': (203, 59, 392, 83),
                   'receipt_option_216': (8, 85, 197, 109), 'book_option_217': (203, 85, 392, 109),
                   'apply_209': (18, 117, 187, 139), 'cancel_210': (213, 117, 382, 139),
                   'preview_213': (8, 148, 392, 192),
                   'receipt_caption_214': (8, 206, 108, 222), 'book_caption_215': (120, 206, 220, 222)}

    bg = pixel(*xy)
    # GDI uses COLOR_WINDOW; the glass painter clears the unused area to DESK.
    if route != 'glass':
        require(all(p == window for p in colors(probe)), f'{route}/{case}: missing COLOR_WINDOW')
    else:
        require(bg == GLASS, f'{route}/{case}: {xy} expected #EDF2F5, got {rgb_text(bg)}')
    # Interior only: glass leaves the corners of rounded bands partly unfilled.
    dock, system = pixel(*dock_xy), pixel(width - 16, height - 12)
    band = GLASS_NAV if route == 'glass' else BAND
    require(dock == system == band, f'{route}/{case}: missing dock or system band, expected {rgb_text(band)}')

    first, second = colors(receipt), colors(book)
    focus = first.count(FOCUS)
    require(focus > 50 and second.count(FOCUS) < 10, f'{route}/{case}: missing or misplaced #8CE5D2 focus')

    def glyph_pixels(box):
        # The interior excludes the focus frame and rounded button border.
        l, t, r, b = box
        interior = colors((l + 6, t + 6, r - 6, b - 6))
        return interior.count(INK) if route == 'A' else contrast_count(interior)

    glyphs = [glyph_pixels(box) for box in (receipt, book)]
    require(min(glyphs) > 20 and first != second, f'{route}/{case}: missing receipt or book ink')
    detail = {}
    for name, box in regions.items():
        count = detail[name] = contrast_count(colors(box))
        require(count >= 12, f'{route}/{case}: missing foreground in {name}, count={count}')
    return {'center_rgb': rgb_text(pixel(width // 2, height // 2)),
            'work_area_probe': {'xy': xy, 'rgb': rgb_text(bg)}, 'dock_rgb': rgb_text(dock),
            'system_rgb': rgb_text(system), 'receipt_focus_pixels': focus,
            'book_focus_pixels': second.count(FOCUS), 'receipt_and_book_ink_pixels': glyphs,
            'foreground_by_region': detail}


def make_schedule(runner):
    schedule = []

    def add(case, route, stage, comparison=None, pair=None, position=None, order=None):
        schedule.append(dict(seq=len(schedule) + 1, case=case, route=route, stage=stage,
                             comparison=comparison, pair=pair, position=position, order=order,
                             flag=f'--{ROUTES[route][0]}-{case}'))

    # All six witnesses are captured before any series. Separate A/A for each
    # comparison and each scene. B denotes only the fixed route within its series.
    for case in FRAMES:
        for route in ROUTES:
            add(case, route, 'preflight')
    for case in FRAMES:
        for comparison in ('glass', 'gdi'):
            for row in runner['plan']():
                if row['case'] == case:
                    add(case, 'A' if row['host'] == 'A' else comparison, row['stage'], comparison,
                        row['pair'], row['position'], row['order'])
    return schedule


def summarize(runner, rows, case, comparison, valid_environment):
    series = [r for r in rows if r['comparison'] == comparison and r['case'] == case]
    bins = {order: {} for order in ('AA', 'AB', 'BA')}
    for row in series:
        if row['stage'] in ('aa', 'abba'):
            bins[row['order']].setdefault(row['pair'], []).append(row)
    counts = {}
    projected = []
    for order, pairs in bins.items():
        require(len(pairs) == 12, 'Expected 12 planned pairs in every order')
        complete = Counter()
        for pair in pairs.values():
            # Completeness is independent of arrival order. The shared runner
            # validates both positions and restores plan order before pairing.
            require(len(pair) == 2, 'Missing or duplicate pair slot')
            both_ok = all(r['status'] == 'ok' for r in pair)
            complete['frames'] += both_ok
            eligible = {key for key in METRICS if both_ok and valid_environment
                        and all(r['metrics'].get(key) is not None for r in pair)}
            complete.update(eligible)
            for row in pair:
                sample = row.get('metrics', {})
                slot = dict(row, host='A' if row['route'] == 'A' else 'B',
                            metrics={key: sample[key] if key in eligible else None for key in METRICS})
                if not both_ok:
                    # Two missing-value placeholders, not raw measurements.
                    # Keep the actual statuses in the archive and runs_by_status.
                    del slot['status']
                projected.append(slot)
        counts[order] = {'planned_pairs': len(pairs), 'frame_complete_pairs': complete['frames'],
                         'usable_pairs_by_metric': {key: complete[key] for key in METRICS}}
    metrics = runner['summarize'](projected, case)
    review = [key for key in CORE_METRICS if metrics[key]['status'] ==
              'repeated_regression_review_before_advancing']
    missing = [key for key in CORE_METRICS if any(c['usable_pairs_by_metric'][key] != 12
                                               for c in counts.values())]
    return {'runs_by_status': dict(Counter(r['status'] for r in series)), 'pairs': counts,
            'metrics': metrics, 'core_metrics_missing_pairs': missing, 'core_metrics_requiring_review': review}


def resource_cycles(runner, api, exe, route, work, env_block, stderr_path, log, *, memory=False):
    # Same detached job and handle allow-list as capture(); OP04 additionally
    # needs a writable stdin and more than one framed reply. No HWNDs or screen.
    D, H, S, P = (runner[k] for k in ('D', 'H', 'S', 'P'))
    win, Security = runner['win'], runner['Security']
    kernel = C.WinDLL('kernel32.dll', use_last_error=True, winmode=0x800)
    write = kernel.WriteFile
    write.argtypes, write.restype = [H, P, D, C.POINTER(D), P], W.BOOL
    count_handles = kernel.GetProcessHandleCount
    count_handles.argtypes, count_handles.restype = [H, C.POINTER(D)], W.BOOL
    terminate = kernel.TerminateJobObject
    terminate.argtypes, terminate.restype = [H, W.UINT], W.BOOL
    flag = RESOURCE_FLAGS[route]

    with ExitStack() as stack:
        security = Security(C.sizeof(Security), None, True)
        job = api.handle(api.CreateJobObjectW(None, None), stack)
        limits = runner['JobLimits']()
        limits.basic.flags, limits.basic.active_process_limit = 0x2008, 1
        win(api.SetInformationJobObject(job.value, 9, C.byref(limits), C.sizeof(limits)))
        child_in, parent_in = api.pipe(stack, security)
        parent_out, child_out = api.pipe(stack, security)
        err = api.handle(api.CreateFileW(str(stderr_path), 0x40000000, 1, C.byref(security),
                                        1, 0x80, None), stack)
        size = S()
        C.set_last_error(0)
        api.InitializeProcThreadAttributeList(None, 2, 0, C.byref(size))
        require(C.get_last_error() == 122 and size.value, 'Cannot size process attributes')
        attr = C.create_string_buffer(size.value)
        win(api.InitializeProcThreadAttributeList(attr, 2, 0, C.byref(size)))
        stack.callback(api.DeleteProcThreadAttributeList, attr)
        handles, jobs = (H * 3)(child_in.value, child_out.value, err.value), (H * 1)(job.value)
        win(api.UpdateProcThreadAttribute(attr, 0, 0x00020002, handles, C.sizeof(handles), None, None))
        win(api.UpdateProcThreadAttribute(attr, 0, 0x0002000d, jobs, C.sizeof(jobs), None, None))
        start = runner['StartupEx']()
        start.startup = runner['Startup'](size=C.sizeof(start), flags=0x101, show=0,
                                          stdin=child_in.value, stdout=child_out.value, stderr=err.value)
        start.attributes = C.cast(attr, P)
        proc = runner['Process']()
        command = C.create_unicode_buffer(subprocess.list2cmdline([str(exe), flag]))
        flags = 0x00000008 | 0x00080000 | 0x00000400
        win(api.CreateProcessW(str(exe), command, None, None, True, flags, env_block, str(work),
                               C.byref(start), C.byref(proc)))
        process = api.handle(proc.process, stack)
        api.handle(proc.thread, stack).close()
        child_in.close()
        child_out.close()
        err.close()

        timed_out = threading.Event()

        def expire():
            timed_out.set()
            terminate(job.value, 0x102)

        # Bound blocking pipe I/O by terminating only this one-process job.
        watchdog = threading.Timer(4 * runner['TIMEOUT_S'], expire)
        watchdog.daemon = True
        watchdog.start()
        stack.callback(watchdog.join)
        stack.callback(watchdog.cancel)

        def read_exact(length, allow_eof=False):
            buf, count = C.create_string_buffer(length), D()
            offset = 0
            while offset < length:
                ok = api.ReadFile(parent_out.value, C.byref(buf, offset), length - offset,
                                  C.byref(count), None)
                if not ok:
                    error = C.get_last_error()
                    require(not timed_out.is_set(), 'OP04 timed out')
                    if error == 109:
                        if allow_eof and offset == 0:
                            return b''
                        raise ValueError(f'Truncated OP04 reply; see {stderr_path.name}')
                    raise C.WinError(error)
                if count.value:
                    offset += count.value
            return buf.raw

        session = None
        dims = None

        def frame(rev, editing):
            nonlocal session, dims
            header = bytearray()
            while len(header) < 96:
                value = read_exact(1)
                if value == b'\n':
                    break
                header += value
            else:
                raise ValueError('OP04 header exceeds 96 bytes')
            match = re.fullmatch(rb'OP04 ([0-9a-f]{1,8}-[0-9a-f]{1,32}) ([0-9]{1,2}) ([0-9]{1,4}) ([0-9]{1,4})\r?', header)
            require(match is not None, 'Invalid OP04 header')
            token, received, width, height = match.groups()
            require(token.split(b'-', 1)[0] == format(proc.pid, 'x').encode() and int(received) == rev,
                    'OP04 process or revision mismatch')
            scene = (int(width), int(height))
            require(400 <= scene[0] <= 4096 and 320 <= scene[1] <= 4096, 'Unexpected OP04 desk dimensions')
            if dims is None:
                session, dims = token, scene
            require((token, scene) == (session, dims), 'OP04 changed session or desk size')
            raw = read_exact(dims[0] * dims[1] * 4)
            require(not any(raw[3::4]), 'Invalid OP04 BGRX X channel')
            # Default left dock: only the editor paints the right-column label
            # "Острова" in this area. It is not the first workspace heading.
            x = 116 + (dims[0] - 124 - 6) // 2 + 6
            offsets = (4 * (y * dims[0] + col) for y in range(8, 29) for col in range(x, x + 96))
            label_ink = contrast_count(tuple(raw[i:i + 3]) for i in offsets)
            require((label_ink >= 12) == editing, f'OP04 settings-state marker mismatch at rev {rev}')
            return hashlib.sha256(raw).hexdigest()

        def step(rev, action, editing):
            data = session + f' {rev} {action}\n'.encode('ascii')
            sent, buffer = D(), C.create_string_buffer(data)
            win(write(parent_in.value, buffer, len(data), C.byref(sent), None))
            require(sent.value == len(data), 'Short OP04 command write')
            return frame(rev + 1, editing)

        def resources():
            last = None
            for _ in range(6):
                handles = D()
                win(count_handles(process.value, C.byref(handles)))
                current = (api.gui(process.value, 0), api.gui(process.value, 1), handles.value)
                require(all(isinstance(n, int) and n > 0 for n in current), 'Missing live GDI/USER/handle counters')
                if current == last:
                    return dict(zip(('gdi', 'user', 'handles'), current))
                last = current
                time.sleep(.005)
            raise ValueError('GDI/USER/handle sample did not settle')

        def snapshot():
            data = api.memory(process.value)
            require(all(data.get(k, 0) > 0 for k in ('working_set_bytes', 'private_bytes',
                        'os_peak_working_set_bytes', 'os_peak_commit_bytes')), 'Missing live memory counters')
            return data

        desk = frame(0, False)
        settings_click = f'click 80 {dims[1] - 24}'
        baseline = after = None
        peaks = None
        first_edit = first_return = None
        for i in range(CYCLE_WARMUP + CYCLES):
            edit = step(2 * i, settings_click, True)
            if memory:
                open_memory = snapshot()
            returned = step(2 * i + 1, 'key esc', False)
            require(edit != desk and returned != edit, 'OP04 settings did not open/close')
            counts = resources()
            record = {'route': route, 'pid': proc.pid, 'cycle': i + 1, 'returned_revision': 2 * i + 2,
                      'warmup': i < CYCLE_WARMUP, 'frame_px': dims, 'edit_sha256': edit,
                      'return_sha256': returned, 'counters': counts}
            if memory:
                record.update(settings_memory=open_memory, return_memory=snapshot())
            log.write(json.dumps(record, allow_nan=False) + '\n')
            log.flush()
            if i == CYCLE_WARMUP - 1:
                first_edit, first_return = edit, returned
                baseline = peaks = counts
            elif i >= CYCLE_WARMUP:
                require((edit, returned) == (first_edit, first_return), 'OP04 cycle frames changed after warmup')
                after = counts
                peaks = {key: max(value, peaks[key]) for key, value in counts.items()}

        parent_in.close()
        require(read_exact(1, allow_eof=True) == b'', 'Unexpected bytes after the last OP04 frame')
        require(api.exited(process.value, runner['TIMEOUT_S'] * 1000), 'OP04 process did not exit after stdin EOF')
        code = D()
        win(api.GetExitCodeProcess(process.value, C.byref(code)))
        job_counts = api.query_job(job.value, 1, runner['JobAccounting']())
        require(job_counts.total == 1 and job_counts.active == 0 and job_counts.terminated == 0,
                'Expected one OP04 process and no child processes')
        require(not timed_out.is_set() and code.value == 0 and stderr_path.stat().st_size == 0,
                f'OP04 unsuccessful exit ({code.value:#x}); see {stderr_path.name}')
        growth = {key: value - baseline[key] for key, value in after.items()}
        return {'status': 'growth_after_cycles' if any(n > 0 for n in growth.values()) else 'no_net_growth',
                'flag': flag, 'pid': proc.pid, 'settings_click': settings_click, 'cycles': CYCLES,
                'baseline': baseline, 'final': after, 'sampled_peaks': peaks, 'final_minus_baseline': growth,
                'stderr': stderr_path.name}


def run(runner, api, dest, env, paths, palette, inputs, verify_inputs, cache):
    work = checked(dest / 'work', 'dir')
    env_block = C.create_unicode_buffer('\0'.join(f'{k}={env[k]}' for k in sorted(env)) + '\0')
    plan = make_schedule(runner)
    runner['write_json'](dest / 'parameters.json', {
        'protocol': 'docs/native-05.md', 'inputs': inputs, 'candidate_cache': cache,
        'python': {'path': sys.executable, 'version': sys.version, 'flags': '-B -I -S -X utf8'},
        'windows': list(sys.getwindowsversion()), 'utc_start': time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime()),
        'cwd': str(work), 'child_env': env, 'frames_px': FRAMES, 'synthetic_dpi': 96,
        'pixel_format': 'top-down BGRX, X=0', 'normal_contrast_color_window': rgb_text(palette),
        'routes': ROUTES, 'schedule': plan, 'preflight': 'one validated PNG per route and scene before timing series',
        'warmup_blocks': runner['WARMUP'], 'pairs_per_order': 12,
        'sample_wait_ms': runner['SAMPLE_WAIT_MS'], 'timeout_s': runner['TIMEOUT_S'],
        'timer_resolution_s': time.get_clock_info('perf_counter').resolution,
        'frame_ms': 'CreateProcessW call to last frame byte returned by ReadFile; excludes validation/PNG/EOF',
        'cpu_ms': 'GetProcessTimes user+kernel through exit; 100ns counter units, not timing precision',
        'memory': 'OS job/final private commit peak and final working-set high-water; live samples and their lower bounds kept separately; absent readings are null',
        'thresholds': {'noise': 'max absolute A/A pair delta', 'distinguish_fraction_of_A': 0.05,
                       'review_memory_fraction_of_A': 0.15, 'review_time_cpu_fraction_of_A': 0.20,
                       'floors': {'frame_ms': 2, 'cpu_ms': 1},
                       'rule': 'same sign and strictly beyond max(noise, fraction of A, floor) in AB and BA median pair deltas and aggregate B median minus A median'},
        'pair_policy': 'all planned slots retained; a metric enters neither side unless both slots have it; no repeats or repairing pairs with other samples',
        'persistent_cycles': {'flags': RESOURCE_FLAGS, 'warmup': CYCLE_WARMUP, 'measured': CYCLES,
                              'after_timing': True, 'action': 'open settings then Esc without applying'},
        'isolation': 'Trusted checks only. Hidden HWNDs and memory rasters; no screen capture. '
                     'Non-inherited console, explicit stdio, one-process job and private work directory; not an OS sandbox.',
    })
    witnesses, failures, rows, stopped = {}, {}, [], {}
    fatal = None
    interrupted = False

    def check_work():
        try:
            if any(checked(work, 'dir').iterdir()):
                raise IsolationError('Check host left files in isolated work directory')
        except (OSError, ValueError) as exc:
            raise IsolationError(str(exc)) from exc

    with (dest / 'samples.jsonl').open('x', encoding='utf-8', newline='\n') as log:
        for item in plan:
            row = dict(item)
            route, case, comparison = row['route'], row['case'], row['comparison']
            cohort = comparison, case
            stage, key = row['stage'], (route, case)
            width, height = FRAMES[case]
            reasons = (fatal or stopped.get(cohort) or failures.get(('A', case)) or failures.get((comparison, case)))
            if fatal or (stage != 'preflight' and reasons):
                row.update(status='skipped', reason=reasons)
            else:
                api_stderr = dest / f"{row['seq']:03d}-{route}-{case}.stderr"
                row['stderr'] = api_stderr.name
                try:
                    check_work()
                    try:
                        raw = runner['capture'](api, paths[route], row['flag'], work, env_block,
                                                api_stderr, width * height * 4, row)
                    finally:
                        if api_stderr.is_file():
                            row['stderr_bytes'] = api_stderr.stat().st_size
                        check_work()
                    require(row.get('stderr_bytes') == 0, f'Missing or nonempty stderr: {api_stderr.name}')
                    row['frame_sha256'] = hashlib.sha256(raw).hexdigest()
                    if stage == 'preflight':
                        name = f'{route}-{case}.png'
                        runner['png'](dest / name, raw, width, height)
                        row['png'] = name
                        row['landmarks'] = validate(raw, case, route, palette)
                        witnesses[key] = raw
                    else:
                        require(witnesses[key] == raw, f'Unstable frame relative to preflight: {route}/{case}')
                    row['metrics'] = runner['metrics'](row)
                    row['status'] = 'ok'
                except (OSError, ValueError, KeyboardInterrupt) as exc:
                    row.update(status='error', error=str(exc) or type(exc).__name__)
                    cause = f"seq {row['seq']} ({route}/{case}): {row['error']}"
                    if stage == 'preflight':
                        failures[key] = cause
                    else:
                        stopped[cohort] = cause
                    if isinstance(exc, (IsolationError, KeyboardInterrupt)):
                        fatal = cause
                    interrupted = interrupted or isinstance(exc, KeyboardInterrupt)
            rows.append(row)
            log.write(json.dumps(row, ensure_ascii=False, allow_nan=False) + '\n')
            log.flush()

    environment_error = fatal
    try:
        require(api.palette() == palette, 'System palette changed during the run')
        verify_inputs()
    except (OSError, ValueError) as exc:
        environment_error = environment_error or str(exc)
    resources = {}
    with (dest / 'resources.jsonl').open('x', encoding='utf-8', newline='\n') as log:
        for route in ROUTES:
            reason = environment_error or failures.get((route, 'wide')) or failures.get((route, 'min'))
            if reason:
                result = {'status': 'skipped', 'reason': reason, 'flag': RESOURCE_FLAGS[route]}
            else:
                err = dest / f'cycles-{route}.stderr'
                try:
                    check_work()
                    try:
                        result = resource_cycles(runner, api, paths[route], route, work, env_block, err, log)
                    finally:
                        check_work()
                except (OSError, ValueError, KeyboardInterrupt) as exc:
                    result = {'status': 'error', 'error': str(exc) or type(exc).__name__,
                              'flag': RESOURCE_FLAGS[route], 'stderr': err.name}
                    if isinstance(exc, (IsolationError, KeyboardInterrupt)):
                        environment_error = result['error']
                    interrupted = interrupted or isinstance(exc, KeyboardInterrupt)
            resources[route] = result
            log.write(json.dumps({'route': route, 'session_result': result}, ensure_ascii=False) + '\n')
            log.flush()
    try:
        require(api.palette() == palette, 'System palette changed during the run')
        verify_inputs()
    except (OSError, ValueError) as exc:
        environment_error = environment_error or str(exc)
    cases = {case: {route: summarize(runner, rows, case, route, environment_error is None)
                    for route in ('glass', 'gdi')} for case in FRAMES}
    totals = dict(Counter(r['status'] for r in rows))
    cohorts = [series for case in cases.values() for series in case.values()]
    incomplete = (totals.get('ok', 0) != len(plan) or any(c['core_metrics_missing_pairs'] for c in cohorts)
                  or any(r['status'] in ('error', 'skipped') for r in resources.values()))
    review = (any(c['core_metrics_requiring_review'] for c in cohorts)
              or any(r['status'] == 'growth_after_cycles' for r in resources.values()))
    status = 'incomplete' if incomplete else 'review_required' if review else 'complete'
    runner['write_json'](dest / 'summary.json', {
        'status': status, 'planned_frames': len(plan), 'runs_by_status': totals,
        'environment_error': environment_error,
        'preflight': [{**r, 'stable_follow_up_frames': sum(
            row['stage'] != 'preflight' and row['status'] == 'ok' and
            (row['route'], row['case']) == (r['route'], r['case']) for row in rows)}
            for r in rows if r['stage'] == 'preflight'],
        'cases': cases,
        'engine_evidence': 'The pinned Rust host must fail instead of emitting a frame if the requested 05 engine was not used. No fallback is substituted for glass.',
        'persistent_gdi_user_handles': resources,
        'persistent_scope': 'Open/cancel settings in one warmed OP04 host per route; '
                            'not a general leak test, and not part of the one-shot frame comparison.',
        'not_measured': ['visible GUI startup or interaction', 'physical DirectComposition presentation',
                         'GPU/VRAM', 'idle/wakeups', 'interaction with other applications'],
    })
    print(f'{status}: {dest / "summary.json"}', flush=True)
    return 130 if interrupted else 2 if incomplete else 3 if review else 0


def verify_records(runner, streams, records):
    for key, record in records.items():
        path = checked(Path(record['path']), 'file')
        require(os.path.samestat(path.stat(), os.fstat(streams[key].fileno())), f'Input replaced: {path}')
        require(runner['fingerprint'](streams[key], path, record['sha256']) == record, f'Input changed: {path}')


def cycles_only(runner, api, dest, env, exe, inputs, verify, palette):
    work = checked(dest / 'work', 'dir')
    block = C.create_unicode_buffer('\0'.join(f'{k}={env[k]}' for k in sorted(env)) + '\0')
    report = dict(scope='hidden-settings', warmup=CYCLE_WARMUP, cycles=CYCLES,
                  inputs=inputs, routes={})
    runner['write_json'](dest / 'plan.json', dict(report, routes=['gdi', 'glass']))
    for route in ('gdi', 'glass'):
        require(not any(checked(work, 'dir').iterdir()), 'Unexpected work files')
        log_path = dest / f'{route}.jsonl'
        with log_path.open('x', encoding='utf-8', newline='\n') as log:
            result = resource_cycles(runner, api, exe, route, work, block,
                                     dest / f'{route}.stderr', log, memory=True)
        require(not any(checked(work, 'dir').iterdir()), 'Host left files')
        rows = [json.loads(line) for line in log_path.read_text(encoding='utf-8').splitlines()]
        require(len(rows) == CYCLE_WARMUP + CYCLES, 'Incomplete cycles')
        initial = rows[CYCLE_WARMUP - 1]['return_memory']
        final = rows[-1]['return_memory']
        result['object_counts_status'] = result.pop('status')
        result['after_warmup_bytes'] = initial
        result['last_return_bytes'] = final
        result['return_delta_bytes'] = {k: final[k] - initial[k] for k in ('private_bytes', 'working_set_bytes')}
        report['routes'][route] = result
        verify()
        require(api.palette() == palette, 'Palette changed')
    runner['write_json'](dest / 'summary.json', report)
    return int(any(r['object_counts_status'] != 'no_net_growth' for r in report['routes'].values()))


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument('--cache', required=True, help='12 lowercase hex digits of the release cache')
    parser.add_argument('--sha', required=True, help='independently verified SHA-256 of checks, not GUI')
    parser.add_argument('--cycles-only', action='store_true', help='candidate only: hidden settings and memory, no A/B')
    args = parser.parse_args()
    digest = args.sha.lower()
    require(re.fullmatch('[0-9a-f]{12}', args.cache) and args.cache != A_CACHE, 'Invalid candidate --cache')
    require(re.fullmatch('[0-9a-f]{64}', digest) and digest != A_SHA, 'Invalid candidate --sha')
    require(sys.platform == 'win32' and sysconfig.get_platform() == 'win-amd64' and
            sys.version_info[:2] == (3, 14), 'Use Windows AMD64 Python 3.14')
    require(sys.flags.dont_write_bytecode and sys.flags.isolated and sys.flags.no_site and
            sys.flags.utf8_mode == 1, 'Use Python -B -I -S -X utf8')
    checked(Path(sys.executable), 'file', ('E:', 'F:'))
    root = checked(Path.cwd(), 'dir')
    require(root == ROOT, f'Run from {ROOT}')
    script = checked(Path(__file__).absolute(), 'file')
    require(script == root / 'rust' / 'bench05.py', 'Unexpected bench05.py path')
    helper = checked(root / 'rust' / 'compare.py', 'file')
    target = checked(root / 'target', 'dir')
    for key in ENV_NAMES:
        require(Path(os.environ.get(key, '')) == target, f'{key} must point to {target}')
    paths = {'B': checked(target / f'rust-{args.cache}' / f'checks-{digest}.exe', 'file')}
    if not args.cycles_only:
        paths['A'] = checked(target / f'rust-{A_CACHE}' / f'checks-{A_SHA}.exe', 'file')
    input_paths = dict(paths, bench05=script, compare=helper)
    expected = {'A': A_SHA, 'B': digest}
    with ExitStack() as stack:
        shared = lock_runner(helper, stack)
        require(os.path.samestat(helper.stat(), os.fstat(shared.fileno())), 'Runner path replaced')
        helper_sha = hashlib.file_digest(shared, 'sha256').hexdigest()
        runner = runpy.run_path(str(helper), run_name='_optima_bench05_runner')
        require(runner['FRAMES'] == FRAMES and runner['PAIRS'] == 12 and runner['WARMUP'] == 2,
                'Unexpected compare.py protocol')
        api = runner['Win']()
        streams = {key: shared if key == 'compare' else runner['open_locked'](api, path, stack)
                   for key, path in input_paths.items()}
        expected['compare'] = helper_sha
        inputs = {key: runner['fingerprint'](streams[key], path, expected.get(key))
                  for key, path in input_paths.items()}

        def verify():
            verify_records(runner, streams, inputs)

        verify()
        for key, path in paths.items():
            runner['console_pe'](streams[key], path)
        window = api.palette()
        dest = target / (('cycles-' if args.cycles_only else 'bench05-') + secrets.token_hex(8))
        dest.mkdir(mode=0o700)
        checked(dest, 'dir')
        work = dest / 'work'
        work.mkdir(mode=0o700)
        checked(work, 'dir')
        env = dict.fromkeys([*ENV_NAMES, 'XDG_CACHE_HOME', 'XDG_CONFIG_HOME', 'PATH'], str(work))
        print(f'Output: {dest}', flush=True)
        if args.cycles_only:
            return cycles_only(runner, api, dest, env, paths['B'], inputs, verify, window)
        return run(runner, api, dest, env, {'A': paths['A'], 'glass': paths['B'], 'gdi': paths['B']},
                   window, inputs, verify, args.cache)


if __name__ == '__main__':
    try:
        raise SystemExit(main())
    except (OSError, ValueError) as error:
        raise SystemExit(f'Bench05 failed: {error}') from None
