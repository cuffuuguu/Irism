"""Attach locally verified model files beside a signed CI .app without altering its signature."""
from pathlib import Path
from zipfile import ZipFile, ZIP_STORED
from experimental_common import ROOT, VERSION
from export_pose_mobile import verify
import os, sys, hashlib, plistlib, struct, shutil, tempfile

def digest(f):
    with f.open('rb') as stream:
        return hashlib.file_digest(stream,'sha256').hexdigest()

def assemble(source):
    source=Path(source)
    src_hash=digest(source)
    assert source.with_suffix('.zip.sha256').read_text('ascii').split()[0]==src_hash
    models=verify()
    name=source.name[source.name.index('Irism-'):]
    arch=name.removesuffix('.zip').rsplit('-',1)[1]
    assert name==f'Irism-{VERSION}-macOS-experiment-{arch}.zip'
    cpu={'arm64':0x100000c,'x86_64':0x1000007}[arch]
    dest=ROOT/'dist'/name
    dest.parent.mkdir(exist_ok=True)
    prefix='Irism.app/Contents/'
    with tempfile.TemporaryDirectory(dir=dest.parent) as work:
        out=Path(work)/name
        shutil.copyfile(source,out)
        with ZipFile(out,'a') as z:
            assert all(n.startswith('Irism.app/') and '..' not in n.split('/') for n in z.namelist())
            assert prefix+'_CodeSignature/CodeResources' in z.namelist()
            assert struct.unpack('<II',z.read(prefix+'MacOS/Irism')[:8])==(0xfeedfacf,cpu)
            info=plistlib.loads(z.read(prefix+'Info.plist'))
            assert info['CFBundleVersion']=='25' and info['IrismBuildLabel']==VERSION
            assert z.read(prefix+'Resources/lab-ui.tsv')==(ROOT/'core/resources/lab-ui.tsv').read_bytes()
            for f in sorted(models.iterdir()):
                z.write(f,'pose/'+f.name,compress_type=ZIP_STORED)
        with ZipFile(out) as z, ZipFile(source) as original:
            assert z.testzip() is None
            for n in original.namelist():
                assert z.read(n)==original.read(n)
            for f in models.iterdir():
                with z.open('pose/'+f.name) as member:
                    assert hashlib.file_digest(member,'sha256').hexdigest()==digest(f)
        final_hash=digest(out)
        os.replace(out,dest)
        dest.with_suffix('.zip.sha256').write_text(final_hash+'  '+name+'\n',encoding='ascii')
        print(name,src_hash,final_hash,dest.stat().st_size,flush=True)

if __name__=='__main__':
    for f in sys.argv[1:]:
        assemble(f)
