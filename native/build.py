"""Local-only x64 build. Execute the isolated checks, never the desktop application."""
import argparse
import hashlib
import os
from pathlib import Path
import secrets
import struct
import subprocess
import sys
import zlib


def frame_png(raw, width, height):
    """Top-down BGRX memory bitmap, never a screen capture."""
    if len(raw) != width * height * 4:
        raise ValueError('Unexpected frame length')
    rgb = bytearray(width * height * 3)
    rgb[0::3], rgb[1::3], rgb[2::3] = raw[2::4], raw[1::4], raw[0::4]
    stride = width * 3
    rows = b''.join(b'\0' + rgb[i:i + stride] for i in range(0, len(rgb), stride))

    def chunk(tag, data):
        return struct.pack('>I', len(data)) + tag + data + struct.pack('>I', zlib.crc32(tag + data))

    header = struct.pack('>IIBBBBB', width, height, 8, 2, 0, 0, 0)
    return (b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', header) + chunk(b'IDAT', zlib.compress(rows))
            + chunk(b'IEND', b''))


def checked(p):
    p = Path(p)
    if not p.is_absolute() or p.drive.upper() not in ('E:', 'F:') or '..' in p.parts:
        raise ValueError('Expected an absolute local path on E: or F:')
    for node in [*reversed(p.parents), p]:
        if node.is_symlink() or node.is_junction():
            raise ValueError('Redirected path: ' + str(node))
    if p.resolve(strict=True) != p:
        raise ValueError('Unexpected path: ' + str(p))
    return p


def main():
    args = argparse.ArgumentParser(allow_abbrev=False)
    args.add_argument('--bin', required=True, help='Portable LLVM-MinGW bin directory')
    args.add_argument('--tests-only', action='store_true')
    opts = args.parse_args()
    root = Path.cwd()
    if sys.platform != 'win32' or root.drive.upper() != 'F:' or root != Path(__file__).absolute().parents[1]:
        raise SystemExit('Run from repository root on F: under Windows')
    checked(sys.executable)
    target = checked(root / 'target')
    if any(Path(os.environ.get(key, '')) != target for key in ('TMP', 'TEMP', 'TMPDIR')):
        raise SystemExit('Use the absolute repository target/ for TMP, TEMP, TMPDIR')
    tools = checked(opts.bin)
    cc = checked(tools / 'x86_64-w64-mingw32-clang++.exe')
    dump = checked(tools / 'llvm-objdump.exe')
    dest = target / ('win32-' + secrets.token_hex(6))
    dest.mkdir()
    checked(dest)
    env = dict.fromkeys('TMP TEMP TMPDIR HOME USERPROFILE APPDATA LOCALAPPDATA XDG_CACHE_HOME'.split(), str(dest))
    env['PATH'] = str(tools)
    flags = ['--no-default-config', '-stdlib=libc++', '-fuse-ld=lld', '-rtlib=compiler-rt', '-unwindlib=libunwind',
             '-std=c++20', '-static', '-O2', '-Wall', '-Wextra', '-Werror', '-DUNICODE', '-D_UNICODE', '-DNOMINMAX', '-Wl,--no-insert-timestamp']
    print('Output:', dest, flush=True)

    def run(command, **kw):
        completed = subprocess.run(command, cwd=dest, env=env, timeout=90, **kw)
        if completed.returncode:
            raise SystemExit(f'{Path(command[0]).name} failed: {completed.returncode}')
        return completed

    def build(src, name, extra):
        source = checked(root / 'native' / src)
        headers = ['core.hpp', 'windows.hpp', 'desk.hpp', 'ui.hpp', 'islands.hpp', 'glass.hpp']
        if src == 'checks.cpp':
            headers.extend(['desk_checks.hpp', 'island_checks.hpp', 'raster_checks.hpp',
                            'test_profile.hpp', 'profile_checks.hpp'])
        for header in headers:
            checked(source.with_name(header))
        exe = dest / name
        run([cc, *flags, *extra, source, '-o', exe, '-luser32', '-lgdi32'])
        checked(exe)
        info = run([dump, '-p', exe], stdout=subprocess.PIPE).stdout.decode('utf-8', 'replace')
        dlls = [x.split('DLL Name:')[1].strip() for x in info.splitlines() if 'DLL Name:' in x]
        if not dlls or any(x.lower() not in {'kernel32.dll', 'msvcrt.dll', 'user32.dll', 'gdi32.dll'} for x in dlls):
            raise SystemExit('Review unexpected imports: ' + repr(dlls))
        print(name, hashlib.sha256(exe.read_bytes()).hexdigest(), dlls, flush=True)
        return exe

    tests = build('checks.cpp', 'OptimaChecks.exe', [])
    # Exit status alone misses omitted test calls. Require the ordered group
    # signatures for each invocation, not the combined count of repeated cases.
    suites = {
        '': ('one-shot consent', 'second placement failure', 'hidden Win32 HWND:',
             'Win32 refused geometry:', 'hidden UI:', 'desk entry:', 'desk plan: 192 layouts,',
             'keyboard:', 'desk controls: 192 live layouts,', 'desk journey:',
             'simulated presentation:', 'islands entry:', 'islands:', 'pointer messages:',
             'close during capture:', 'GDI: separate unlabelled', 'per-document paint',
             'GDI: commit failure'),
        '--profile-write': ('isolated profile:',), '--profile-read': ('new process:',),
        '--profile-invalid': ('invalid profile:',), '--profile-denied': ('no live builder handle',),
        '--profile-hardlink': ('hard-linked file:',), '--profile-busy': ('occupied temporary:',),
        '--profile-apply-alt': ('alternative Apply:',), '--profile-read-alt': ('alternative restored:',),
    }

    verified = []
    def verify(flag='', stdin=subprocess.DEVNULL, cwd=dest):
        result = subprocess.run([tests, *([flag] if flag else [])], cwd=cwd, env=env,
                                stdin=stdin, stdout=subprocess.PIPE, timeout=90)
        lines = result.stdout.decode('utf-8', 'replace').splitlines()
        for line in lines:
            print(line, flush=True)
        if result.returncode:
            raise SystemExit(f'OptimaChecks.exe failed: {result.returncode}')
        passed = [line[5:] for line in lines if line.startswith('PASS ')]
        expected = suites[flag]
        if len(passed) != len(expected) or not all(s.startswith(k) for s, k in zip(passed, expected)):
            raise SystemExit(f'FAIL incomplete checks: {flag or "main"}')
        verified.append(flag)

    verify()
    for suffix, width, height in [('wide', 900, 560), ('min', 400, 320)]:
        raw = run([tests, '--frame-' + suffix], stdout=subprocess.PIPE).stdout
        with (dest / ('desk-' + suffix + '.png')).open('xb') as f:
            f.write(frame_png(raw, width, height))
    profile = dest / 'islands.bin'
    if os.path.lexists(profile):
        raise SystemExit('Unexpected profile before opt-in')
    verify('--profile-denied')
    session = dest / 'profile.session'
    session_flags = os.O_CREAT | os.O_EXCL | os.O_RDWR | os.O_BINARY | os.O_TEMPORARY
    with os.fdopen(os.open(session, session_flags), 'r+b') as marker:
        verify('--profile-denied')
        verify('--profile-denied', marker, target)
        exercise_profile(verify, profile, marker)
    if os.path.lexists(session):
        raise SystemExit('Builder session leaked')
    verify('--profile-denied')
    if verified != ['', *['--profile-denied'] * 3, '--profile-write', '--profile-read',
                    '--profile-hardlink', '--profile-busy', *['--profile-invalid'] * 7,
                    '--profile-apply-alt', '--profile-read-alt', '--profile-denied']:
        raise SystemExit('FAIL incomplete checks: invocation order')
    if not opts.tests_only:
        build('main.cpp', 'OptimaDesktop.exe', ['-municode', '-mwindows'])
        print('Application built; not launched.')


def exercise_profile(verify, profile, marker):
    dest = profile.parent
    verify('--profile-write', marker)
    verify('--profile-read', marker)
    if checked(profile).stat().st_nlink != 1:
        raise SystemExit('Unexpected profile link')
    # Retain the successful snapshot; damaged fixtures never overwrite it.
    original = profile.read_bytes()
    alias = dest / 'islands.link-test'
    os.link(profile, alias)
    verify('--profile-hardlink', marker)
    if not checked(alias).samefile(checked(profile)) or profile.read_bytes() != original:
        raise SystemExit('Hard-linked profile was replaced')
    alias.unlink()  # only the extra link created above in this run
    busy = dest / 'islands.bin.tmp'
    with busy.open('xb') as f:
        f.write(b'occupied')
    verify('--profile-busy', marker)
    if checked(busy).read_bytes() != b'occupied' or checked(profile).read_bytes() != original:
        raise SystemExit('Temporary collision changed fixture')
    busy.rename(dest / 'islands.occupied')
    good = dest / 'islands.valid'
    profile.rename(good)
    def record(data):
        return data + struct.pack('<I', zlib.crc32(data))

    if original != record(b'OP03' + bytes([1, 1, 0, 0, 1, 1, 1, 2])):
        raise SystemExit('Not the expected settings record')
    damaged = (record(b'OP03\x02' + original[5:12]), original[:1], original + b'!',
               original[:-1] + bytes([original[-1] ^ 1]), record(original[:5] + b'\x04' + original[6:12]),
               record(original[:7] + b'\x02' + original[8:12]), record(original[:11] + b'\x03'))
    for number, bad in enumerate(damaged):
        with profile.open('xb') as f:
            f.write(bad)
        verify('--profile-invalid', marker)
        if checked(profile).read_bytes() != bad:
            raise SystemExit('Invalid snapshot was changed')
        profile.rename(dest / f'islands.invalid-{number}')
    checked(good).rename(profile)
    if checked(profile).read_bytes() != original:
        raise SystemExit('Profile fixture mismatch')
    verify('--profile-apply-alt', marker)
    verify('--profile-read-alt', marker)
    if checked(profile).read_bytes() != record(b'OP03' + bytes([1, 3, 1, 1, 0, 0, 2, 1])):
        raise SystemExit('FAIL alternative profile: incorrect record')


if __name__ == '__main__':
    main()
