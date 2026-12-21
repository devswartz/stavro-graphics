"""Isolated private prerelease for the M11.61 integration runs only."""
from pathlib import Path
import hashlib,json,os,subprocess,sys,zipfile

root=Path('dist')
repo=os.environ['GITHUB_REPOSITORY']
assert os.environ['GITHUB_REF']=='refs/heads/validation/m11-61-macos'
package={'scott1717/stavro-graphics':'@scott1717/stavro-graphics-sdk',
         'scott1717/stavro-verse-core':'@scott1717/stavro-verse-core'}[repo]
version='0.1.0-m1161.'+os.environ['GITHUB_RUN_ID']
rev=os.environ['GITHUB_SHA']
if sys.argv[1]!='publish':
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
            assert not z.testzip() and meta['version']==version and meta['commit']==rev and meta['abi']==1
        targets[t]=dict(target=meta['target'],sha256=hashlib.sha256(f.read_bytes()).hexdigest())
    pin=dict(package=package,version=version,commit=rev,abi=1,targets=targets)
    (root/'package.json').write_text(json.dumps(dict(name=package,version=version,files=[t+'.zip' for t in targets],repository=dict(type='git',url='git+https://github.com/'+repo+'.git'))))
    (root/'.npmrc').write_text('//npm.pkg.github.com/:_authToken=${NODE_AUTH_TOKEN}\n')
    subprocess.run(['npm','publish','--ignore-scripts','--registry=https://npm.pkg.github.com','--tag','m1161'],cwd=root,check=True)
    print('REVIEW_PIN '+json.dumps(pin))
