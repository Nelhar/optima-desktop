"""Build a private, instrumented copy. No probes in the normal Rust build."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import runpy
import secrets
import subprocess
import sys

BASE_INPUTS = 'aa3abdd477a9ea3424f2ee521ae1d6fdab4771024ee9a7688f4ac099efc4a171'


def control(version):
    if version == '07':
        return ('control07-244265205b/rust',
                '0dd495b343a4f3ea70599b7148777faf5fe35a74e483a25a5b57b55adee7e01a')
    if version == '06':
        return ('control06-91a7656cc6/rust',
                '47b2d1f5922989e7673de109b10b906e1c68a5d3c4bfb0f56c76f180948ffaf2')
    return 'control05-944d58a45f/rust', BASE_INPUTS


def source_digest(inputs):
    h = hashlib.sha256()
    for name in sorted(inputs):
        h.update(name.encode() + b'\0' + bytes.fromhex(inputs[name][0]))
    return h.hexdigest()


def names_for(src, checked):
    names = ['build.py', 'Cargo.toml', 'Cargo.lock']
    pending = [src / 'src']
    while pending:
        for path in checked(pending.pop(), 'dir').iterdir():
            if path.is_dir():
                pending.append(checked(path, 'dir'))
            elif path.suffix == '.rs':
                names.append(checked(path, 'file').relative_to(src).as_posix())
    return sorted(names)


def insert(text, match, code, before=False):
    if text.count(match) != 1:
        raise ValueError(f'Expected one probe anchor: {match}')
    return text.replace(match, code + '\n' + match if before else match + '\n' + code)


def instrument(name, data, probe, version='05'):
    if version == '07' and name == 'src/win/host.rs':
        text = data.decode().replace('\r\n', '\n')
        for anchor, tag in [('let host = Rc::new(Self {', 'registered'),
                            ('let w = Rc::new(Entry {', 'window'),
                            ('w.ready.set(true);', 'controls')]:
            text = insert(text, anchor, f'super::raster::point("{tag}");', True)
        return text.encode()
    if name not in ('src/win/raster.rs', 'src/win/glass.rs', 'src/check_main.rs'):
        return data
    text = data.decode().replace('\r\n', '\n')
    if name == 'src/check_main.rs':
        for mode, glass in [('gdi', 'false'), ('glass', 'true')]:
            for case, edit in [('wide', 'false'), ('min', 'true')]:
                text = insert(text, '        _ => {',
                              f'        (Some("--trace-{mode}-{case}" | "--move-{mode}-{case}"), None) => ({edit}, {glass}),', True)
    elif name == 'src/win/glass.rs':
        if version == '07':
            text = insert(text, 'let rt = factory.CreateDCRenderTarget(&props)?;',
                          'super::raster::point("before_target");', True)
        text += '\nimpl Resources {pub(super) fn reset_probe(&self) { self.0.set(Cache::Cold); }}\n'
        for anchor, tag in [
            ('let d2d = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;', 'd2d'),
            ('let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_ISOLATED)?;', 'write'),
            ('format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;', 'format'),
            ('let glyphs = Glyphs::new(&d2d)?;', 'glyphs'),
            ('let rt = factory.CreateDCRenderTarget(&props)?;', 'target'),
            ('rt.SetDpi(dpi, dpi);', 'bound'),
        ]:
            text = insert(text, anchor, f'super::raster::point("{tag}");')
    else:
        text += '\n' + probe.decode()
        for anchor, code in [
            ('pub fn render_frame(editing: bool, glass: bool) -> Vec<u8> {', 'let setup = begin_probe();'),
            ('assert!(focus(child(h, 201)));', 'point("ready"); let setup = setup.elapsed().as_nanos(); let first = Instant::now();'),
            ('let surface = Surface::new(r.right, r.bottom);', 'point("dib");'),
            ('if role == Role::Desk && painted.0 == -1 {\n            return None;\n        }', 'point("background");'),
            ('verify_backend(&app, glass);', '''let first = first.elapsed().as_nanos();
        let mut pixels = pixels;
        point("captured");
        if POINTS.with_borrow(Option::is_none) { repeat_probe(&app, glass, &mut pixels, setup, first); }'''),
            ('assert!(app.quit.get() && !alive(h));', 'drop(app); if POINTS.with_borrow(Option::is_some) { finish_probe(); }'),
        ]:
            text = insert(text, anchor, code)
        text = insert(text, '    Some(surface.rgb())', '    point("children");', True)
        text = insert(text, '        for p in data.as_chunks_mut::<4>().0 {', '        point("copy");', True)
    return text.encode()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--baseline', action='store_true')
    group = parser.add_mutually_exclusive_group()
    for version in ('06', '07'):
        group.add_argument('--control' + version, dest='control', action='store_const', const=version)
    parser.set_defaults(control='05')
    for key in ('rust-bin', 'llvm-bin', 'registry'):
        parser.add_argument('--' + key, required=True, type=Path)
    args = parser.parse_args()
    src = Path(__file__).absolute().parent
    target = src.parent / 'target'
    if not (sys.flags.isolated and sys.flags.dont_write_bytecode and sys.flags.no_site
            and src.parent == Path.cwd() and src.drive == 'F:' and src.resolve() == src
            and target.resolve(strict=True) == target and Path(sys.executable).resolve().drive in ('E:', 'F:')):
        sys.exit('Use isolated checkout on F: and Python -B -I -S')
    b = runpy.run_path(str(src / 'bench05.py'))
    checked, require = b['checked'], b['require']
    checked(src, 'dir')
    checked(target, 'dir')
    require(all(Path(os.environ[k]) == target for k in b['ENV_NAMES']), 'Need private environment')
    work = target / ('probe06-' + secrets.token_hex(6))
    work.mkdir()
    private = work / 'target'
    private.mkdir()
    print('Probe:', work, flush=True)
    env = dict.fromkeys(b['ENV_NAMES'] + ['XDG_CONFIG_HOME', 'XDG_CACHE_HOME'], str(checked(private, 'dir')))
    env['PATH'] = str(checked(Path(sys.executable), 'file', ('E:', 'F:')).parent)
    probe = checked(src / 'probe06.rs', 'file').read_bytes()
    root, expected = control(args.control)
    if args.baseline:
        src = checked(target / root, 'dir')
        checked(src / 'src', 'dir')
        checked(src / 'src/win', 'dir')
    inputs = {}
    for name in names_for(src, checked):
        data = checked(src / name, 'file').read_bytes()
        test = instrument(name, data, probe, args.control)
        dest = work / 'rust' / name
        dest.parent.mkdir(parents=True, exist_ok=True)
        checked(dest.parent, 'dir')
        with dest.open('xb') as f:
            f.write(test)
        inputs[name] = [hashlib.sha256(v).hexdigest() for v in (data, test)]
    require((source_digest(inputs) == expected) == args.baseline, 'Unexpected source role')
    with (work / 'inputs.json').open('x') as out:
        json.dump(inputs, out, indent=2)
    cmd = [sys.executable, '-B', '-I', '-S', '-X', 'utf8', str(work / 'rust/build.py'), '--mode', 'release']
    for key, path in vars(args).items():
        if key in ('baseline', 'control'):
            continue
        cmd.extend(['--' + key.replace('_', '-'), str(checked(path, 'dir'))])
    subprocess.run(cmd, check=True, env=env, cwd=work, timeout=260)
    for name, hashes in inputs.items():
        for root, digest in zip([src, work / 'rust'], hashes):
            require(hashlib.sha256(checked(root / name, 'file').read_bytes()).hexdigest() == digest, 'Input drift')
    exe, = private.glob('rust-*/checks-*.exe')
    digest = hashlib.sha256(checked(exe, 'file').read_bytes()).hexdigest()
    require(exe.name == f'checks-{digest}.exe', 'Unexpected probe image')
    with (work / 'build.json').open('x') as out:
        json.dump({'role': 'A' if args.baseline else 'B', 'exe': exe.relative_to(work).as_posix(),
                   'sha256': digest, 'source': source_digest(inputs)}, out, indent=2)


if __name__ == '__main__':
    main()
