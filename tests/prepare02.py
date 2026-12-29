"""Prepare offline test pages, never modify a prototype or run a system app."""
from pathlib import Path
import hashlib
import sys
import re

root = Path(__file__).resolve().parents[1]
if root != Path.cwd() or sys.flags.optimize:
    raise SystemExit('Run from repository root without -O')


def checked(p):
    if p.resolve() != p or any(i.is_symlink() or i.is_junction() for i in [p, *p.parents]):
        raise ValueError(p)
    return p


out = checked(root / 'target')
out.mkdir(exist_ok=True)
red = sys.argv[1:] == ['red']
version = '01' if red else '02'
source = root / f'prototypes/Optima-Desktop-Concept-{version}.html'
if len(sys.argv) == 2 and re.fullmatch(r'work02-[a-f0-9]{10}\.html', sys.argv[1]):
    source = out / sys.argv[1]
page = checked(source).read_bytes()
assert page.count(b'</script>') == page.count(b'</style>') == 1
assert b"connect-src 'none'" in page and b"default-src 'none'" in page
assert not re.search(rb'\b(?:fetch|open|sendBeacon|importScripts)\s*\(|localStorage|sessionStorage|indexedDB|XMLHttpRequest|navigator\.|WebSocket|https?://(?!www.w3.org/2000/svg)|data:image/jpeg|nelhar|smooth', page, re.I)
print(version, hashlib.sha256(page).hexdigest())
for suite in (['concept02'] if red else ['concept02', 'acceptance', 'regression']):
    js = checked(root / 'tests' / (suite + '.js')).read_bytes()
    if suite == 'regression':
        # 24 new app windows across 4 sizes and 2 themes. PDFs are independent.
        for old, new in [(b'matrix.size===208', b'matrix.size===400'),
                         (b"front().doc===1&&front().k==='pdf'", b"front().doc===1&&front().k==='pdf1'"),
                         (b"!win('pdf')&&!$('.helper')", b"!win('pdf2')&&win('pdf')&&win('pdf1')&&!$('.helper')"),
                         (b"desk('app:tasks');winTap('ram')", b"desk('app:tasks');winTap('summary');winTap('ram')")]:
            assert js.count(old) == 1
            js = js.replace(old, new)
    block = b'\n;/* local tests */\n' + js + b'\n'
    data = page.replace(b'</script>', block + b'</script>')
    assert data.count(block) == 1 and data.replace(block, b'') == page
    dst = checked(out / (suite + '-' + hashlib.sha256(data).hexdigest()[:10] + '.html'))
    if not dst.exists():
        with dst.open('xb') as handle:
            handle.write(data)
    assert dst.read_bytes() == data
    print(dst.name)
