"""Fetch only the pinned development archive after the commercial build."""
import hashlib, io, json, re, subprocess, tarfile, tempfile, zipfile
from pathlib import Path

pin=json.loads(Path('recorder-version.json').read_text())
assert pin['package']=='@scott1717/stavro-diagnostics'
assert re.fullmatch(r'0\.1\.0-diag\.w04\.\d+\.\d+',pin['version'])
target=pin['targets']['windows']
assert target['target']=='x86_64-pc-windows-msvc'
with tempfile.TemporaryDirectory() as tmp:
    root=Path(tmp)
    (root/'.npmrc').write_text('//npm.pkg.github.com/:_authToken=${NODE_AUTH_TOKEN}\n')
    subprocess.run(['npm.cmd','pack','--ignore-scripts','--registry=https://npm.pkg.github.com',pin['package']+'@'+pin['version']],cwd=tmp,check=True)
    with tarfile.open(next(root.glob('*.tgz'))) as tar:
        data=tar.extractfile('package/windows.zip').read()
assert hashlib.sha256(data).hexdigest()==target['sha256']
with zipfile.ZipFile(io.BytesIO(data)) as z:
    name='libstavro_diagnostics.rlib'
    assert sorted(z.namelist())==['identity.json',name]
    assert json.loads(z.read('identity.json'))==dict(commit=pin['commit'],version=pin['version'],abi=1,target=target['target'],compiler=subprocess.check_output(['rustc','-Vv'],text=True))
    with Path(name).open('xb') as output:output.write(z.read(name))
