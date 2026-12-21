"""Package only an explicitly listed SDK payload. Never copy a checkout or target tree."""
import hashlib, json, os, platform, shutil, subprocess, sys, tomllib, zipfile
from pathlib import Path

REPO = 'scott1717/stavro-graphics'
PACKAGE = '@scott1717/stavro-graphics-sdk'
TARGETS = {'ios':'ios','android':'android','windows':'x86_64-pc-windows-msvc', 'linux':'x86_64-unknown-linux-gnu',
           'macos':'aarch64-apple-darwin', 'web':'wasm32-unknown-unknown'}
OUT=Path('dist')
def run(*args):
    subprocess.run(args,check=True)
def sha(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()
def build(name,version,rev):
    if name in ('ios','android'):
        from mobile import mobile
        return mobile(name,version,rev)
    # M9 binding files from 68e6fd96 are append-only in this compatible release.
    prior={'include/stavro.h': (1163, '67767c6c34599ae1ec39a69b833f0bd393634557c6334a07a66a5c28484b69a2'), 'include/stavro.hpp': (380, 'fbc6e047ff049c5c3ff497ea4d5bd20cfdfee7b11f3788f2b80201d5016d15e4'), 'swift/Stavro.swift': (1133, '06017456bfe4854d8ef33ac05277da5750bce276460f1414a3ae2342a2c41587'), 'web/stavro.d.ts': (956, '7c49b92480061ee92ffc9692e6f307d46dd67f34253ab590ad437b78743e11e8'), 'web/stavro.js': (381, 'c18acc9aae229a0bcd097539c04baf59e79692aefb099b87d3ace92be42b9155')}
    for path,(size,digest) in prior.items():
        content=(Path('bindings')/path).read_bytes().replace(b'\r\n',b'\n')
        if hashlib.sha256(content[:size]).hexdigest()!=digest:
            raise ValueError('M9 public surface changed '+path)
    if name in ('web','linux'):
        run('sudo','apt-get','update','-qq')
        run('sudo','apt-get','install','-y','libgl1-mesa-dev','libx11-dev','libfontconfig1-dev')
    target=TARGETS[name]
    if name!='web' and ('host: '+target) not in subprocess.check_output(['rustc','-vV'],text=True):
        raise ValueError('Wrong native architecture')
    run('cargo','fmt','--all','--','--check')
    import urllib.request
    fixtures=Path('build/text-fixtures').resolve()
    fixtures.mkdir(parents=True,exist_ok=True)
    for key,family,digest in [
        ('latin','NotoSans','bfb7bb691513f12e734dc346c03a03f784912432d7e3fa8e56efcf906fe86b3d'),
        ('hebrew','NotoSansHebrew','7ef36a2c3593758cdb622e1bdef4f84523e92fbc3ccc667438dd80ff54c2de88')]:
        url=f'https://raw.githubusercontent.com/google/fonts/214da10a99e5a6d390cb7465c4bd217f4d3f41ce/ofl/{family.lower()}/{family}%5Bwdth,wght%5D.ttf'
        with urllib.request.urlopen(url,timeout=45) as response:data=response.read()
        if hashlib.sha256(data).hexdigest()!=digest:raise ValueError('text fixture identity')
        (fixtures/(key+'.ttf')).write_bytes(data)
    os.environ['SG_TEXT_FIXTURES']=str(fixtures)
    flags=['--features','stavro/dx12-trace'] if name=='windows' and os.getenv('SG_W01')=='1' else []
    run('cargo','test','--workspace','--locked',*flags)
    if name=='web':
        run('rustup','target','add',target)
    run('cargo','build','-p','stavro','--locked','--release','--target',target,*flags)
    base=Path('target')/target/'release'
    dest=Path('build')/name
    dest.mkdir(parents=True)
    shutil.copytree('licenses',dest/'licenses')
    if name!='web':
        # Include dependency notices without transporting SDK sources.
        meta=json.loads(subprocess.check_output(['cargo','metadata','--locked','--format-version','1','--filter-platform',target]))
        notes=dest/'licenses'/'cargo'
        notes.mkdir()
        for dep in meta['packages']:
            if not dep['source']:continue
            folder=Path(dep['manifest_path']).parent
            label=dep['name']+'-'+dep['version']
            for f in folder.iterdir():
                if f.is_file() and f.name.upper().startswith(('LICENSE','NOTICE','COPYING')):
                    shutil.copyfile(f,notes/(label+'-'+f.name+'.txt'))
    shutil.copy2('docs/API.md',dest)
    if name=='web':
        shutil.copytree('bindings/web',dest,dirs_exist_ok=True)
        shutil.copy2(base/'stavro.wasm',dest)
        run('cargo','build','-p','stavro','--locked','--release','--target',target,'--features','browser')
        shutil.copy2(base/'stavro.wasm',dest/'compositor.wasm')
    else:
        include=dest/'include'
        shutil.copytree('bindings/include',include)
        if name=='windows':
            if not flags:
                binary=(base/'stavro.dll').read_bytes()
                assert not any(token in binary for token in (b'sg_diagnostics_v1',b'latest_mesh_ns=',b'creating DX12 instance',b'retained rejected reason='))
                assert not list(include.glob('*diagnostic*'))
            for f in ['stavro.dll','stavro.pdb']:
                shutil.copy2(base/f,dest)
            shutil.copy2(base/'stavro.dll.lib',dest/'stavro.lib')
        if name=='linux':
            shutil.copy2(base/'libstavro.so',dest)
            run('sudo','apt-get','install','-y','xvfb','xauth','libgl1-mesa-dri','mesa-utils','gdb')
            run('xvfb-run','-a','glxinfo','-B')
            test=[sys.executable,'-X','faulthandler','scripts/check_gl.py',dest/'libstavro.so']
            try:run('xvfb-run','-a',*test)
            except subprocess.CalledProcessError:
                subprocess.run(['xvfb-run','-a','gdb','-batch','-ex','run','-ex','bt','--args',*test],timeout=90)
                raise
            (dest/'dependencies.txt').write_bytes(subprocess.check_output(['ldd',dest/'libstavro.so']))
        if name=='macos':
            (include/'module.modulemap').write_text('module StavroC { header "stavro.h" export * }\n')
            dylib=dest/'libstavro.dylib'
            shutil.copy2(base/dylib.name,dylib)
            run('install_name_tool','-id','@rpath/libstavro.dylib',dylib)
            run('codesign','--force','--sign','-',dylib)
            run('dsymutil',dylib,'-o',dest/'libstavro.dylib.dSYM')
            run('xcodebuild','-create-xcframework','-library',dylib.resolve(),'-headers',include.resolve(),
                '-output',(dest/'Stavro.xcframework').resolve())
            shutil.copy2('bindings/swift/Stavro.swift',dest)
    meta=dict(commit=rev,abi=1,version=version,target=target)
    (dest/'identity.json').write_text(json.dumps(meta,indent=2)+'\n')
    OUT.mkdir(exist_ok=True)
    with zipfile.ZipFile(OUT/f'{name}.zip','w',zipfile.ZIP_DEFLATED) as z:
        for f in sorted(dest.rglob('*')):
            if f.is_file(): z.write(f,f.relative_to(dest))

def publish(version,rev):
    payloads={}
    tag='v'+version
    for name,target in TARGETS.items():
        p=OUT/f'{name}.zip'
        with zipfile.ZipFile(p) as z:
            meta=json.loads(z.read('identity.json'))
            if meta!=dict(commit=rev,abi=1,version=version,target=target) or z.testzip():
                raise ValueError(f'Archive identity mismatch for {name}')
        url=f'https://github.com/{REPO}/releases/download/{tag}/{p.name}'
        payloads[name]=dict(target=target,file=p.name,url=url,sha256=sha(p))
    pin=dict(version=version,abi=1,commit=rev,package=PACKAGE,targets=payloads)
    pinfile=OUT/'graphics-version.json'
    pinfile.write_text(json.dumps(pin,indent=2)+'\n')
    files=[pinfile,*sorted(OUT.glob('*.zip'))]
    (OUT/'package.json').write_text(json.dumps(dict(name=PACKAGE,version=version,files=[p.name for p in files],
        repository={'type':'git','url':f'git+https://github.com/{REPO}.git'},
        publishConfig={'registry':'https://npm.pkg.github.com'})))
    with open(os.environ['GITHUB_STEP_SUMMARY'],'a') as report:
        report.write(f'Candidate `{version}` from `{rev}` · ABI 1\n\n')
        for n,m in payloads.items():
            report.write(f"- [{n}]({m['url']}) · `{m['sha256']}`\n")
    # Reject reruns with a reused version. Never overwrite an earlier release.
    run('gh','release','create',tag,'--repo',REPO,'--target',rev,'--prerelease','--title',
        'Stavro Graphics '+version,'--notes','Private M11.5 retained mesh checkpoint. Acceptance pending.\n\n'+json.dumps(pin,indent=2),*files)
    # Only the published SDK binaries and public headers travel through the npm registry.
    config=Path(os.environ['RUNNER_TEMP'])/'stavro.npmrc'
    config.write_text('//npm.pkg.github.com/:_authToken=${NODE_AUTH_TOKEN}\n')
    os.environ['NPM_CONFIG_USERCONFIG']=str(config)
    subprocess.run(['npm','publish','--ignore-scripts','--registry=https://npm.pkg.github.com',
                    '--tag','candidate'],cwd=OUT,check=True)
if __name__=='__main__':
    if os.environ.get('GITHUB_REPOSITORY')!=REPO:raise SystemExit('Wrong repository')
    rev=os.environ['GITHUB_SHA']
    version=tomllib.loads(Path('Cargo.toml').read_text())['workspace']['package']['version']
    if sys.argv[1]=='publish': publish(version,rev)
    else: build(sys.argv[1],version,rev)
