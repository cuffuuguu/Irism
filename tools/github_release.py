"""Prepare GitHub Release notes, validate release JSON or run the legacy asset packager."""
import argparse
import json
import re
import sys
from pathlib import Path
from hashlib import file_digest,sha256
from zipfile import ZipFile

ROOT = Path(__file__).resolve().parents[1]
VERSION = (ROOT / "windows/VERSION").read_text(encoding="ascii").strip()


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


INSTALL_TEMPLATE = Path(__file__).with_name("RELEASE-INSTALL.md")
LANGUAGES = ("繁體中文", "日本語", "简体中文", "한국어", "English")


def installation():
    """The download and installation section always precedes version-specific notes."""
    text = INSTALL_TEMPLATE.read_text(encoding="utf-8-sig").strip().format(version=VERSION)
    installer = f"Irism-{VERSION}-win-x64-lite.zip"
    url = f"https://github.com/cuffuuguu/Irism/releases/download/v{VERSION}/{installer}"
    first, _, instructions = text.partition("\n")
    require(f"[{installer}]({url})" in first, "Missing current installer link")
    sections = re.split(r"^\*\*([^*\n]+)\*\*", instructions, flags=re.MULTILINE)
    require(tuple(sections[1::2]) == LANGUAGES, "Expected all five installation languages")
    for language, steps in zip(sections[1::2], sections[2::2]):
        require(re.findall(r"^([0-9]+)\. ", steps, re.MULTILINE) == ["1", "2", "3"]
                and "ZIP" in steps and "`Irism.exe`" in steps and "8.43 GB" in steps,
                f"Incomplete installation steps for {language}")
    return text


def check_body(body):
    expected = installation()
    require(isinstance(body, str), "Missing GitHub Release body")
    body = body.replace("\r\n", "\n").strip()
    require(body == expected or body.startswith(expected + "\n\n"),
            "Start the Release body with the current five-language installation instructions")


def check_release(release):
    """Validate the actual GitHub draft or public release JSON, not just a local file."""
    require(release.get("tag_name") == f"v{VERSION}", "Unexpected release tag")
    check_body(release.get("body"))
    installer = f"Irism-{VERSION}-win-x64-lite.zip"
    require(any(asset.get("name") == installer and asset.get("state") == "uploaded"
                for asset in release.get("assets", [])), "Current installer is missing from Release")


def prepare_notes(directory):
    # Keep the Markdown beside the asset folder so a wildcard upload cannot attach it.
    path = directory / f"github-v{VERSION}.md"
    if path.exists():
        check_body(path.read_text(encoding="utf-8-sig"))
    else:
        text = installation()
        with path.open("x", encoding="utf-8", newline="\n") as stream:
            stream.write(text + "\n")
    print("GitHub Release body", path)
    return path


def digest(path):
    with path.open('rb') as f:
        return file_digest(f,'sha256').hexdigest()

def package(archive=None):
    if __package__:
        from .package_preview import OUTPUT, approved_assets
    else:
        from package_preview import OUTPUT, approved_assets
    if archive is None:
        archive = OUTPUT
    folder=Path("dist")/f"github-v{VERSION}"
    folder.parent.mkdir(parents=True, exist_ok=True)
    prepare_notes(folder.parent)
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

if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    actions = parser.add_mutually_exclusive_group()
    actions.add_argument("--notes-only", action="store_true", help="Prepare the Markdown release body")
    actions.add_argument("--check-release", metavar="JSON", help="Check a GitHub release response, or - for stdin")
    args = parser.parse_args()
    if args.check_release:
        data = (sys.stdin.buffer.read() if args.check_release == "-"
                else Path(args.check_release).read_bytes())
        check_release(json.loads(data.decode("utf-8-sig")))
        print(f"v{VERSION} installation notes and ZIP verified")
    elif args.notes_only:
        (ROOT / "dist").mkdir(parents=True, exist_ok=True)
        prepare_notes((ROOT / "dist"))
    else:
        package()
