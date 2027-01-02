"""Verify an unmodified signed, standalone .app from CI."""
from pathlib import Path
from zipfile import ZipFile
from experimental_common import ROOT, VERSION
import os, sys, hashlib, plistlib, struct, shutil, tempfile

def digest(f):
    with f.open('rb') as stream:
        return hashlib.file_digest(stream,'sha256').hexdigest()

def assemble(source, directory=ROOT/"dist"):
    source=Path(source)
    src_hash=digest(source)
    assert source.with_suffix('.zip.sha256').read_text('ascii').split()[0]==src_hash
    name=source.name[source.name.index('Irism-'):]
    arch=name.removesuffix('.zip').rsplit('-',1)[1]
    assert name==f'Irism-{VERSION}-macOS-experiment-{arch}.zip'
    cpu={'arm64':0x100000c,'x86_64':0x1000007}[arch]
    dest=directory/name
    dest.parent.mkdir(exist_ok=True)
    prefix='Irism.app/Contents/'
    with tempfile.TemporaryDirectory(dir=dest.parent) as work:
        out=Path(work)/name
        shutil.copyfile(source,out)
        with ZipFile(out) as z:
            assert all(n.startswith('Irism.app/') and '..' not in n.split('/') for n in z.namelist())
            assert prefix+'_CodeSignature/CodeResources' in z.namelist()
            assert struct.unpack('<II',z.read(prefix+'MacOS/Irism')[:8])==(0xfeedfacf,cpu)
            info=plistlib.loads(z.read(prefix+'Info.plist'))
            assert info['CFBundleVersion']=='26' and info['IrismBuildLabel']==VERSION
            assert z.read(prefix+'Resources/lab-ui.tsv')==(ROOT/'core/resources/lab-ui.tsv').read_bytes()
            assert info.get('IrismCompositionEngine') == 'rules-v1'
            assert not any(n.lower().endswith(('.onnx','.safetensors','.tflite','.pt')) for n in z.namelist())
            assert z.testzip() is None
        final_hash=digest(out)
        assert final_hash == src_hash
        os.replace(out,dest)
        dest.with_suffix('.zip.sha256').write_text(final_hash+'  '+name+'\n',encoding='ascii')
        print(name,src_hash,final_hash,dest.stat().st_size,flush=True)

if __name__=='__main__':
    for f in sys.argv[1:]:
        assemble(f)
