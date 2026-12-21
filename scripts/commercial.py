"""Validate shipped commercial code, including nested mobile archives."""
import io, sys, tarfile, zipfile
from pathlib import Path

markers=['sg_overlay_v1','StavroOverlay-v1','overlay_vertex','overlayCommand:','_diagnostics_v1','StavroDiagnostics-v1','creating DX12 instance','latest_mesh_ns=',
         'retained rejected reason=','tile_hits=','Start recording','evicted_packets=','Recording started']
seen=[]
def inspect(name,data):
    leaf=Path(name).name.lower()
    if leaf.endswith('.aar'):
        with zipfile.ZipFile(io.BytesIO(data)) as z:
            for member in z.namelist():inspect(member,z.read(member))
        return
    if 'diagnostic' in leaf or leaf.endswith(('.rlib','.rs','.cpp','.pdb')) or 'synthetic_app' in leaf:
        raise ValueError(name)
    if leaf.endswith(('.dll','.exe','.so','.dylib','.wasm','.js','.h','.hpp','.lib','.dex')) or leaf in ('stavrographics','stavroverse','stavronative','stavrorally'):
        for marker in markers:
            if marker.encode() in data or marker.encode('utf-16le') in data:raise ValueError((name,marker))
        if not leaf.endswith(('.h','.hpp','.js','.lib')):seen.append(name)
for p in Path('dist').iterdir():
    if p.suffix in ('.apk','.zip'):
        with zipfile.ZipFile(p) as z:
            for member in z.namelist():inspect(member,z.read(member))
    elif p.name.endswith('.tar.gz'):
        with tarfile.open(p) as tar:
            for item in tar:
                if item.isfile():inspect(item.name,tar.extractfile(item).read())
minimum=2 if sys.argv[1] in ('ios','android') else 1
if len(seen)<minimum:raise ValueError(('missing binaries',seen))
print('Commercial code clean',seen)
