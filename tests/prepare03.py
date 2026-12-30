"""Build self-contained, fingerprinted test pages. Does not execute a browser."""
import argparse
import hashlib
import os
from pathlib import Path
import re
import sys

root = Path(__file__).absolute().parents[1]
if root != Path.cwd() or sys.flags.optimize:
    raise SystemExit('Run from repository root without -O')


def checked(p):
    if any(i.is_symlink() or i.is_junction() for i in [*reversed(p.parents), p]) or p.resolve() != p:
        raise ValueError(p)
    return p


def offline(data):
    # Static smoke check only, not a proof of permission enforcement.
    assert data.count(b'</script>') == data.count(b'</style>') == 1
    assert b"connect-src 'none'" in data and b"default-src 'none'" in data
    bad = re.search(rb'\b(?:fetch|open|sendBeacon|importScripts)\s*\(|localStorage|sessionStorage|indexedDB|XMLHttpRequest|navigator\.|WebSocket|https?://(?!www.w3.org/2000/svg)|data:image/jpeg|nelhar|smooth', data, re.I)
    if bad:
        raise ValueError(f'Offline check failed at byte {bad.start()}: {bad.group()!r}')


def suite_code(name, version=None):
    js = checked(root / 'tests' / (name + '.js')).read_bytes()
    if name == 'regression':
        # Same compatibility changes as Concept 02; leave original suites intact.
        for old, new in [(b'matrix.size===208', b'matrix.size===400'),
                         (b"front().doc===1&&front().k==='pdf'", b"front().doc===1&&front().k==='pdf1'"),
                         (b"!win('pdf')&&!$('.helper')", b"!win('pdf2')&&win('pdf')&&win('pdf1')&&!$('.helper')"),
                         (b"desk('app:tasks');winTap('ram')", b"desk('app:tasks');winTap('summary');winTap('ram')")]:
            assert js.count(old) == 1
            js = js.replace(old, new)
        if version == '04':
            # R2-05: keep the reading position, not a detached tool's citation.
            old = b"front()===pdf&&$('.cite')&&document.activeElement.dataset.a==='tool'"
            new = b"front()===pdf&&!$('.front .cite,.front .helper')&&pdf.highlight===-1&&!pdf.result&&document.activeElement.dataset.a==='tool'&&readingRow04()"
            assert js.count(old) == 1
            js = js.replace(old, new) + b'\n' + checked(root / 'tests' / 'reading04.js').read_bytes()
    return js


def main():
    suites = ('context03', 'concept03', 'concept02', 'acceptance', 'regression')
    expanded = suites + ('stability031', 'journeys031', 'focus031')
    current = expanded + ('near04', 'island04', 'cross04', 'return04', 'consent04', 'boundaries04')
    cli = argparse.ArgumentParser(allow_abbrev=False)
    versions = cli.add_mutually_exclusive_group()
    versions.add_argument('--baseline', action='store_true', help='reference Concept 02')
    versions.add_argument('--candidate', action='store_true', help='Concept 03.1; default is reference 03')
    versions.add_argument('--concept04', action='store_true', help='Concept 04 under test')
    cli.add_argument('--suite', choices=current, action='append')
    args = cli.parse_args()
    # Never resolve an untrusted TEMP path or ask Python to probe fallback drives.
    out = root / 'target'
    if sys.platform == 'win32':
        exe = Path(sys.executable)
        if root.drive.upper() != 'F:' or exe.drive.upper() not in ('E:', 'F:'):
            raise SystemExit('Use the F: repository and an interpreter on E: or F:')
        checked(exe)
        if any(Path(os.environ.get(k, '')) != out for k in ('TMPDIR', 'TEMP', 'TMP')):
            raise SystemExit('Set TMPDIR, TEMP and TMP to the absolute repository target/ path')
    if not checked(out).is_dir():
        raise SystemExit('Missing repository target/ directory')
    version = '04' if args.concept04 else '02' if args.baseline else '03.1' if args.candidate else '03'
    source = checked(root / f'prototypes/Optima-Desktop-Concept-{version}.html')
    page = source.read_bytes()
    offline(page)
    digest = hashlib.sha256(page).hexdigest()
    if args.baseline:
        assert digest == 'd2156d39acf98f47355904d2eded09ecd447cc71bab1664aaf3443a2529b0ab5'
    elif args.candidate:
        assert digest == '024ffcee17bb19714ced365443d3b9cdbfa4c6752f561ef2523aef23a060ec5d'
    elif not args.concept04:
        assert digest == 'fab953301ea12e38631c67e51d68ba0094b3f166a3297d4aff9b067570b5ecfa'
    print(source.name, digest)
    default = {'02': suites[:2], '03': suites, '03.1': expanded, '04': current}[version]
    for name in args.suite or default:
        block = b'\n;/* local tests */\n' + suite_code(name, version) + b'\n'
        data = page.replace(b'</script>', block + b'</script>')
        assert data.count(block) == 1 and data.replace(block, b'') == page
        offline(data)
        dst = checked(out / (name + '-' + hashlib.sha256(data).hexdigest()[:10] + '.html'))
        if not dst.exists():
            with dst.open('xb') as handle:
                handle.write(data)
        assert dst.read_bytes() == data
        print(dst.name)


if __name__ == '__main__':
    main()
