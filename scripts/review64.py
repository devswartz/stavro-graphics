"""Isolated private prerelease for the M11.64 integration runs only."""
from pathlib import Path
import hashlib,json,os,subprocess,sys,zipfile

root=Path('dist')
repo=os.environ['GITHUB_REPOSITORY']
validation=os.environ['GITHUB_REF']=='refs/heads/validation/m11-64'
assert validation or (os.environ['GITHUB_REF']=='refs/heads/integration' and sys.argv[1] in ('windows','macos','linux','web','ios','android'))
package={'scott1717/stavro-graphics':'@scott1717/stavro-graphics-sdk',
         'scott1717/stavro-verse-core':'@scott1717/stavro-verse-core'}[repo]
version=('0.1.0-m1164.' if validation else '0.1.0-check.')+os.environ['GITHUB_RUN_ID']
rev=os.environ['GITHUB_SHA']
mode=sys.argv[1]
gpu=mode in ('overlay','publish-overlay')
if gpu:
    root=root/'overlays'
    version=version.replace('m1164','m1164gpu')
if mode=='overlay':
    t=sys.argv[2]
    root.mkdir()
    with zipfile.ZipFile(root.parent/(t+'.zip')) as z:
        meta=json.loads(z.read('identity.json'))
    target=meta['target']
    meta.update(version=version,gpu_overlay=1)
    subprocess.run(['cargo','test','--locked','-p','stavro','--features','gpu-overlay','overlay::'],check=True)
    subprocess.run(['cargo','build','--locked','-p','stavro','--release','--target',target,'--features','gpu-overlay'],check=True)
    base=Path('target')/target/'release'
    lib=base/{'windows':'stavro.dll','macos':'libstavro.dylib','linux':'libstavro.so'}[t]
    if t=='macos':
        subprocess.run(['install_name_tool','-id','@rpath/libstavro.dylib',lib],check=True)
        subprocess.run(['codesign','--force','--sign','-',lib],check=True)
    data=lib.read_bytes()
    assert all(x in data for x in [b'sg_overlay_v1',b'StavroOverlay-v1',b'overlay_vertex'])
    with zipfile.ZipFile(root/(t+'.zip'),'w',zipfile.ZIP_DEFLATED) as z:
        z.writestr('identity.json',json.dumps(meta))
        z.write(lib,lib.name)
        if t=='windows':z.write(base/'stavro.dll.lib','stavro.lib')
        z.write('scripts/stavro_overlay.h','stavro_overlay.h')
elif mode not in ('publish','publish-overlay'):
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
    for t in ['windows','macos','linux'] if gpu else ['windows','macos','linux','web','ios','android']:
        f=root/(t+'.zip')
        with zipfile.ZipFile(f) as z:
            meta=json.loads(z.read('identity.json'))
            assert bool(meta.get('gpu_overlay'))==gpu and not z.testzip() and meta['version']==version and meta['commit']==rev and meta['abi']==1
        targets[t]=dict(target=meta['target'],sha256=hashlib.sha256(f.read_bytes()).hexdigest())
    pin=dict(package=package,version=version,commit=rev,abi=1,targets=targets)
    (root/'package.json').write_text(json.dumps(dict(name=package,version=version,files=[t+'.zip' for t in targets],repository=dict(type='git',url='git+https://github.com/'+repo+'.git'))))
    (root/'.npmrc').write_text('//npm.pkg.github.com/:_authToken=${NODE_AUTH_TOKEN}\n')
    subprocess.run(['npm','publish','--ignore-scripts','--registry=https://npm.pkg.github.com','--tag','m1164gpu' if gpu else 'm1164'],cwd=root,check=True)
    print(('OVERLAY_PIN ' if gpu else 'REVIEW_PIN ')+json.dumps(pin))
