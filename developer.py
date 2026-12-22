import sys,os,hashlib,json,zipfile,subprocess,shutil
from pathlib import Path
repo=os.environ['GITHUB_REPOSITORY']
assert os.environ['GITHUB_REF']=='refs/heads/integration'
package='@scott1717/'+repo.split('/')[1]+('-sdk' if repo.endswith('graphics') else '')
version='0.1.0-developer.'+os.environ['GITHUB_RUN_ID']
rev=os.environ['GITHUB_SHA']
t=sys.argv[1]
out=Path('developer')
out.mkdir(exist_ok=True)
arches=dict(windows=['x86_64-pc-windows-msvc'],linux=['x86_64-unknown-linux-gnu'],macos=['aarch64-apple-darwin'],web=['wasm32-unknown-unknown'],ios=['aarch64-apple-ios','aarch64-apple-ios-sim'],android=['aarch64-linux-android','x86_64-linux-android'])
def run(*cmd,**kw):subprocess.run(cmd,check=True,**kw)
if t=='publish':
    targets={}
    for key in arches:
        f=out/(key+'.zip')
        with zipfile.ZipFile(f) as z:
            m=json.loads(z.read('identity.json'))
            assert not z.testzip() and m['version']==version and m['commit']==rev and m['diagnostics']==1
            targets[key]=dict(target=m['target'],sha256=hashlib.sha256(f.read_bytes()).hexdigest())
    (out/'package.json').write_text(json.dumps(dict(name=package,version=version,files=['*.zip'],repository=dict(type='git',url='git+https://github.com/'+repo+'.git'))))
    (out/'.npmrc').write_text('//npm.pkg.github.com/:_authToken=${NODE_AUTH_TOKEN}\n')
    run('npm','publish','--ignore-scripts','--registry=https://npm.pkg.github.com','--tag','developer',cwd=out)
    print('PIN '+json.dumps(dict(package=package,version=version,commit=rev,abi=1,targets=targets)))
    sys.exit()
meta=dict(version=version,commit=rev,abi=1,diagnostics=1,target=t if len(arches[t])>1 else arches[t][0])

import tarfile,io,tempfile
lib='stavro'
pin=json.loads(Path('developer-recorder.json').read_text())
assert pin['package']=='@scott1717/stavro-diagnostics'
meta.update(recorder=pin['commit'],base='b52b136c3e5ecc884c5b541790757bbd2a88d1e7')
if sys.argv[2]=='restore':
    with tempfile.TemporaryDirectory() as tmp:
        root=Path(tmp)
        (root/'.npmrc').write_text('//npm.pkg.github.com/:_authToken=${NODE_AUTH_TOKEN}\n')
        run('npm.cmd' if os.name=='nt' else 'npm','pack','--ignore-scripts','--registry=https://npm.pkg.github.com',pin['package']+'@'+pin['version'],cwd=tmp)
        with tarfile.open(next(root.glob('*.tgz'))) as tar:
            data=tar.extractfile('package/'+t+'.zip').read()
    assert hashlib.sha256(data).hexdigest()==pin['targets'][t]['sha256']
    with zipfile.ZipFile(io.BytesIO(data)) as z:
        m=json.loads(z.read('identity.json'))
        assert m['commit']==pin['commit'] and m['version']==pin['version'] and m['abi']==1 and m['target']==meta['target']
        assert m['compiler']==subprocess.check_output(['rustc','-V'],text=True).strip()
        for arch in arches[t]:z.extract(arch+'/libstavro_diagnostics.rlib','recorder')
    if lib=='verse':
        shutil.copyfile('m1164-sdk.json','graphics-version.json')
        run(sys.executable,'scripts/restore.py',t)
    sys.exit()
if lib=='verse':meta['graphics']=json.loads(Path('sdk/identity.json').read_text())['commit']
desktop=t in ('windows','macos','linux')
features=['diagnostics']
if lib=='stavro':
    if desktop:features.append('gpu-overlay')
    if t=='web':features.append('browser')
meta['gpu_overlay']=int('gpu-overlay' in features)
with zipfile.ZipFile(out/(t+'.zip'),'w',zipfile.ZIP_DEFLATED) as z:
    z.writestr('identity.json',json.dumps(meta))
    z.write('diagnostics/'+lib+'_diagnostics.h',lib+'_diagnostics.h')
    if meta['gpu_overlay']:z.write('scripts/stavro_overlay.h','stavro_overlay.h')
    for idx,arch in enumerate(arches[t]):
        run('rustup','target','add',arch)
        env=os.environ.copy()
        flags=['-Cstrip=debuginfo']
        sdk=Path('sdk').resolve()
        file='lib'+lib+'.so'
        if t=='ios':
            platform=['iphoneos','iphonesimulator'][idx]
            sdk=sdk/platform
            env['IPHONEOS_DEPLOYMENT_TARGET']='16.0'
            env['SDKROOT']=subprocess.check_output(['xcrun','--sdk',platform,'--show-sdk-path'],text=True).strip()
            name='StavroGraphics' if lib=='stavro' else 'StavroVerse'
            flags.append('-Clink-arg=-Wl,-install_name,@rpath/'+name+'.framework/'+name)
            file='lib'+lib+'.dylib'
        if t=='android':
            sdk=sdk/['arm64-v8a','x86_64'][idx]
            tool=Path(env['ANDROID_NDK_HOME'])/'toolchains/llvm/prebuilt/linux-x86_64/bin'
            env['CARGO_TARGET_'+arch.upper().replace('-','_')+'_LINKER']=str(tool/(arch+'28-clang'))
            flags+=['-Clink-arg=-Wl,-z,max-page-size=16384','-Clink-arg=-Wl,-soname,'+file]
        if t=='macos':file='lib'+lib+'.dylib'
        if t=='web':file=lib+'.wasm'
        if t=='windows':file=lib+'.dll'
        if lib=='verse':
            flags.append('-Lnative='+str(sdk))
            if t=='linux':flags.append('-Clink-arg=-Wl,-rpath,$ORIGIN')
            if t=='macos':flags.append('-Clink-arg=-Wl,-rpath,@loader_path')
        env['RUSTFLAGS']=' '.join(flags)
        external='--extern=stavro_diagnostics='+str(Path('recorder',arch,'libstavro_diagnostics.rlib').resolve(strict=True))
        run('cargo','rustc','--locked','--lib','-p',lib,'--release','--target',arch,'--features',','.join(features),'--',external,env=env)
        binary=Path('target',arch,'release',file)
        if t=='macos':
            run('install_name_tool','-id','@rpath/'+file,binary)
            run('codesign','--force','--sign','-',binary)
        data=binary.read_bytes()
        assert b'_diagnostics_v1' in data and b'StavroDiagnostics-v1' in data
        assert (b'sg_overlay_v1' in data)==bool(meta['gpu_overlay'])
        z.write(binary,(arch+'/' if len(arches[t])>1 else '')+('compositor.wasm' if t=='web' and lib=='stavro' else file))
        if t=='windows':z.write(binary.with_suffix('.dll.lib'),lib+'.lib')
