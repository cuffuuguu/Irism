"""Make local GitHub Release assets, never publish. Run after package_preview.py finish.

A first install uses the joined zip (.001 first). Existing data1 installs only
need the versioned executable. Do not reuse a data ID for different resources.
"""
from pathlib import Path
from hashlib import file_digest,sha256
from zipfile import ZipFile
from package_preview import VERSION, OUTPUT, approved_assets

def digest(path):
    with path.open('rb') as f:
        return file_digest(f,'sha256').hexdigest()

def package(archive=OUTPUT):
    folder=Path("dist")/f"github-v{VERSION}"
    size=1900*1024**2
    expected=archive.with_suffix('.zip.sha256').read_text('ascii').split()[0].lower()
    exe_name=f'Irism-{VERSION}-win-x64-data1.exe'
    with ZipFile(archive) as z:
        allowed=approved_assets()|{'Irism.exe','SHA256.txt','Import-CSP.cmd','LICENSE.md'}
        allowed.update('README'+lang+'.md' for lang in ('', '.en', '.ja', '.ko', '.zh-CN'))
        assert len(z.namelist())==len(allowed) and set(z.namelist())==allowed
        exe=z.read('Irism.exe')
        assert sha256(exe).hexdigest()==z.read('SHA256.txt').decode().split()[0].lower()
        # Preserve a release-engineering reference outside the upload folder.
        resource_map=''.join(f'{i.filename}\t{i.file_size}\t{i.CRC:08x}\n' for i in sorted(z.infolist(),key=lambda i:i.filename)
                            if '/' in i.filename)
    baseline=Path("tools/windows-data1.manifest.sha256")
    if sha256(resource_map.encode()).hexdigest()!=baseline.read_text('ascii').strip():
        raise RuntimeError('Offline resource manifest changed. Assign a new data generation before release.')
    folder.mkdir(exist_ok=False)
    (folder/exe_name).write_bytes(exe)
    parts=[]
    with archive.open('rb') as src:
        while src.tell()<archive.stat().st_size:
            part=folder/f'Irism-{VERSION}-win-x64.zip.{len(parts)+1:03d}'
            remain=min(size,archive.stat().st_size-src.tell())
            with part.open('xb') as dst:
                while remain:
                    block=src.read(min(remain,8*1024**2))
                    if not block:raise EOFError
                    dst.write(block)
                    remain-=len(block)
            parts.append(part)
    joined=sha256()
    rows=[]
    for file in [folder/exe_name,*parts]:
        assert 0<file.stat().st_size<2*1024**3
        with file.open('rb') as stream:
            check=sha256()
            while block:=stream.read(8*1024**2):
                check.update(block)
                if file in parts:joined.update(block)
        rows.append(f'{check.hexdigest()}  {file.name}\n')
    assert joined.hexdigest()==expected
    (folder/'SHA256SUMS.txt').write_text(''.join(rows),encoding='ascii')
    print('Verified',len(parts),'parts. Joined SHA256',expected)
    print('Local only',folder)

if __name__=='__main__':
    package()
