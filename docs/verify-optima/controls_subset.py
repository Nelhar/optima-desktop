"""Select native negative controls; pass CASE names then the three build input flags."""
from pathlib import Path
import runpy, sys, hashlib
assert sys.flags.isolated and sys.flags.no_site and sys.dont_write_bytecode and sys.flags.utf8_mode
assert Path.cwd().drive=='F:' and Path.cwd().resolve()==Path.cwd()
m=runpy.run_path('rust/controls.py')
cases=m['CASES']
names=sys.argv[1:sys.argv.index('--rust-bin')]
assert 1<=len(names)<=12 and len(names)==len(set(names))
selected={k:cases[k] for k in names}
for name,(module,before,after,reason) in selected.items():
    p=Path('rust/src')/module
    assert p.resolve()==Path.cwd()/p and p.read_text(encoding='utf8').count(before)==1, name
    print(name,reason,flush=True)
print('selector',hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),flush=True)
del sys.argv[1:1+len(names)]
cases.clear();cases.update(selected);m['main']()
