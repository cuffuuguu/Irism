"""Build the private Android test client. Uses a local JDK, Android SDK and Cargo cache."""
from experimental_common import ROOT, VERSION, notices
from pathlib import Path
import hashlib
import os
import platform
import struct
import subprocess
import sys
import zipfile

sdk = Path(os.environ.get('ANDROID_SDK_ROOT') or os.environ.get('ANDROID_HOME') or ROOT/'target/experimental-sdk')
ndk = sdk/'ndk/28.2.13676358'
host = {'Windows':'windows', 'Linux':'linux', 'Darwin':'darwin'}[platform.system()] + '-x86_64'
llvm = ndk/'toolchains/llvm/prebuilt'/host
bt = sdk/'build-tools/36.0.0'
jar = sdk/'platforms/android-36/android.jar'
ext = '.exe' if os.name == 'nt' else ''
source = ROOT/'android'
rust = ROOT/'target/experimental-droid'
build = rust/'client'
abis = {'arm64-v8a':'aarch64-linux-android', 'x86_64':'x86_64-linux-android'}


def run(*args, **kwargs):
    subprocess.run([str(a) for a in args], check=True, cwd=ROOT, **kwargs)


def link():
    build.mkdir(exist_ok=True, parents=True)
    for abi, triple in abis.items():
        directory = build/'lib'/abi
        directory.mkdir(exist_ok=True, parents=True)
        lib = rust/triple/'release/libirism_core.a'
        compiler = llvm/'bin'/('clang'+ext)
        options = [compiler, '--target='+triple+'26', '--sysroot='+str(llvm/'sysroot'),
                   '-O2', '-fPIC', '-fvisibility=hidden', '-ffunction-sections', '-fdata-sections']
        run(*options, '-shared', '-Werror=implicit-function-declaration', '-I', ROOT/'core/include',
            source/'bridge.c', source/'bitmap.c', source/'navigation.c', source/'recovery.c', source/'panels.c', source/'typography.c', lib, '-Wl,--exclude-libs,ALL', '-Wl,--gc-sections',
            '-Wl,-z,defs', '-Wl,-z,max-page-size=16384', '-Wl,-soname,libirism.so',
            '-Wl,--build-id=sha1', '-s', '-llog', '-ljnigraphics', '-ldl', '-lm', '-latomic', '-lz',
            '-o', directory/'libirism.so')
        print('Linked', abi, flush=True)


def photo_assets():
    directory=ROOT/'target/photo-mobile/photo'
    checks=directory/'SHA256SUMS'
    expected={name:sha for sha,name in (row.split('  ',1) for row in checks.read_text('utf8').splitlines())}
    assert expected['detector.bin']=='17f2507f241ddde51f2d360abdca440fd3e9ed44eb089e5469b62a9071d7a574'
    assert expected['landmarks.bin']=='27dc083df45052162433c898a9d8a3d23bb3a1206e9e522c64f55f5b6de4e874'
    assert set(expected)=={'detector.bin','landmarks.bin','LICENSE-detector','LICENSE-landmarks','MODEL-NOTICES.md'}
    for name,sha in expected.items():
        f=directory/name
        assert f.resolve()==f and hashlib.sha256(f.read_bytes()).hexdigest()==sha
        yield f
    yield checks


def apk(output=None):
    build.mkdir(exist_ok=True, parents=True)
    classes = build/'classes'
    classes.mkdir(exist_ok=True)
    for item in classes.rglob('*.class'):
        item.unlink()
    boot = os.pathsep.join([str(bt/'core-lambda-stubs.jar'), str(jar)])
    run('javac','-encoding','UTF-8','-source','8','-target','8','-bootclasspath',boot,
        '-d',classes,*sorted((source/'src').glob('*.java')))
    run('java','-cp',bt/'lib/d8.jar','com.android.tools.r8.D8','--lib',jar,'--min-api','26',
        '--output',build,*sorted(classes.rglob('*.class')))
    unsigned = build/'unsigned.apk'
    # Copy the existing 256 px PNG resource unchanged from the desktop icon.
    ico = (ROOT/'windows/assets/irism.ico').read_bytes()
    entries = [struct.unpack_from('<4B2H2I',ico,6+16*i)
               for i in range(struct.unpack_from('<H',ico,4)[0])]
    size, offset = next(row[-2:] for row in entries if row[:2]==(0,0))
    png = ico[offset:offset+size]
    assert png.startswith(b'\x89PNG\r\n\x1a\n')
    icon=build/'res/drawable-nodpi/irism.png'
    icon.parent.mkdir(exist_ok=True,parents=True)
    icon.write_bytes(png)
    run(bt/('aapt2'+ext),'compile',icon,'-o',build/'icon.zip')
    run(bt/('aapt2'+ext),'link','-I',jar,'--manifest',source/'AndroidManifest.xml',
        '-o',unsigned,build/'icon.zip')
    with zipfile.ZipFile(unsigned,'a',compression=zipfile.ZIP_DEFLATED,compresslevel=6) as z:
        z.write(build/'classes.dex','classes.dex')
        z.write(ROOT/'core/resources/lab-ui.tsv','assets/lab-ui.tsv')
        if output is None:
            for f in photo_assets():
                z.write(f,'assets/photo/'+f.name,compress_type=zipfile.ZIP_STORED)
            from export_pose_mobile import verify
            for f in sorted(verify().iterdir()):
                z.write(f,'assets/pose/'+f.name,compress_type=zipfile.ZIP_STORED)
        for abi in abis:
            name='lib/'+abi+'/libirism.so'
            z.write(build/name,name)
        for name,data in notices():
            z.writestr('assets/'+name,data)
    aligned = build/'aligned.apk'
    run(bt/('zipalign'+ext),'-f','-P','16','4',unsigned,aligned)
    key = build/'local-debug.p12'
    # This disposable signing identity never leaves the ignored build directory.
    env = dict(os.environ,IRISM_DEBUG_PASS='android')
    if not key.exists():
        run('keytool','-genkeypair','-keystore',key,'-storetype','PKCS12','-alias','irism-lab',
            '-storepass:env','IRISM_DEBUG_PASS','-keyalg','RSA','-keysize','3072',
            '-validity','3650','-dname','CN=Irism Local Test',env=env)
    out=output or ROOT/'dist'/('Irism-'+VERSION+'-Android-experiment.apk')
    out.parent.mkdir(exist_ok=True)
    sign=['java','-jar',bt/'lib/apksigner.jar']
    run(*sign,'sign','--ks',key,'--ks-pass','env:IRISM_DEBUG_PASS','--v4-signing-enabled','false',
        '--out',out,aligned,env=env)
    run(*sign,'verify','--verbose',out)
    run(bt/('zipalign'+ext),'-c','-P','16','4',out)
    with zipfile.ZipFile(out) as z:
        assert z.testzip() is None and 'classes.dex' in z.namelist()
        assert not any(p.endswith(('.p12','.irsp','.sqlite3','.clip','.psd')) for p in z.namelist())
        for abi in abis:
            lib='lib/'+abi+'/libirism.so'
            assert z.read(lib)==(build/lib).read_bytes()
    digest=hashlib.sha256(out.read_bytes()).hexdigest()
    out.with_suffix('.apk.sha256').write_text(digest+'  '+out.name+'\n',encoding='ascii')
    print(out, out.stat().st_size, digest)


if __name__ == '__main__':
    if sys.argv[1:]==['link']:
        link()
    elif sys.argv[1:]==['apk']:
        apk()
    elif not sys.argv[1:]:
        env=dict(os.environ,CARGO_TARGET_DIR=str(rust),CARGO_PROFILE_RELEASE_CODEGEN_UNITS='16',
                 CARGO_PROFILE_RELEASE_LTO='false',CARGO_PROFILE_RELEASE_OPT_LEVEL='2')
        env['PATH']=str(llvm/'bin')+os.pathsep+env['PATH']
        for triple in abis.values():
            key=triple.replace('-','_')
            env['CC_'+key]='clang'+ext
            env['CFLAGS_'+key]='--target='+triple+'26'
            env['AR_'+key]='llvm-ar'+ext
        run('cargo','build','--frozen','--release','-p','irism-core','--features','experimental-workspace',
            *[arg for triple in abis.values() for arg in ('--target',triple)],env=env)
        link()
        apk()
    else:
        raise SystemExit('Expected no arguments, link or apk')
