"""Isolated private prerelease for the M11.63 integration runs only."""
from pathlib import Path
import hashlib,json,os,subprocess,sys,zipfile

root=Path('dist')
repo=os.environ['GITHUB_REPOSITORY']
assert os.environ['GITHUB_REF']=='refs/heads/validation/m11-63-macos'
package={'scott1717/stavro-graphics':'@scott1717/stavro-graphics-sdk',
         'scott1717/stavro-verse-core':'@scott1717/stavro-verse-core'}[repo]
version='0.1.0-m1163.'+os.environ['GITHUB_RUN_ID']
rev=os.environ['GITHUB_SHA']
if sys.argv[1]=='package':
    import shutil
    dest=Path('overlay')
    dest.mkdir()
    lib=dest/'libstavro.dylib'
    shutil.copy2(Path('target/aarch64-apple-darwin/release')/lib.name,lib)
    subprocess.run(['install_name_tool','-id','@rpath/libstavro.dylib',lib],check=True)
    subprocess.run(['codesign','--force','--sign','-',lib],check=True)
    base=Path('preview/libstavro.dylib')
    def symbols(path):return set(subprocess.check_output(['nm','-gjU',path],text=True).splitlines())
    assert symbols(lib)==symbols(base)|{'_sg_overlay_v1'}
    for marker in [b'sg_overlay_v1',b'StavroOverlay-v1',b'overlay_vertex']:
        assert marker not in base.read_bytes() and marker in lib.read_bytes()
    meta=json.loads(Path('preview/identity.json').read_text())
    meta['gpu_overlay']=1
    with zipfile.ZipFile(root/'macos.zip','w',zipfile.ZIP_DEFLATED) as z:
        z.writestr('identity.json',json.dumps(meta))
        z.write(lib,lib.name)
        z.write('scripts/stavro_overlay.h','stavro_overlay.h')
elif sys.argv[1]!='publish':
    path=root/(sys.argv[1]+'.zip')
    with zipfile.ZipFile(path) as z, zipfile.ZipFile(path.with_suffix('.tmp'),'w',zipfile.ZIP_DEFLATED) as out:
        for name in z.namelist():
            if name.endswith('.pdb') or '.dSYM/' in name:continue
            data=z.read(name)
            if name=='identity.json':
                meta=json.loads(data)
                assert meta['commit']==rev and meta['abi']==1
                meta['version']=version
                data=json.dumps(meta).encode()
            out.writestr(name,data)
    path.with_suffix('.tmp').replace(path)
else:
    targets={}
    for t in ['macos']:
        f=root/(t+'.zip')
        with zipfile.ZipFile(f) as z:
            meta=json.loads(z.read('identity.json'))
            assert meta['gpu_overlay']==1 and not z.testzip() and meta['version']==version and meta['commit']==rev and meta['abi']==1
        targets[t]=dict(target=meta['target'],sha256=hashlib.sha256(f.read_bytes()).hexdigest())
    pin=dict(package=package,version=version,commit=rev,abi=1,targets=targets)
    (root/'package.json').write_text(json.dumps(dict(name=package,version=version,files=[t+'.zip' for t in targets],repository=dict(type='git',url='git+https://github.com/'+repo+'.git'))))
    (root/'.npmrc').write_text('//npm.pkg.github.com/:_authToken=${NODE_AUTH_TOKEN}\n')
    subprocess.run(['npm','publish','--ignore-scripts','--registry=https://npm.pkg.github.com','--tag','m1163'],cwd=root,check=True)
    print('REVIEW_PIN '+json.dumps(pin))
