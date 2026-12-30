"""Capture an explicit, immutable sequence of navigation inputs on hidden HWNDs."""
from contextlib import ExitStack
from pathlib import Path
import argparse
import hashlib
import json
import os
import re
import runpy
import secrets
import subprocess
import sys
import threading


def reject_inputs(exe, dest, env, mode, require):
    # Each child owns its own session. Check the real pipe, not just the parser.
    with (dest/'rejections.log').open('x',encoding='utf8') as log:
        print(exe.name, mode, file=log, flush=True)
        for case in ('no-lf','overlong','foreign','outside','replay'):
            with ExitStack() as stack:
                child = stack.enter_context(subprocess.Popen([str(exe),mode],cwd=dest,env=env,
                    creationflags=0x8,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE))
                watchdog = threading.Timer(15, child.kill)
                watchdog.start()
                stack.callback(watchdog.cancel)
                stack.callback(child.kill)
                def read_frame(index):
                    m = re.fullmatch(rb'OP04 ([a-f0-9]+-[a-f0-9]+) (\d+) (\d+) (\d+)\n',child.stdout.readline(128))
                    require(m and int(m[2])==index, 'Invalid frame header')
                    w,h=int(m[3]),int(m[4])
                    require(0<w<=4096 and 0<h<=4096 and len(child.stdout.read(w*h*4))==w*h*4,'Missing frame')
                    return m[1]
                session = read_frame(0)
                good = session+b' 0 key enter'
                if case=='replay':
                    child.stdin.write(good+b'\n')
                    child.stdin.flush()
                    require(read_frame(1)==session,'Session changed')
                payload={'no-lf':good,'overlong':good.ljust(128)+b'\n','foreign':b'0-0 0 key enter\n',
                         'outside':session+b' 0 click 900 0\n','replay':good+b'\n'}[case]
                child.stdin.write(payload)
                child.stdin.close()
                require(not child.stdout.read(1),f'{case}: extra frame')
                status=child.wait(timeout=5)
                require(status==1 and b'invalid or stale frame input' in child.stderr.read(),f'{case}: wrong failure')
                print(case,'refused; no subsequent bytes',file=log,flush=True)
                print(case,'refused; no subsequent bytes')


def main():
    p = argparse.ArgumentParser(allow_abbrev=False)
    p.add_argument('--cache', required=True)
    p.add_argument('--glass', action='store_true')
    p.add_argument('--reject-input', action='store_true')
    p.add_argument('--composition', action='store_true', help='bounded hidden transfer and detach probe')
    p.add_argument('--sha', required=True)
    p.add_argument('--start-sha', help='refuse replay if first PNG has changed')
    p.add_argument('--expect', help='comma-separated trusted PNG SHA-256 values, including start, for every revision')
    p.add_argument('actions', nargs='*')
    args = p.parse_args()
    expected = args.expect.split(',') if args.expect is not None else []
    if expected and (args.composition or len(expected) != 1+len(args.actions) or
                     any(not re.fullmatch('[a-f0-9]{64}', v) for v in expected)):
        sys.exit('Expected one SHA-256 per frame including start')
    if not (sys.dont_write_bytecode and sys.flags.isolated and sys.flags.no_site and
            sys.flags.utf8_mode and re.fullmatch('[a-f0-9]{12}', args.cache) and
            re.fullmatch('[a-f0-9]{64}', args.sha) and len(args.actions) <= 64):
        sys.exit('Use isolated Python -B -I -S -X utf8 and a known release check host')
    for action in args.actions:
        if not re.fullmatch(r'key (?:tab|backtab|enter|space|esc|left|right|up|down)|(?:double|click) [0-9]{1,4} [0-9]{1,4}', action):
            sys.exit('Invalid navigation input')
    root = Path.cwd()
    if root.drive != 'F:' or root.resolve() != root or Path(__file__).absolute() != root/'rust/frames.py':
        sys.exit('Unexpected project root')
    source = root/'rust/compare.py'
    if source.resolve() != source:
        sys.exit('Invalid utility path')
    util = runpy.run_path(str(source))
    check, require = util['checked'], util['require']
    target = check(root/'target', 'dir')
    for name in util['CHECK_ENV']:
        require(Path(os.environ.get(name, '')) == target, f'Unexpected {name}')
    exe = check(target/f'rust-{args.cache}'/f'checks-{args.sha}.exe', 'file')
    dest = target/('frames-' + secrets.token_hex(6))
    dest.mkdir()
    check(dest,'dir')
    env = dict.fromkeys(util['DIR_ENV'], str(dest))
    env['PATH'] = str(dest)
    print('Frames:', dest, flush=True)
    with ExitStack() as stack:
        stream = util['open_locked'](util['Win'](), exe, stack)
        util['fingerprint'](stream, exe, args.sha)
        util['console_pe'](stream, exe)
        mode = '--glass-steps' if args.glass else '--steps'
        if args.reject_input:
            require(not (args.composition or args.actions or args.start_sha or expected),'Standalone pipe check only')
            print('Build:',args.sha,mode)
            reject_inputs(exe,dest,env,mode,require)
            return
        err = stack.enter_context((dest/'stderr.txt').open('xb'))
        if args.composition:
            require(not (args.glass or args.actions or args.start_sha), 'Standalone probe only')
            result = subprocess.run([str(exe), '--compose'], cwd=dest, env=env,
                                    creationflags=0x8, stdin=subprocess.DEVNULL,
                                    stdout=subprocess.PIPE, stderr=err, timeout=15)
            with (dest/'composition.log').open('xb') as f:
                f.write((args.sha + f' exit={result.returncode:#x}\n').encode('ascii') + result.stdout)
            bound = 'source resize upload device target surface visual content attach commit '
            cleanup = 'detach clear remove removed '
            trace = [(bound+'wait '+cleanup+f'DComp: {size}') for size in ('900x560 96','600x480 144')]
            for name in ('commit', 'wait', 'detach'):
                submitted = bound + ('' if name == 'commit' else 'wait ')
                recovery = 'stop' if name == 'detach' else 'GDI; focus preserved'
                trace.append(submitted+cleanup+f'Injected {name}: {recovery}')
            require(result.returncode == 0 and result.stdout == ('\n'.join(trace)+'\n').encode('ascii'),
                    f'DirectComposition transfer or recovery not verified: exit={result.returncode:#x}')
            print(result.stdout.decode('ascii'), end='')
            return
        log = stack.enter_context((dest/'frames.jsonl').open('x',encoding='utf-8'))
        proc = stack.enter_context(subprocess.Popen([str(exe), mode], cwd=dest, env=env,
            creationflags=0x8, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=err))  # DETACHED_PROCESS
        watchdog = threading.Timer(45, proc.kill)
        watchdog.start()
        stack.callback(watchdog.cancel)
        stack.callback(proc.kill)
        session = None
        for i, action in enumerate([None, *args.actions]):
            if action is not None:
                proc.stdin.write(f'{session} {i-1} {action}\n'.encode('ascii'))
                proc.stdin.flush()
            header = proc.stdout.readline(128).decode('ascii')
            m = re.fullmatch(r'OP04 ([a-f0-9]+-[a-f0-9]+) ([0-9]+) ([0-9]+) ([0-9]+)\n', header)
            require(m and int(m[2]) == i and (session is None or m[1] == session), 'Bad frame sequence')
            session = m[1]
            w, h = int(m[3]), int(m[4])
            require(0 < w <= 4096 and 0 < h <= 4096, 'Bad dimensions')
            data = proc.stdout.read(w*h*4)
            require(len(data) == w*h*4, 'Incomplete raster')
            path = dest/f'{i:02}.png'
            util['png'](path, data, w, h)
            digest = hashlib.sha256(path.read_bytes()).hexdigest()
            row = dict(build=args.sha, mode=mode, session=session, revision=i, action=action, width=w, height=h, sha256=digest)
            if expected:
                row.update(expected=expected[i],matched=digest==expected[i])
            print(json.dumps(row), file=log, flush=True)
            print(i, w, h, digest)
            if i == 0 and args.start_sha:
                require(digest == args.start_sha, 'Start frame changed, no replay')
            if expected:
                require(digest == expected[i], f'Unexpected pixels at revision {i}')
        proc.stdin.close()
        require(not proc.stdout.read(1), 'Unexpected output after EOF')
        code = proc.wait(timeout=5)
        require(code == 0, f'Unexpected exit: {code:#x}')
        verdict='All frame hashes verified' if expected else 'Capture only; no transition verdict'
        (dest/'result.txt').write_text(verdict+'\n',encoding='ascii')
        print(verdict)


if __name__ == '__main__':
    main()
