"""Negative controls for preview04.cjs. Pipe stdout to the runner; expect rejection before Chrome starts."""
import hashlib
import os
from pathlib import Path
import runpy
import sys

root = Path.cwd()
out = root / 'target'
if sys.flags.optimize or root.drive.upper() != 'F:' or Path(sys.executable).drive.upper() not in ('E:', 'F:'):
    raise SystemExit('Use the F: repository and an interpreter on E: or F: without -O')
if any(Path(os.environ.get(k, '')) != out for k in ('TMPDIR', 'TEMP', 'TMP')):
    raise SystemExit('Use the repository target/ for all temporary files')
lib = runpy.run_path('tests/prepare03.py')
checked = lib['checked']
page = checked(root / 'prototypes/Optima-Desktop-Concept-04.html')
source = page.read_bytes()
lib['offline'](source)
# A page with a valid source fingerprint and a plausible summary, but no real regression tests.
control = b"document.body.innerHTML='<pre>'+JSON.stringify({cases:400,errCount:0,errors:[],checks:['dummy']})+'</pre>';"
negative = source.replace(b'</script>', b'\n;/* local tests */\n' + control + b'\n</script>')
lib['offline'](negative)
name = 'regression-' + hashlib.sha256(negative).hexdigest()[:10] + '.html'
path = checked(out / name)
if not path.exists():
    with path.open('xb') as f:
        f.write(negative)
assert path.read_bytes() == negative
print(page.name, hashlib.sha256(source).hexdigest())
print(path.name)
