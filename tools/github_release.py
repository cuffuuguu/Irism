"""Prepare local immutable release assets. Never publishes or splits the installer."""
import argparse
from pathlib import Path
from shutil import copyfileobj, copyfile
import json
import os
import re
import sys
from zipfile import ZipFile
from tempfile import TemporaryDirectory

if __package__:
    from . import native_check, atlas_index, release_cleanup
    from .package_preview import VERSION, OUTPUT
    from .package_rc import check_assets, digest, extras, require, validate_exe_bytes
else:
    import native_check, atlas_index, release_cleanup
    from package_preview import VERSION, OUTPUT
    from package_rc import check_assets, digest, extras, require, validate_exe_bytes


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
    """Validate the draft or finalize a locally packaged release after public verification."""
    require(release.get("tag_name") == f"v{VERSION}", "Unexpected release tag")
    check_body(release.get("body"))
    installer = f"Irism-{VERSION}-win-x64-lite.zip"
    require(any(asset.get("name") == installer and asset.get("state") == "uploaded"
                for asset in release.get("assets", [])), "Current installer is missing from Release")
    release_cleanup.after_publication(release, OUTPUT.parent.parent, VERSION)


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


def reference_assets():
    manifest = json.loads(atlas_index.INDEX.read_text("ascii"))
    folder = atlas_index.DEFAULT_OUT
    atlas_index.verify_parts(folder, manifest)
    return [(folder / atlas_index.volume_name(i), data["sha256"])
            for i, data in enumerate(manifest["volumes"])]


def package(archive=OUTPUT):
    folder = archive.parent / f"github-v{VERSION}"
    require(not folder.exists(), "Release directory already exists")
    prepare_notes(archive.parent)
    native_check.verify_native()
    parts = reference_assets() if VERSION == '0.0.2' else []
    installer = f"Irism-{VERSION}-win-x64-lite.zip"
    require(archive.name == installer and not archive.is_symlink(), "Expected stable installer")
    checksum = archive.with_suffix(".zip.sha256").read_text("ascii").strip()
    expected = digest(archive)
    require(checksum == f"{expected}  {installer}", "Installer hash mismatch")
    require(0 < archive.stat().st_size < 2 * 1024**3, "Installer exceeds asset limit")
    # Compares the exact rules-only distribution against the build allowlist,
    # and rejects an RC or a build that isn't the one in target/release.
    check_assets(archive, extras(VERSION))
    with ZipFile(archive) as z:
        exe = z.read("Irism.exe")
        validate_exe_bytes(exe, VERSION, VERSION)
    with TemporaryDirectory(dir=archive.parent) as stage:
        candidate = Path(stage) / folder.name
        candidate.mkdir()
        lite = candidate / installer
        with archive.open('rb') as src, lite.open('xb') as dst:
            copyfileobj(src, dst, length=4 * 1024**2)
        require(digest(lite) == expected, "Installer copy mismatch")
        worker = candidate / f"Irism-{VERSION}-win-x64-data1.exe"
        worker.write_bytes(exe)
        require(worker.read_bytes() == exe, "Updater copy mismatch")
        lines = [f"{expected}  {lite.name}", f"{digest(worker)}  {worker.name}"]
        for path, code in parts:
            part = candidate / path.name
            try:
                os.link(path, part)
            except OSError:
                copyfile(path, part)
            require(digest(part) == code, "Reference asset mismatch")
            lines.append(f"{code}  {part.name}")
        (candidate / "SHA256SUMS.txt").write_text("\n".join(lines)+"\n", encoding="ascii", newline="\n")
        candidate.rename(folder)
    release_cleanup.arm(folder, VERSION)
    print("Local only", folder)
    return folder


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    actions = parser.add_mutually_exclusive_group()
    actions.add_argument("--notes-only", action="store_true", help="Prepare the Markdown release body")
    actions.add_argument("--check-release", metavar="JSON", help=(
        "Check GitHub release JSON (- for stdin). A new local stable bundle triggers one-time "
        "RC and build cache cleanup after the public tag and downloads are verified."))
    args = parser.parse_args()
    if args.check_release:
        data = (sys.stdin.buffer.read() if args.check_release == "-"
                else Path(args.check_release).read_bytes())
        check_release(json.loads(data.decode("utf-8-sig")))
        print(f"v{VERSION} installation notes and ZIP verified")
    elif args.notes_only:
        OUTPUT.parent.mkdir(parents=True, exist_ok=True)
        prepare_notes(OUTPUT.parent)
    else:
        package()
