"""Cross-compile the two supported slices. Ship public headers and binaries only."""
import json,os,plistlib,shutil,subprocess,zipfile
from pathlib import Path
def run(*a,**kw):
    print(*a,flush=True)
    subprocess.run(a,check=True,**kw)
def mobile(target,version,rev):
    lib='stavro'
    sdk=lib=='stavro'
    name={'stavro':'StavroGraphics','verse':'StavroVerse','rally':'StavroRally'}[lib]
    out=Path('build',target).resolve()
    out.mkdir(parents=True)
    headers=out/'include'
    headers.mkdir()
    if sdk:
        for h in ['stavro.h','stavro_native.h','stavro_effects.h']:shutil.copy2(Path('bindings/include',h),headers)
        shutil.copytree('licenses',out/'licenses')
    else:shutil.copy2(lib+'.h',headers)
    apple=target=='ios'
    slices={'iphoneos':'aarch64-apple-ios','iphonesimulator':'aarch64-apple-ios-sim'} if apple else {'arm64-v8a':'aarch64-linux-android','x86_64':'x86_64-linux-android'}
    frameworks=[]
    for platform,arch in slices.items():
        run('rustup','target','add',arch)
        env=os.environ.copy()
        flags=['-Cstrip=debuginfo']
        if apple:
            env['IPHONEOS_DEPLOYMENT_TARGET']='16.0'
            env['SDKROOT']=subprocess.check_output(['xcrun','--sdk',platform,'--show-sdk-path'],text=True).strip()
            flags+=['-Clink-arg=-Wl,-install_name,@rpath/'+name+'.framework/'+name]
        else:
            tool=Path(env['ANDROID_NDK_HOME'])/'toolchains/llvm/prebuilt/linux-x86_64/bin'
            env['CARGO_TARGET_'+arch.upper().replace('-','_')+'_LINKER']=str(tool/(arch+'28-clang'))
            flags+=['-Clink-arg=-Wl,-z,max-page-size=16384','-Clink-arg=-Wl,-soname,lib'+lib+'.so']
        if not sdk:
            flags+=['-Lnative='+str(Path('sdk',platform).resolve())]
        env['RUSTFLAGS']=' '.join(flags)
        run('cargo','build','--locked','--release','--target',arch, *(['-p',lib] if sdk else ['--offline']),env=env)
        if sdk:
            deps=json.loads(subprocess.check_output(['cargo','metadata','--locked','--format-version','1','--filter-platform',arch]))
            for dep in deps['packages']:
                if not dep['source']:continue
                for f in Path(dep['manifest_path']).parent.iterdir():
                    if f.is_file() and f.name.upper().startswith(('LICENSE','NOTICE','COPYING')):
                        shutil.copyfile(f,out/'licenses'/(dep['name']+'-'+dep['version']+'-'+f.name+'.txt'))
        binary=Path('target',arch,'release','lib'+lib+('.dylib' if apple else '.so'))
        if apple:
            work=Path('build',platform,name+'.framework').resolve()
            work.mkdir(parents=True)
            shutil.copytree(headers,work/'Headers')
            shutil.copy2(binary,work/name)
            run('install_name_tool','-id','@rpath/'+name+'.framework/'+name,work/name)
            run('otool','-L',work/name)
            with (work/'Info.plist').open('wb') as f:
                plistlib.dump(dict(CFBundleExecutable=name,CFBundleIdentifier='com.scott1717.'+name,CFBundleName=name,CFBundlePackageType='FMWK',CFBundleShortVersionString='1.0',CFBundleVersion='1',MinimumOSVersion='16.0',CFBundleSupportedPlatforms=['iPhoneOS' if platform=='iphoneos' else 'iPhoneSimulator']),f)
            frameworks+=['-framework',str(work)]
        else:
            dest=Path('build','jni',platform)
            dest.mkdir(parents=True)
            shutil.copy2(binary,dest)
            run(tool/'llvm-readelf','-d',binary)
    if apple:
        run('xcodebuild','-create-xcframework',*frameworks,'-output',out/(name+'.xcframework'))
    else:
        with zipfile.ZipFile(out/(name+'.aar'),'w',zipfile.ZIP_DEFLATED) as z:
            z.writestr('AndroidManifest.xml','<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="com.scott1717.'+lib+'"><uses-sdk android:minSdkVersion="28"/></manifest>')
            for p in Path('build/jni').glob('*/*.so'):z.write(p,p.relative_to('build'))
            for p in headers.glob('*.h'):z.write(p,p.relative_to(out))
    meta=dict(commit=rev,abi=1,version=version,target=target)
    if not sdk:meta['graphics']=json.loads(Path('sdk/identity.json').read_text())['commit']
    (out/'identity.json').write_text(json.dumps(meta))
    Path('dist').mkdir(exist_ok=True)
    with zipfile.ZipFile('dist/'+target+'.zip','w',zipfile.ZIP_DEFLATED) as z:
        for f in out.rglob('*'):
            if f.is_file():z.write(f,f.relative_to(out))
