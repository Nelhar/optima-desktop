"""Compare only the two pinned hidden GDI check hosts (Windows x64, stdlib)."""

import argparse
from contextlib import ExitStack
import ctypes as C
from ctypes import wintypes as W
import hashlib
import json
import msvcrt
import os
from pathlib import Path
import re
import secrets
import stat
import statistics
import struct
import subprocess
import sys
import sysconfig
import threading
import time
import zlib


CONTROL = 'win32-21253e6df431/OptimaChecks.exe'
CONTROL_SHA = '337188e7c957c8c6a990abd0962142e5fc892cc8c741133dd4b6c8a352401343'
FRAMES = {'wide': (900, 560), 'min': (400, 320)}
DIR_ENV = 'TMP TEMP TMPDIR HOME USERPROFILE APPDATA LOCALAPPDATA XDG_CACHE_HOME XDG_CONFIG_HOME'.split()
CHECK_ENV = 'TMP TEMP TMPDIR HOME USERPROFILE APPDATA LOCALAPPDATA'.split()
TIMEOUT_S = 15
SAMPLE_WAIT_MS = 2
PAIRS = 12
WARMUP = 2

P = C.c_void_p
H = W.HANDLE
D = W.DWORD
S = C.c_size_t
Q = C.c_int64


class Security(C.Structure):
    _fields_ = [('size', D), ('descriptor', P), ('inherit', W.BOOL)]


class Startup(C.Structure):
    _fields_ = [('size', D), ('reserved', W.LPWSTR), ('desktop', W.LPWSTR),
                ('title', W.LPWSTR), ('x', D), ('y', D), ('x_size', D), ('y_size', D),
                ('x_chars', D), ('y_chars', D), ('fill', D), ('flags', D),
                ('show', W.WORD), ('reserved2_size', W.WORD), ('reserved2', P),
                ('stdin', H), ('stdout', H), ('stderr', H)]


class StartupEx(C.Structure):
    _fields_ = [('startup', Startup), ('attributes', P)]


class Process(C.Structure):
    _fields_ = [('process', H), ('thread', H), ('pid', D), ('tid', D)]


class BasicLimits(C.Structure):
    _fields_ = [('process_time', Q), ('job_time', Q), ('flags', D),
                ('min_ws', S), ('max_ws', S), ('active_process_limit', D),
                ('affinity', S), ('priority', D), ('schedule', D)]


class JobLimits(C.Structure):
    _fields_ = [('basic', BasicLimits), ('io_counters', C.c_uint64 * 6),
                ('process_limit', S), ('job_limit', S),
                ('peak_process_commit', S), ('peak_job_commit', S)]


class JobAccounting(C.Structure):
    _fields_ = [('user', Q), ('kernel', Q), ('period_user', Q), ('period_kernel', Q),
                ('faults', D), ('total', D), ('active', D), ('terminated', D)]


class Memory(C.Structure):
    _fields_ = [('size', D), ('faults', D)] + [(name, S) for name in (
        'peak_ws', 'ws', 'peak_paged', 'paged', 'peak_nonpaged', 'nonpaged',
        'commit', 'peak_commit', 'private')]


class HighContrast(C.Structure):
    _fields_ = [('size', D), ('flags', D), ('scheme', W.LPWSTR)]


def require(ok, message):
    if not ok:
        raise ValueError(message)


def win(ok):
    if not ok:
        raise C.WinError(C.get_last_error())
    return ok


class Handle:
    def __init__(self, value, close):
        if not value or value == P(-1).value:
            raise C.WinError(C.get_last_error())
        self.value = value
        self._close = close

    def close(self):
        if self.value is not None:
            self._close(self.value)
            self.value = None


class Win:
    def __init__(self):
        kernel = C.WinDLL('kernel32.dll', use_last_error=True, winmode=0x800)
        user = C.WinDLL('user32.dll', use_last_error=True, winmode=0x800)

        def bind(name, result, *args, dll=kernel):
            fn = getattr(dll, name)
            fn.restype = result
            fn.argtypes = args
            setattr(self, name, fn)

        bool_ = W.BOOL
        bind('CloseHandle', bool_, H)
        bind('CreateFileW', H, W.LPCWSTR, D, D, C.POINTER(Security), D, D, H)
        bind('CreatePipe', bool_, C.POINTER(H), C.POINTER(H), C.POINTER(Security), D)
        bind('ReadFile', bool_, H, P, D, C.POINTER(D), P)
        bind('CreateJobObjectW', H, P, W.LPCWSTR)
        bind('SetInformationJobObject', bool_, H, C.c_int, P, D)
        bind('QueryInformationJobObject', bool_, H, C.c_int, P, D, C.POINTER(D))
        bind('InitializeProcThreadAttributeList', bool_, P, D, D, C.POINTER(S))
        bind('UpdateProcThreadAttribute', bool_, P, D, S, P, S, P, C.POINTER(S))
        bind('DeleteProcThreadAttributeList', None, P)
        bind('CreateProcessW', bool_, W.LPCWSTR, W.LPWSTR, P, P, bool_, D, P, W.LPCWSTR,
             C.POINTER(StartupEx), C.POINTER(Process))
        bind('WaitForSingleObject', D, H, D)
        bind('GetExitCodeProcess', bool_, H, C.POINTER(D))
        bind('GetProcessTimes', bool_, H, *([C.POINTER(W.FILETIME)] * 4))
        bind('K32GetProcessMemoryInfo', bool_, H, C.POINTER(Memory), D)
        bind('GetGuiResources', D, H, D, dll=user)
        bind('GetSysColor', D, C.c_int, dll=user)
        bind('SystemParametersInfoW', bool_, D, D, P, D, dll=user)

    def handle(self, value, stack):
        holder = Handle(value, self.CloseHandle)
        stack.callback(holder.close)
        return holder

    def pipe(self, stack, security):
        read, write = H(), H()
        win(self.CreatePipe(C.byref(read), C.byref(write), C.byref(security), 0))
        return self.handle(read.value, stack), self.handle(write.value, stack)

    def exited(self, process, ms=0):
        result = self.WaitForSingleObject(process, ms)
        if result == 0:
            return True
        if result == 258:  # WAIT_TIMEOUT
            return False
        raise C.WinError(C.get_last_error())

    def query_job(self, job, info_class, value):
        win(self.QueryInformationJobObject(job, info_class, C.byref(value), C.sizeof(value), None))
        return value

    def memory(self, process):
        counters = Memory(size=C.sizeof(Memory))
        if not self.K32GetProcessMemoryInfo(process, C.byref(counters), counters.size):
            return {'winerror': C.get_last_error()}
        return {'private_bytes': counters.private, 'working_set_bytes': counters.ws,
                'os_peak_commit_bytes': counters.peak_commit, 'os_peak_working_set_bytes': counters.peak_ws}

    def gui(self, process, kind):
        C.set_last_error(0)
        count = self.GetGuiResources(process, kind)
        error = C.get_last_error() if count == 0 else 0
        return {'winerror': error} if error else count

    def cpu(self, process):
        creation, exit_, kernel, user = (W.FILETIME() for _ in range(4))
        win(self.GetProcessTimes(process, C.byref(creation), C.byref(exit_), C.byref(kernel), C.byref(user)))

        def ticks(ft):
            return (ft.dwHighDateTime << 32) | ft.dwLowDateTime

        return {'user_100ns': ticks(user), 'kernel_100ns': ticks(kernel)}

    def palette(self):
        hc = HighContrast(size=C.sizeof(HighContrast))
        # Read only; the fixed-palette frame landmarks below require normal contrast.
        win(self.SystemParametersInfoW(0x0042, hc.size, C.byref(hc), 0))
        require(not hc.flags & 1, 'High contrast is not covered by this frame validator; no settings changed')
        color = self.GetSysColor(5)  # COLOR_WINDOW, COLORREF is 0x00BBGGRR
        return color & 255, (color >> 8) & 255, (color >> 16) & 255


def checked(path, kind, drives=('F:',)):
    require(path.is_absolute() and path.drive.upper() in drives and '..' not in path.parts,
            f'Expected an absolute local path: {path}')
    for node in (*reversed(path.parents), path):
        info = node.lstat()
        require(not info.st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT,
                f'Reparse point refused: {node}')
        mode = stat.S_IFREG if node == path and kind == 'file' else stat.S_IFDIR
        require(stat.S_IFMT(info.st_mode) == mode, f'Unexpected file type: {node}')
    require(path.resolve(strict=True) == path, f'Unexpected resolved path: {path}')
    return path


def open_locked(api, path, stack):
    # FILE_SHARE_READ only: keep the hashed inputs open against ordinary writes/replacement.
    raw = Handle(api.CreateFileW(str(path), 0x80000000, 1, None, 3, 0x80, None), api.CloseHandle)
    try:
        fd = msvcrt.open_osfhandle(raw.value, os.O_RDONLY | os.O_BINARY)
    except BaseException:
        raw.close()
        raise
    try:
        stream = stack.enter_context(os.fdopen(fd, 'rb'))
    except BaseException:
        os.close(fd)
        raise
    require(os.fstat(stream.fileno()).st_nlink == 1, f'Hard-linked input refused: {path}')
    return stream


def fingerprint(stream, path, expected=None):
    stream.seek(0)
    digest = hashlib.file_digest(stream, 'sha256').hexdigest()
    require(expected is None or digest == expected, f'SHA-256 mismatch for {path}: {digest}')
    return {'path': str(path), 'sha256': digest, 'bytes': os.fstat(stream.fileno()).st_size}


def console_pe(stream, path):
    stream.seek(0)
    dos = stream.read(64)
    require(len(dos) == 64 and dos[:2] == b'MZ', f'Not an EXE: {path}')
    offset = struct.unpack_from('<I', dos, 60)[0]
    require(64 <= offset <= os.fstat(stream.fileno()).st_size - 94, f'Invalid PE offset: {path}')
    stream.seek(offset)
    pe = stream.read(94)
    require(pe[:4] == b'PE\0\0' and struct.unpack_from('<H', pe, 4)[0] == 0x8664
            and struct.unpack_from('<H', pe, 20)[0] >= 70
            and struct.unpack_from('<H', pe, 22)[0] & 0x2002 == 0x0002
            and struct.unpack_from('<H', pe, 24)[0] == 0x020b
            and struct.unpack_from('<H', pe, 92)[0] == 3, f'Not an AMD64 console EXE: {path}')


class FrameReader:
    def __init__(self, api, read, size):
        self.data = C.create_string_buffer(size + 1)
        self.received = 0
        self.full_ns = None
        self.extra = False
        self.error = None
        self.eof = False
        self.ready = threading.Event()
        self.thread = threading.Thread(target=self.read, args=(api, read, size), daemon=True)

    def read(self, api, read, size):
        try:
            count = D()
            self.ready.set()
            while True:
                left = size - self.received if self.full_ns is None else 1
                ok = api.ReadFile(read, C.byref(self.data, self.received), left, C.byref(count), None)
                now = time.perf_counter_ns()
                if not ok:
                    error = C.get_last_error()
                    if error == 109:  # ERROR_BROKEN_PIPE: all output handles closed
                        self.eof = True
                        return
                    raise C.WinError(error)
                if count.value == 0:  # zero-length write does not prove EOF
                    continue
                if self.full_ns is not None:
                    self.extra = True
                    return
                self.received += count.value
                if self.received == size:
                    self.full_ns = now
        except Exception as exc:
            self.error = str(exc)


def elapsed(stamp, origin):
    return stamp - origin if stamp is not None else None


def capture(api, exe, flag, work, env_block, stderr_path, size, row):
    with ExitStack() as stack:
        security = Security(C.sizeof(Security), None, True)
        job = api.handle(api.CreateJobObjectW(None, None), stack)
        limits = JobLimits()
        limits.basic.flags = 0x2000 | 0x0008  # KILL_ON_JOB_CLOSE | ACTIVE_PROCESS
        limits.basic.active_process_limit = 1
        win(api.SetInformationJobObject(job.value, 9, C.byref(limits), C.sizeof(limits)))
        inp, no_input = api.pipe(stack, security)
        no_input.close()  # stdin EOF, not the user's console or files
        out, writer = api.pipe(stack, security)
        err = api.handle(api.CreateFileW(str(stderr_path), 0x40000000, 1, C.byref(security),
                                        1, 0x80, None), stack)  # CREATE_NEW

        length = S()
        C.set_last_error(0)
        api.InitializeProcThreadAttributeList(None, 2, 0, C.byref(length))
        require(C.get_last_error() == 122 and length.value, 'Cannot size process attributes')
        attr = C.create_string_buffer(length.value)
        win(api.InitializeProcThreadAttributeList(attr, 2, 0, C.byref(length)))
        stack.callback(api.DeleteProcThreadAttributeList, attr)
        handles = (H * 3)(inp.value, writer.value, err.value)
        jobs = (H * 1)(job.value)
        # HANDLE_LIST and JOB_LIST: just our stdio, atomically in the job before execution.
        win(api.UpdateProcThreadAttribute(attr, 0, 0x00020002, handles, C.sizeof(handles), None, None))
        win(api.UpdateProcThreadAttribute(attr, 0, 0x0002000d, jobs, C.sizeof(jobs), None, None))
        start_info = StartupEx()
        start_info.startup = Startup(size=C.sizeof(StartupEx), flags=0x101, show=0,
                                     stdin=inp.value, stdout=writer.value, stderr=err.value)
        start_info.attributes = C.cast(attr, P)
        proc = Process()
        command = C.create_unicode_buffer(subprocess.list2cmdline([str(exe), flag]))
        # A windowless console can still allocate a helper process. Detach from
        # the console entirely and use only the explicit handles above. Keep
        # the one-process job and accounting checks for both hosts.
        flags = 0x00000008 | 0x00080000 | 0x00000400  # detached, extended startup, Unicode env
        exe_name, cwd = str(exe), str(work)
        reader = FrameReader(api, out.value, size)
        start_ns = None
        snapshots = row['live_samples'] = []
        reader.thread.start()
        try:
            require(reader.ready.wait(TIMEOUT_S), 'Pipe reader did not start')
            start_ns = time.perf_counter_ns()
            created = api.CreateProcessW(exe_name, command, None, None, True, flags, env_block, cwd,
                                         C.byref(start_info), C.byref(proc))
            win(created)
            process = api.handle(proc.process, stack)
            api.handle(proc.thread, stack).close()
            writer.close()
            inp.close()
            err.close()
            deadline = start_ns + TIMEOUT_S * 1_000_000_000
            while not api.exited(process.value):
                require(not reader.extra and not reader.error, reader.error or 'Extra bytes on stdout')
                t0 = time.perf_counter_ns()
                require(t0 < deadline, 'Timed out waiting for check process')
                memory = api.memory(process.value)
                gdi, user = api.gui(process.value, 0), api.gui(process.value, 1)
                t1 = time.perf_counter_ns()
                alive = not api.exited(process.value)
                snapshots.append({'begin_ns': t0 - start_ns, 'end_ns': t1 - start_ns,
                                  'still_live': alive, 'memory': memory, 'gdi': gdi, 'user_objects': user})
                if not alive or api.exited(process.value, SAMPLE_WAIT_MS):
                    break
            row['exit_observed_ns'] = time.perf_counter_ns() - start_ns
            code = D()
            win(api.GetExitCodeProcess(process.value, C.byref(code)))
            row['exit_code'] = code.value
            row['cpu'] = api.cpu(process.value)
            row['memory_after_exit'] = api.memory(process.value)
            row['job_process_peak_commit_bytes'] = api.query_job(job.value, 9, JobLimits()).peak_process_commit
            counts = api.query_job(job.value, 1, JobAccounting())
            row['job_processes'] = {'total': counts.total, 'active': counts.active,
                                    'terminated_for_limit': counts.terminated}
            reader.thread.join(max(0, deadline - time.perf_counter_ns()) / 1e9)
            require(not reader.thread.is_alive(), 'Timed out draining stdout')
            require(counts.total == 1 and counts.terminated == 0, 'Expected exactly one process in the job')
            require(code.value == 0, f'Nonzero exit: {code.value:#x}; see {stderr_path.name}')
            require(not reader.error, reader.error)
            require(reader.eof and reader.received == size and not reader.extra,
                    f'Invalid stdout: expected {size} BGRX bytes and EOF')
            return reader.data.raw[:size]
        finally:
            writer.close()
            job.close()  # on any error kill only the process in this run's job
            reader.thread.join(TIMEOUT_S)
            row['frame_read_ns'] = elapsed(reader.full_ns, start_ns)
            row['stdout_bytes_read'] = reader.received + int(reader.extra)
            row['stdout_eof'] = reader.eof
            row['stdout_extra'] = reader.extra
            row['stdout_error'] = reader.error


def rgb_text(rgb):
    return '#' + bytes(rgb).hex()


def validate(raw, width, height, case, host, window):
    require(len(raw) == width * height * 4 and not any(raw[3::4]), 'Invalid BGRX length or X channel')

    def pixel(x, y):
        i = 4 * (y * width + x)
        return raw[i + 2], raw[i + 1], raw[i]

    def colors(box):
        left, top, right, bottom = box
        return (pixel(x, y) for y in range(top, bottom) for x in range(left, right))

    band = (0x10, 0x1b, 0x28)
    focus = (0x8c, 0xe5, 0xd2)
    ink = (0xf4, 0xf8, 0xfa)
    background = (0xef, 0xf4, 0xf7) if host == 'A' and case == 'wide' else window
    # Wide is default left dock. Min moves the dock to the bottom above the
    # system band and enables captions; the notice occupies the edit center.
    if case == 'wide':
        x, y = width // 2, height // 2
        bg_box = (x - 8, y - 8, x + 8, y + 8)
        band_y, doc1, doc2 = y, (8, 8, 100, 52), (8, 64, 100, 108)
    else:
        x, y = 4, height // 2
        bg_box = (1, y - 8, 7, y + 8)
        band_y, doc1, doc2 = height - 60, (8, 222, 108, 266), (120, 222, 220, 266)
    require(all(p == background for p in colors(bg_box)),
            f'{host}/{case}: missing work-area background (expected {rgb_text(background)})')
    require(pixel(1, band_y) == band and pixel(width - 2, height - 2) == band,
            f'{host}/{case}: missing dock or system band')
    first, second = list(colors(doc1)), list(colors(doc2))
    focus_count, ink_first, ink_second = first.count(focus), first.count(ink), second.count(ink)
    require(focus_count > 50 and min(ink_first, ink_second) > 20 and first != second,
            f'{host}/{case}: missing focused receipt or book ink')
    editor = None
    if case == 'min':
        editor = [sum(p != window for p in colors(box)) for box in
                  ((8, 8, 197, 51), (203, 8, 392, 51), (8, 113, 392, 143))]
        require(min(editor) > 30, f'{host}/{case}: missing editor controls')
    return {'center_rgb': rgb_text(pixel(width // 2, height // 2)),
            'work_area_probe': {'xy': [x, y], 'rgb': rgb_text(background)},
            'receipt_focus_pixels': focus_count, 'receipt_ink_pixels': ink_first,
            'book_ink_pixels': ink_second, 'editor_non_background_pixels': editor}


def png(path, bgrx, width, height):
    rgb = bytearray(width * height * 3)
    rgb[0::3], rgb[1::3], rgb[2::3] = bgrx[2::4], bgrx[1::4], bgrx[0::4]
    stride = width * 3
    rows = b''.join(b'\0' + rgb[i:i + stride] for i in range(0, len(rgb), stride))

    def chunk(tag, data):
        return struct.pack('>I', len(data)) + tag + data + struct.pack('>I', zlib.crc32(tag + data))

    with path.open('xb') as f:
        f.write(b'\x89PNG\r\n\x1a\n')
        f.write(chunk(b'IHDR', struct.pack('>IIBBBBB', width, height, 8, 2, 0, 0, 0)))
        f.write(chunk(b'IDAT', zlib.compress(rows)))
        f.write(chunk(b'IEND', b''))


def frame_diff(path, a, b, width, height, case, window):
    diff = bytearray(len(a))
    count = palette_pair_count = total = maximum = 0
    left, top, right, bottom = width, height, 0, 0
    native_bg, rust_bg = b'\xf7\xf4\xef', bytes(reversed(window))
    for i in range(0, len(a), 4):
        if a[i:i + 3] == b[i:i + 3]:
            continue
        delta = [abs(a[i + j] - b[i + j]) for j in range(3)]
        diff[i:i + 3] = bytes(delta)
        y, x = divmod(i // 4, width)
        left, top, right, bottom = min(left, x), min(top, y), max(right, x + 1), max(bottom, y + 1)
        count += 1
        total += sum(delta)
        maximum = max(maximum, *delta)
        if case == 'wide' and a[i:i + 3] == native_bg and b[i:i + 3] == rust_bg:
            palette_pair_count += 1
    png(path, diff, width, height)
    return {'png': path.name, 'different_pixels': count, 'different_fraction': count / (width * height),
            'bounds_xyxy_exclusive': [left, top, right, bottom] if count else None,
            'mean_abs_channel_delta_all_pixels': total / (width * height * 3), 'max_abs_channel_delta': maximum,
            'matching_wide_background_substitution_pixels': palette_pair_count,
            'changed_pixels_other_than_that_color_pair': count - palette_pair_count}


def plan():
    rows = []
    for stage, repeats, orders in [('warmup_aa', WARMUP, ('AA',)), ('aa', PAIRS, ('AA',)),
                                  ('warmup_abba', WARMUP, ('AB', 'BA')), ('abba', PAIRS, ('AB', 'BA'))]:
        for block in range(1, repeats + 1):
            for order in orders:
                for case in FRAMES:
                    pair = f'{stage}-{block:02d}-{order}-{case}'
                    for position, host in enumerate(order, 1):
                        rows.append({'seq': len(rows) + 1, 'stage': stage, 'block': block, 'order': order,
                                     'pair': pair, 'position': position, 'host': host, 'case': case,
                                     'flag': '--frame-' + case})
    return rows


def metrics(row):
    before = [s for s in row['live_samples'] if s['still_live'] and s['end_ns'] <= row['frame_read_ns']]
    live_mem = [s for s in before if 'private_bytes' in s['memory']]
    last = live_mem[-1] if live_mem else None
    last_mem = last['memory'] if last else {}
    row['instantaneous_sample_end_ns'] = last['end_ns'] if last else None
    live = [s['memory'] for s in row['live_samples']]
    observed_peak = max((m.get('os_peak_working_set_bytes', 0) for m in live), default=0)
    final_peak = row['memory_after_exit'].get('os_peak_working_set_bytes', 0)
    observed_commit = max((m.get('os_peak_commit_bytes', 0) for m in live), default=0)
    final_commit = row['memory_after_exit'].get('os_peak_commit_bytes', 0)
    job_commit = row['job_process_peak_commit_bytes']
    private_peak = max(job_commit, final_commit)
    if private_peak == 0 or private_peak < observed_commit:
        private_peak = None
    row['private_commit_peak_source'] = (
        None if private_peak is None else 'job' if job_commit >= final_commit else 'final_process_counter')
    for field in ('gdi', 'user_objects'):
        counts = [s[field] for s in before if isinstance(s[field], int)]
        row[field + '_max_live_before_frame'] = max(counts, default=None)
    cpu = row['cpu']
    return {'frame_ms': row['frame_read_ns'] / 1e6,
            'cpu_ms': (cpu['user_100ns'] + cpu['kernel_100ns']) / 10000,
            'private_bytes_live': last_mem.get('private_bytes'),
            'working_set_bytes_live': last_mem.get('working_set_bytes'),
            'private_commit_peak_bytes': private_peak,
            'private_commit_peak_live_lower_bound_bytes': observed_commit or None,
            'working_set_peak_bytes': final_peak if final_peak > 0 and final_peak >= observed_peak else None,
            'working_set_peak_live_lower_bound_bytes': observed_peak or None}


def distribution(values):
    present = [v for v in values if v is not None]
    return {'n': len(present), 'expected_n': len(values),
            'median': statistics.median(present) if present else None,
            'min': min(present, default=None), 'max': max(present, default=None)}


def first_action_gate(aa, ab, ba):
    """Use complete pairs only. The historical descriptive stats remain in ms."""
    def ns(row):
        metrics = row['metrics']
        ms = metrics['first_focus_to_frame_ms']
        if 'first_focus_to_frame_ns' in metrics:
            value = metrics['first_focus_to_frame_ns']
        else:
            # Legacy logs: only accept a reversible whole-ns sample. At this
            # magnitude adjacent ns are distinct even after conversion to ms.
            require(0 <= ms < 2**31, 'Ambiguous legacy first-action time')
            value = round(ms * 1_000_000)
        require(type(value) is int and value >= 0 and value / 1_000_000 == ms,
                'Inconsistent first-action time')
        return value

    def twice_median(values):
        ordered = sorted(values)
        return ordered[(len(ordered) - 1) // 2] + ordered[len(ordered) // 2]

    noise = max(abs(ns(y) - ns(x)) for x, y in aa)
    # Normalize both orders to (control, candidate) before taking differences.
    forward = [(ns(x), ns(y)) for x, y in ab]
    reverse = [(ns(x), ns(y)) for y, x in ba]
    a, b = map(twice_median, zip(*(forward + reverse)))
    by_order = [twice_median(y - x for x, y in pairs) for pairs in (forward, reverse)]
    # 40 times max(500,000 ns, median(A)/20), including half-ns medians.
    limit = max(40 * 500_000, a)
    reasons = ['AA'] if 40 * noise >= limit else []
    reasons.extend(label for label, delta in zip(('overall', 'AB', 'BA'), (b - a, *by_order))
                   if 20 * delta > limit)
    return dict(veto=bool(reasons), budget_ms=limit / 40_000_000, reasons=reasons)


# Formats emitted by bench05 (frame), bench06 (cold/warm/move), and this runner.
COLD_METRICS = {'frame_ms', 'cpu_ms', 'private_commit_peak_bytes', 'working_set_peak_bytes'}
FRAME_METRICS = COLD_METRICS | {'private_bytes_live', 'working_set_bytes_live',
                               'private_commit_peak_live_lower_bound_bytes', 'working_set_peak_live_lower_bound_bytes'}
WARM_METRICS = {'setup_ms', 'first_ms', 'second_ms', 'warm_ms', 'warm_private',
                'warm_ws', 'reset_private', 'reset_ws'}
FIRST_ACTION_MS = 'first_focus_to_frame_ms'
FIRST_ACTION_NS = 'first_focus_to_frame_ns'
LEGACY_MOVE_METRICS = WARM_METRICS | {'focus_to_frame_ms'}
MOVE_METRICS = LEGACY_MOVE_METRICS | {FIRST_ACTION_MS}
SHORT_MOVE_METRICS = ({FIRST_ACTION_MS}, {FIRST_ACTION_MS, 'frame_ms'})
METRIC_FORMATS = {
    'cold': (COLD_METRICS,),
    'warm': (WARM_METRICS,),
    'move': (MOVE_METRICS, WARM_METRICS, LEGACY_MOVE_METRICS, *SHORT_MOVE_METRICS),
    # The untagged runner also accepts the minimal standalone replay fixtures.
    None: (FRAME_METRICS, {'frame_ms'}, MOVE_METRICS, *SHORT_MOVE_METRICS),
}


def summarize(rows, case):
    scored_stages = ('aa', 'abba')
    expected = {(row['pair'], row['position']): row for row in plan()
                if row['case'] == case and row['stage'] in scored_stages}
    pair_ids = {pair for pair, _ in expected}
    formats = set()
    series = None
    samples = {}
    for row in rows:
        pair, position = row.get('pair'), row.get('position')
        if not (isinstance(pair, str) and pair in pair_ids
                or row.get('case') == case and row.get('stage') in scored_stages):
            continue
        require(isinstance(pair, str) and type(position) is int,
                f'{case}: invalid comparison pair or position')
        slot = pair, position
        require(slot in expected, f'{case}: unexpected comparison slot {slot!r}')
        require(slot not in samples, f'{case}: duplicate comparison slot {slot!r}')
        # A capture can have metrics before its frame has passed validation.
        require(row.get('status', 'ok') == 'ok',
                f'{case}: unsuccessful measurement in {pair}, position {position}')
        planned = expected[slot]
        block = row.get('block')
        comparison, route, kind = (row.get(k) for k in ('comparison', 'route', 'kind'))
        if comparison is not None:
            # bench05 projects the slot without block; its exact pair ID encodes it.
            require(comparison in ('glass', 'gdi') and kind is None
                    and route == ('A' if planned['host'] == 'A' else comparison),
                    f'{case}: invalid legacy route')
            block = row.get('block', planned['block'])
        elif route is not None or kind is not None:
            require(route in ('glass', 'gdi') and kind in ('cold', 'warm', 'move'),
                    f'{case}: invalid comparison route')
        # Never combine runs from different renderers or different workloads.
        identity = comparison, comparison or route, kind
        if series is None:
            series = identity
        require(series == identity, f'{case}: mixed comparison series')
        require(type(block) is int and block == planned['block']
                and all(row.get(key) == planned[key] for key in ('stage', 'order', 'host', 'case')),
                f'{case}: comparison slot {slot!r} does not match the plan')
        values = row.get('metrics')
        require(isinstance(values, dict) and values, f'{case}: missing metrics at {slot!r}')
        names = values.keys() - {FIRST_ACTION_NS}
        allowed = (FRAME_METRICS,) if comparison is not None else METRIC_FORMATS[kind]
        require(names in allowed, f'{case}: unexpected metric format at {slot!r}')
        # Only the optional precision channel can vary within a series.
        formats.add(frozenset(names))
        require(len(formats) == 1, f'{case}: inconsistent metrics at {slot!r}')
        for key in names:
            value = values[key]
            types = (int, float) if key.endswith('_ms') else (int,)
            require(value is None or type(value) in types and 0 <= value < float('inf'),
                    f'{case}: invalid numeric metric {key} at {slot!r}')
        if FIRST_ACTION_NS in values:
            require(FIRST_ACTION_MS in names, f'{case}: missing first action at {slot!r}')
            ns, ms = values[FIRST_ACTION_NS], values[FIRST_ACTION_MS]
            require(type(ns) is int and ns >= 0 and (ms is None or ns / 1_000_000 == ms),
                    f'{case}: inconsistent first-action time at {slot!r}')
        if kind == 'move' and FIRST_ACTION_MS not in names:
            # Pre-gate 06/07 archives remain descriptive; never substitute
            # first_ms or the average of later frames for the missing first action.
            row = dict(row, metrics=dict(values, first_focus_to_frame_ms=None))
        samples[slot] = row
    require(expected and len(samples) == len(expected), f'{case}: unbalanced comparison')
    groups = {order: {} for order in ('AA', 'AB', 'BA')}
    for slot, planned in expected.items():
        groups[planned['order']].setdefault(planned['pair'], []).append(samples[slot])
    aa, ab, ba = (list(groups[order].values()) for order in groups)
    result = {}
    for key in aa[0][0]['metrics']:
        if key == 'first_focus_to_frame_ns':
            continue  # Raw precision for the gate, not another reported metric.
        def pair_values(pair):
            return tuple(row['metrics'][key] for row in pair)

        aa1, aa2 = zip(*(pair_values(pair) for pair in aa))
        ab_a, ab_b = zip(*(pair_values(pair) for pair in ab))
        ba_b, ba_a = zip(*(pair_values(pair) for pair in ba))

        def delta(a, b):
            return None if a is None or b is None else b - a

        data = result[key] = {
            'aa_first': distribution(aa1), 'aa_second': distribution(aa2),
            'a': distribution(ab_a + ba_a), 'b': distribution(ab_b + ba_b),
            'aa_abs_pair_delta': distribution([abs(b - a) if a is not None and b is not None else None
                                                for a, b in zip(aa1, aa2)]),
            'ab_b_minus_a': distribution([delta(a, b) for a, b in zip(ab_a, ab_b)]),
            'ba_b_minus_a': distribution([delta(a, b) for a, b in zip(ba_a, ba_b)]),
        }
        if key.endswith('_lower_bound_bytes'):
            data['status'] = 'observed_lower_bound_only'
            continue
        if any(s['n'] != s['expected_n'] for s in data.values()) or not data['a']['median']:
            data['status'] = 'insufficient_complete_pairs_or_zero_baseline'
            if key == 'first_focus_to_frame_ms':
                data['first_action_gate'] = dict(veto=True, budget_ms=None, reasons=['insufficient_data'])
            continue
        a, b = data['a']['median'], data['b']['median']
        change = b - a
        by_order = [data[order]['median'] for order in ('ab_b_minus_a', 'ba_b_minus_a')]
        noise = data['aa_abs_pair_delta']['max']
        # A prospective veto, independent of the historical distinguishability test.
        # Passing one comparison is not approval to promote a renderer.
        if key == 'first_focus_to_frame_ms':
            data['first_action_gate'] = first_action_gate(aa, ab, ba)
        floor = {'frame_ms': 2, 'cpu_ms': 1}.get(key, 0)
        material = max(noise, .05 * a, floor)
        review = max(noise, (.20 if key.endswith('_ms') else .15) * a, floor)
        increase = min(change, *by_order)
        decrease = -max(change, *by_order)
        status = ('repeated_regression_review_before_advancing' if increase > review else
                  'higher_in_both_orders' if increase > material else
                  'lower_in_both_orders' if decrease > material else 'not_distinguished_in_both_orders')
        data.update(status=status, b_minus_a=change, b_minus_a_percent=100 * change / a,
                    distinguish_threshold=material, regression_review_threshold=review)
    return result


def write_json(path, value):
    with path.open('x', encoding='utf-8', newline='\n') as f:
        json.dump(value, f, indent=2, ensure_ascii=False, allow_nan=False)
        f.write('\n')


def main():
    parser = argparse.ArgumentParser(allow_abbrev=False, description=__doc__)
    parser.add_argument('--cache', required=True, help='12 lowercase hex digits of the Rust build directory')
    parser.add_argument('--sha', required=True, help='known SHA-256 of the Rust release check host')
    args = parser.parse_args()
    require(re.fullmatch('[0-9a-f]{12}', args.cache), 'Invalid --cache')
    require(args.sha.lower() == '30e596f8813d989b8eefe7fcffedb64ace43f0d159db2536f3ad41833ea273cf',
            'Only the pre-workspace Rust control renders the same task as C++ 03')
    require(sys.platform == 'win32' and C.sizeof(P) == 8 and sysconfig.get_platform() == 'win-amd64',
            'Use Windows AMD64 Python')
    require(sys.dont_write_bytecode and sys.flags.isolated and sys.flags.no_site and sys.flags.utf8_mode == 1,
            'Use Python -B -I -S -X utf8')
    root = checked(Path.cwd(), 'dir')
    script = checked(Path(__file__).absolute(), 'file')
    require(script == root / 'rust' / 'compare.py', 'Run rust/compare.py from the repository root on F:')
    python = checked(Path(sys.executable), 'file', ('E:', 'F:'))
    target = checked(root / 'target', 'dir')
    for name in CHECK_ENV:
        require(Path(os.environ.get(name, '')) == target, f'{name} must point to the repository target/')
    paths = {'A': checked(target / CONTROL, 'file'),
             'B': checked(target / f'rust-{args.cache}' / f'checks-{args.sha.lower()}.exe', 'file')}
    api = Win()
    with ExitStack() as stack:
        streams = {key: open_locked(api, path, stack) for key, path in {**paths, 'script': script}.items()}
        inputs = {key: fingerprint(streams[key], path, {'A': CONTROL_SHA, 'B': args.sha.lower()}.get(key))
                  for key, path in {**paths, 'script': script}.items()}
        for key, path in paths.items():
            console_pe(streams[key], path)
        window = api.palette()
        dest = target / ('compare-' + secrets.token_hex(6))
        dest.mkdir()
        checked(dest, 'dir')
        work = dest / 'work'
        work.mkdir()
        checked(work, 'dir')
        env = dict.fromkeys(DIR_ENV, str(work))
        env['PATH'] = str(work)
        env_block = C.create_unicode_buffer('\0'.join(f'{key}={env[key]}' for key in sorted(env)) + '\0')
        schedule = plan()
        print(f'Output: {dest}', flush=True)
        write_json(dest / 'parameters.json', {
            'inputs': inputs, 'python': {'path': str(python), 'version': sys.version, 'flags': '-B -I -S -X utf8'},
            'windows_version': list(sys.getwindowsversion()), 'cache': args.cache,
            'utc_start': time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime()),
            'cwd': str(work), 'child_env': env, 'frames_px': FRAMES, 'synthetic_dpi': 96,
            'pixel_format': 'top-down BGRX, X=0', 'window_rgb': rgb_text(window),
            'scenario': 'one hidden GDI check process and one frame per invocation, no child processes',
            'provenance': 'A: native/build.py C++20 -O2 control 03; B: rust/build.py release check expected; verify B SHA independently',
            'sample_wait_ms': SAMPLE_WAIT_MS, 'timeout_s': TIMEOUT_S, 'schedule': schedule,
            'timer_resolution_s': time.get_clock_info('perf_counter').resolution,
            'timing': 'just before CreateProcessW to parent ReadFile returning the last frame bytes; includes launch and pipe transfer, not EOF/validation/PNG',
            'cpu': 'final GetProcessTimes user+kernel of only this process, including startup, output and exit; ticks are 100 ns units, not timing precision',
            'memory': 'instantaneous: last successful live sample completed before full read; peak private commit: OS job PeakProcessMemoryUsed / final PeakPagefileUsage (source per sample); peak WS: final OS high-water if available; missing peaks are null and live high-water is only a lower bound',
            'thresholds': 'max absolute A/A paired delta vs 5% of A vs floor (2 ms frame, 1 ms CPU); review uses 15% for memory or 20% for frame/CPU, with both order medians and aggregate beyond threshold',
        })
        seen, landmarks, rows = {}, {}, []
        with (dest / 'samples.jsonl').open('x', encoding='utf-8', newline='\n') as log:
            for item in schedule:
                row = dict(item)
                host, case = row['host'], row['case']
                width, height = FRAMES[case]
                key = host, case
                err = dest / f"{row['seq']:03d}-{host}-{case}.stderr"
                row['stderr'] = err.name
                try:
                    raw = capture(api, paths[host], row['flag'], work, env_block, err, width * height * 4, row)
                    row['frame_sha256'] = hashlib.sha256(raw).hexdigest()
                    row['metrics'] = metrics(row)
                    require(not any(work.iterdir()), 'Check host left files in isolated work directory')
                    require(err.stat().st_size == 0, f'Unexpected stderr: {err.name}')
                    if key not in seen:
                        landmarks[key] = validate(raw, width, height, case, host, window)
                        png(dest / f'{host}-{case}.png', raw, width, height)
                        seen[key] = raw
                    else:
                        require(seen[key] == raw, f'Unstable frame for {host}/{case}')
                    row['status'] = 'ok'
                    rows.append(row)
                except BaseException as exc:
                    row['status'] = 'error'
                    row['error'] = str(exc) or type(exc).__name__
                    raise
                finally:
                    log.write(json.dumps(row, ensure_ascii=False, allow_nan=False) + '\n')
                    log.flush()
        require(len(rows) == len(schedule) and api.palette() == window, 'Incomplete series or changed system background')
        for key, record in inputs.items():
            path = checked(Path(record['path']), 'file')
            require(fingerprint(streams[key], path, record['sha256']) == record, f'Input changed: {path}')
        summaries = {}
        for case, (width, height) in FRAMES.items():
            a, b = (seen[(host, case)] for host in 'AB')
            summaries[case] = {
                'frames': {host: {'png': f'{host}-{case}.png', **landmarks[(host, case)],
                                  'sha256_bgrx': hashlib.sha256(seen[(host, case)]).hexdigest(),
                                  'stable_samples': sum(r['host'] == host and r['case'] == case for r in rows)}
                           for host in 'AB'},
                'diff': frame_diff(dest / f'diff-{case}.png', a, b, width, height, case, window),
                'metrics': summarize(rows, case),
                'gui_live_diagnostics': {
                    stage: {host: {k: distribution([r[k] for r in rows if r['case'] == case
                                                    and r['stage'] == stage and r['host'] == host])
                                   for k in ('gdi_max_live_before_frame', 'user_objects_max_live_before_frame')}
                            for host in ('A' if stage.endswith('aa') else 'AB')}
                    for stage in ('warmup_aa', 'aa', 'warmup_abba', 'abba')},
            }
        write_json(dest / 'summary.json', {
            'status': 'complete', 'completed_frames': len(rows), 'cases': summaries,
            'pixel_note': 'Absolute RGB difference, no pixels masked. Rust wide center intentionally uses COLOR_WINDOW; the min editor work area uses it in both hosts. Matching the color pair alone does not prove equivalence.',
            'gui_note': 'Counts after warmup and across fresh one-frame launches are descriptive; neither CLI exposes pre/post full-cycle GDI/USER counts within a persistent host. Leak/stability across in-process cycles is not measured.',
            'not_measured': ['visible first frame', 'idle', 'interaction latency', 'GPU/VRAM', 'wakeups',
                             'in-process GDI/USER lifecycle stability'],
            'scope': 'Only the hidden-host scenario on this machine; not functional parity, release approval or an attribution to language.',
        })
        print(f'Complete: {dest / "summary.json"}', flush=True)


if __name__ == '__main__':
    try:
        main()
    except (OSError, ValueError) as error:
        raise SystemExit(f'Compare failed: {error}') from None
