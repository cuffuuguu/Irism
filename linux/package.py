"""Assemble the experimental Linux build from a staged, release-mode binary."""
import argparse
import hashlib
import os
import re
from pathlib import Path
import shutil
import sys
import tarfile
import tempfile
import tomllib
import zipfile

root = Path(__file__).resolve().parents[1]
version = (root / "windows/VERSION").read_text("ascii").strip()
dist = root / "dist"
cli = argparse.ArgumentParser()
cli.add_argument("binary", type=Path)
cli.add_argument("--notices", type=Path, default=dist / f"Irism-{version}-win-x64-lite/notices")
cli.add_argument("--no-models", action="store_true", help="Build a rule-only developer package")
args = cli.parse_args()
if not __debug__:
    raise RuntimeError("Run without -O. Model and notice verifiers require assertions.")
name = f"Irism-{version}-Linux-x86_64" + ("-rules" if args.no_models else "")
with args.binary.open("rb") as src:
    header = src.read(20)
if header[:6] != b"\x7fELF\x02\x01" or header[18:20] != b"\x3e\x00":
    raise ValueError("Expected ELF64 x86_64")
binary = args.binary.read_bytes()
if f"Irism {version}   ·   Linux".encode("utf8") not in binary or b"PASS responsive dock" in binary:
    raise ValueError("Expected the matching release binary, not a test or RC build")
if re.search(rb"/(?:home|Users|mnt/[a-z])/[^/\x00]+/|[A-Za-z]:\\Users\\", binary):
    raise ValueError("Private build paths detected. Rebuild using linux/build.sh with path remapping.")
del binary
notices = args.notices
files = {"Irism":args.binary,"LICENSE.md":root/"LICENSE.md"}
for item in ("start.sh","Irism-WSL.cmd","README.md"):
    files[item] = root/"linux"/item
for item in ("COPYRIGHT-library.html","PROFILES.md"):
    files["notices/"+item] = notices/item
files["notices/sqlite.txt"] = root/"tools/licenses/native/sqlite.txt"
# Keep only dependency license notices. Graphics drivers and native GUI
# libraries are provided by the target Linux distribution.
locked = {p["name"]+"-"+p["version"] for p in tomllib.loads((root/"Cargo.lock").read_text("utf8"))["package"] if "source" in p}
seen = set()
for line in (notices/"dependencies.txt").read_text("utf8").splitlines():
    if not line.strip():
        continue
    key = line.split()[0]
    if Path(key).name != key or key not in locked or key in seen:
        raise ValueError("Invalid notice entry")
    seen.add(key)
    sources = [p for p in (notices/key).iterdir()
               if re.fullmatch(r"(?:licen[sc]e|copying|copyright|notice)(?:[-.][\w.-]+)?",p.name,re.I)]
    if not sources:
        raise ValueError("Missing license for "+key)
    for item in sources:
        files["notices/"+item.relative_to(notices).as_posix()] = item
if not seen:
    raise ValueError("Empty dependency notice list")
files["notices/dependencies.txt"] = notices/"dependencies.txt"
if not args.no_models:
    sys.path.insert(0,str(root/"tools"))
    from export_pose_mobile import verify
    from package_android_experimental import photo_assets
    for item in sorted(verify().iterdir()):
        files["pose/"+item.name] = item
    for item in photo_assets():
        files["photo/"+item.name] = item
for entry, path in files.items():
    if not path.is_file() or path.resolve() != path.absolute() or not path.stat().st_size:
        raise ValueError("Missing, linked, or empty package member: " + entry)


def digest(file):
    with file.open("rb") as stream:
        return hashlib.file_digest(stream,"sha256").hexdigest()


def executable(filename):
    return filename in ("start.sh","Irism")


dist.mkdir(exist_ok=True)
with tempfile.TemporaryDirectory(dir=dist) as tmp:
    out = Path(tmp) / name
    out.mkdir()
    checks = {}
    for entry, path in files.items():
        dest = out/entry
        dest.parent.mkdir(parents=True,exist_ok=True)
        if entry.endswith(".cmd"):
            dest.write_bytes(path.read_bytes().replace(b"\r\n",b"\n").replace(b"\n",b"\r\n"))
        elif entry.endswith(".sh"):
            dest.write_bytes(path.read_bytes().replace(b"\r\n",b"\n"))
        else:
            shutil.copyfile(path,dest)
        checks[entry] = digest(dest)
        dest.chmod(0o755 if executable(entry) else 0o644)
    manifest="SHA256SUMS"
    (out/manifest).write_text("".join(checks[m]+"  "+m+"\n" for m in sorted(checks)),
                              encoding="utf8",newline="\n")
    checks[manifest] = digest(out/manifest)
    zipped = Path(str(out)+".zip")
    with zipfile.ZipFile(zipped,"w",zipfile.ZIP_DEFLATED) as archive:
        for entry in sorted(checks):
            z = zipfile.ZipInfo.from_file(out/entry,entry)
            z.create_system = 3
            z.external_attr = (0o100755 if executable(entry) else 0o100644)<<16
            z.compress_type = zipfile.ZIP_STORED if entry.startswith(("pose/","photo/")) else zipfile.ZIP_DEFLATED
            with archive.open(z,"w") as dst, (out/entry).open("rb") as src:
                shutil.copyfileobj(src,dst,length=1<<20)
    with zipfile.ZipFile(zipped) as archive:
        assert sorted(archive.namelist()) == sorted(checks)
        for entry, expected in checks.items():
            with archive.open(entry) as stream:
                assert hashlib.file_digest(stream,"sha256").hexdigest() == expected
    linux_archive=Path(str(out)+".tar.gz")
    with tarfile.open(linux_archive,"w:gz",compresslevel=1) as archive:
        for entry in sorted(checks):
            item=tarfile.TarInfo(name+"/"+entry)
            item.mode=0o755 if executable(entry) else 0o644
            item.size=(out/entry).stat().st_size
            with (out/entry).open("rb") as src:
                archive.addfile(item,src)
    with tarfile.open(linux_archive,"r|gz") as archive:
        found=set()
        for item in archive:
            entry=item.name.removeprefix(name+"/")
            assert item.isfile() and entry in checks and item.name==name+"/"+entry
            with archive.extractfile(item) as stream:
                actual=hashlib.sha256()
                while block:=stream.read(1<<20):
                    actual.update(block)
                assert actual.hexdigest()==checks[entry]
                found.add(entry)
        assert found==set(checks)
    for archive in [zipped,linux_archive]:
        bundle = dist/archive.name
        os.replace(archive,bundle)
        value = digest(bundle)
        (dist/(bundle.name+".sha256")).write_text(value+"  "+bundle.name+"\n",encoding="ascii",newline="\n")
        print(bundle.name,bundle.stat().st_size,value)
    dest = dist/name
    if not dest.exists():
        out.rename(dest)
    else:
        if dest.is_symlink() or dest.resolve() != dist.resolve()/name:
            raise RuntimeError("Unsafe target")
        for entry in checks:
            path=dest/entry
            if path.is_symlink() or not path.resolve().is_relative_to(dest):
                raise RuntimeError("Unsafe member")
            path.parent.mkdir(exist_ok=True,parents=True)
            os.replace(out/entry,path)
