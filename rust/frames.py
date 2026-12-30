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


def main():
    p = argparse.ArgumentParser(allow_abbrev=False)
    p.add_argument('--cache', required=True)
    p.add_argument('--sha', required=True)
    p.add_argument('--start-sha', help='refuse replay if first PNG has changed')
    p.add_argument('actions', nargs='*')
    args = p.parse_args()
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
        err = stack.enter_context((dest/'stderr.txt').open('xb'))
        log = stack.enter_context((dest/'frames.jsonl').open('x',encoding='utf-8'))
        proc = stack.enter_context(subprocess.Popen([str(exe), '--steps'], cwd=dest, env=env,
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
            row = dict(build=args.sha, session=session, revision=i, action=action, width=w, height=h, sha256=digest)
            print(json.dumps(row), file=log, flush=True)
            print(i, w, h, digest)
            if i == 0 and args.start_sha:
                require(digest == args.start_sha, 'Start frame changed, no replay')
        proc.stdin.close()
        require(not proc.stdout.read(1) and proc.wait(timeout=5) == 0, 'Unexpected output or exit')


if __name__ == '__main__':
    main()
