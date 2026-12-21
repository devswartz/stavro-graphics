"""W04. Only explicitly opted-in Windows diagnostic packages reach this channel."""
from pathlib import Path
import hashlib, json, os, re, shutil, subprocess as sp, sys, zipfile
arch='x86_64-pc-windows-msvc'
lib='stavro'
package='@scott1717/stavro-graphics-sdk'
base='54450cb42164970d60bb79a973abf79721364958'
rev=os.environ['GITHUB_SHA']
version='0.1.0-diag.w04.'+os.environ['GITHUB_RUN_ID']+'.'+os.environ['GITHUB_RUN_ATTEMPT']
dest=Path('diagnostic-package')
archive=dest/'windows.zip'
def run(*args,**kw):sp.run(args,check=True,**kw)
def exports(file):
    vs=sp.check_output([Path(os.environ['ProgramFiles(x86)'])/'Microsoft Visual Studio/Installer/vswhere.exe','-latest','-products','*','-requires','Microsoft.VisualStudio.Component.VC.Tools.x86.x64','-property','installationPath'],text=True).strip()
    dump=sorted(Path(vs).glob('VC/Tools/MSVC/*/bin/Hostx64/x64/dumpbin.exe'))[-1]
    data=sp.check_output([dump,'/exports',file],text=True)
    return set(re.findall(r'^\s*\d+\s+[0-9A-Fa-f]+\s+[0-9A-Fa-f]+\s+(\w+)',data,re.M))
if sys.argv[1]=='build':
    dest.mkdir()
    plain=Path('commercial')
    with zipfile.ZipFile('dist/windows.zip') as z:
        assert not any('diagnostic' in name.lower() for name in z.namelist())
        z.extract(lib+'.dll',plain)
    release=plain/(lib+'.dll')
    original=exports(release)
    assert 'sg_abi' in original and not any('diagnostic' in s for s in original)
    assert not any(token in release.read_bytes() for token in [b'_diagnostics_v1',b'frame={} Graphics',b'retained rejected reason=',b'creating DX12 instance',b'latest_mesh_ns='])
    env=os.environ.copy()
    marker=b'StavroDiagnostics-v1 invalid source'
    assert marker not in release.read_bytes()
    external='--extern=stavro_diagnostics='+str(Path('libstavro_diagnostics.rlib').resolve(strict=True))
    tests=env.copy()
    tests['RUSTFLAGS']=(env.get('RUSTFLAGS','')+' '+external).strip()
    run('cargo','test','-p','stavro','--locked','--features','diagnostics','stream_contract',env=tests)
    run('cargo','rustc','--lib','-p',lib,'--locked','--offline','--release','--target',arch,'--features','diagnostics','--',external,env=env)
    path=Path('target',arch,'release')
    dll=path/(lib+'.dll')
    assert marker in dll.read_bytes()
    assert exports(dll)==original|{'sg_diagnostics_v1'}
    assert b'retained rejected reason=' in dll.read_bytes()
    meta=dict(target=arch,version=version,abi=1,commit=rev,base=base,diagnostics=1,recorder=json.loads(Path("recorder-version.json").read_text())["commit"])
    with zipfile.ZipFile(archive,'w',zipfile.ZIP_DEFLATED) as z:
        z.write(dll,dll.name)
        z.write(path/(lib+'.dll.lib'),lib+'.lib')
        z.write('diagnostics/'+lib+'_diagnostics.h',lib+'_diagnostics.h')
        z.writestr('identity.json',json.dumps(meta))
    print('Commercial build clean. Production exports preserved:',len(original))
elif sys.argv[1]=='publish':
    assert os.environ['GITHUB_REF']=='refs/heads/diagnostics/m11-55-w02-w03'
    (dest/'package.json').write_text(json.dumps(dict(name=package,version=version,files=['windows.zip'],repository={'type':'git','url':'git+https://github.com/scott1717/stavro-graphics.git'})))
    (dest/'.npmrc').write_text('//npm.pkg.github.com/:_authToken=${NODE_AUTH_TOKEN}\n')
    run('npm.cmd','publish','--ignore-scripts','--registry=https://npm.pkg.github.com','--tag','diagnostics',cwd=dest)
    pin=dict(package=package,version=version,commit=rev,targets=dict(windows=dict(target=arch,sha256=hashlib.sha256(archive.read_bytes()).hexdigest())))
    print('DIAGNOSTIC_PIN '+json.dumps(pin))
