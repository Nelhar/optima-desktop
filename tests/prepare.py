"""Build disposable local browser checks without mutating the prototype."""
import hashlib
from pathlib import Path
import re
import sys

root = Path(__file__).resolve().parents[1]
if root != Path.cwd() or sys.flags.optimize:
    raise SystemExit('Run from repository root without -O')


def checked(path):
    for component in (path, *path.parents):
        if component.is_symlink() or component.is_junction():
            raise ValueError(component)
    if path.resolve() != path:
        raise ValueError(path)
    return path


out = checked(root / 'target')
out.mkdir(exist_ok=True)
page = checked(root / 'prototypes/Optima-Desktop-Concept-01.html').read_bytes()
assert page.count(b'</script>') == 1 and page.count(b'</style>') == 1
assert b"connect-src 'none'" in page and b"default-src 'none'" in page
assert not re.search(rb'\b(?:fetch|open|sendBeacon|importScripts)\s*\(|localStorage|sessionStorage|indexedDB|XMLHttpRequest|navigator\.|WebSocket|https?://(?!www.w3.org/2000/svg)|data:image/jpeg|nelhar|smooth', page, re.I)
print('SHA256', hashlib.sha256(page).hexdigest())
for suite in ('acceptance', 'regression'):
    js = checked(root / 'tests' / (suite + '.js')).read_bytes()
    block = b'\n/* local tests */\n' + js + b'\n'
    data = page.replace(b'</script>', block + b'</script>')
    assert data.replace(block, b'') == page
    target = checked(out / (suite + '-' + hashlib.sha256(data).hexdigest()[:10] + '.html'))
    if not target.exists():
        with target.open('xb') as handle:
            handle.write(data)
    if target.read_bytes() != data:
        raise ValueError(target)
    print(target)
