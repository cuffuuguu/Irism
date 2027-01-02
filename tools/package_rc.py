"""Build one local Windows ZIP with the built-in pose library and current license notices.

    python -B tools/package_rc.py stage
    # After building and testing the candidate in target/release:
    python -B tools/package_rc.py finish
    python -B tools/package_rc.py verify
    python -B tools/package_rc.py stage --stable

No repository scans, network requests, installation or publication. Python 3.11+.
"""
import argparse
import ctypes
import os
from hashlib import file_digest, sha256
from pathlib import Path
from tempfile import TemporaryDirectory
from zipfile import ZipFile, ZIP_DEFLATED

if __package__:
    from . import native_check, pack_notices
else:
    import native_check, pack_notices

ROOT = Path(__file__).resolve().parent.parent
BUILD_DIR = Path(os.environ.get("CARGO_TARGET_DIR") or ROOT / "target")
EXE = BUILD_DIR / "release/Irism.exe"
THUMBNAIL = EXE.with_name("irism_thumbnail.dll")
SHELL_TOOLS = [ROOT / "tools/Enable-IRSP.cmd", ROOT / "tools/Disable-IRSP.cmd"]
DOCS = [ROOT / "LICENSE.md"] + [
    ROOT / f"README{suffix}.md" for suffix in ("", ".en", ".ja", ".ko", ".zh-CN")
]
VERSION = (ROOT / "windows/VERSION").read_text("ascii").strip()
TABLES = tuple(f"guides/{topic}{suffix}.md" for topic in ("PEN-RESULTS", "CSP-COMPARISON", "SHORTCUTS")
               for suffix in ("", ".ja", ".zh-CN", ".ko", ".en"))
WORKFLOW_IMAGES = tuple(f"readme-assets/{code}-{mode}.png"
                        for code in ("zh-TW", "ja", "zh-CN", "ko", "en")
                        for mode in ("motions", "illustration", "pose", "comic", "blank"))


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def digest(path):
    with path.open("rb") as source:
        return file_digest(source, "sha256").hexdigest()


def validate_version(exe, number, product):
    """Read Windows version resources without launching the program."""
    require(exe.is_file() and not exe.is_symlink(), "Expected an ordinary executable")
    with exe.open("rb") as stream:
        require(stream.read(2) == b"MZ", "Missing DOS header")
        stream.seek(60)
        stream.seek(int.from_bytes(stream.read(4), "little"))
        require(stream.read(6) == b"PE\0\0\x64\x86", "Expected an x64 Windows binary")
    version = ctypes.WinDLL("version.dll")
    name = ctypes.c_wchar_p(str(exe.resolve()))
    size = version.GetFileVersionInfoSizeW(name, None)
    require(0 < size <= 1024 ** 2, "Missing Windows version info")
    info = ctypes.create_string_buffer(size)
    require(version.GetFileVersionInfoW(name, 0, size, info), "Cannot read version")
    ptr, length = ctypes.c_void_p(), ctypes.c_uint()

    def query(field):
        require(version.VerQueryValueW(info, ctypes.c_wchar_p(field), ctypes.byref(ptr),
                                       ctypes.byref(length)) and ptr.value and length.value,
                f"Version resource missing: {field}")

    query("\\")
    require(length.value >= 52, "Invalid fixed version resource")
    fixed = (ctypes.c_uint32 * 13).from_address(ptr.value)
    major, minor, patch = map(int, number.split("."))
    expected = [major << 16 | minor, patch << 16]
    require(fixed[0] == 0xfeef04bd and fixed[2:4] == fixed[4:6] == expected,
            "Numeric file or product version mismatch")
    for field, expected_text in (("FileVersion", number), ("ProductVersion", product),
                                  ("OriginalFilename", "Irism.exe")):
        query("\\StringFileInfo\\040904B0\\" + field)
        text = ctypes.wstring_at(ptr.value, length.value).rstrip("\0")
        require(text == expected_text, f"{field} must be {expected_text}, got {text!r}")
    if product != number:
        require(fixed[6] & fixed[7] & 2, "Candidate prerelease flag missing")


def validate_exe_bytes(data, number, product):
    """Check the exact bytes to be packaged even if a rebuild starts in parallel."""
    with TemporaryDirectory(prefix="Irism-version-") as folder:
        exe = Path(folder) / "Irism.exe"
        exe.write_bytes(data)
        validate_version(exe, number, product)


def stage(part):
    # Staging has a strict allowlist too. Never inherit a previous install.
    part.parent.mkdir(exist_ok=True, parents=True)
    with ZipFile(part, "x", compression=ZIP_DEFLATED) as archive:
        for name, data in pack_notices.collect().items():
            archive.writestr(name, data)


def check_assets(package, extras):
    approved = pack_notices.collect() | extras
    with ZipFile(package) as archive:
        names = archive.namelist()
        require(len(names) == len(set(n.casefold() for n in names)) and set(names) == set(approved),
                "Unexpected distribution member")
        for item in archive.infolist():
            expected = approved[item.filename]
            require(item.file_size == len(expected) and archive.read(item) == expected,
                    "Changed archive member " + item.filename)


def extras(product):
    binary = EXE.read_bytes()
    validate_exe_bytes(binary, VERSION, product)
    result = {"Irism.exe": binary}
    require(THUMBNAIL.is_file() and not THUMBNAIL.is_symlink(), "Build the Explorer provider first")
    shell = THUMBNAIL.read_bytes()
    require(shell[:2] == b"MZ" and all(n in shell for n in (b"DllGetClassObject", b"DllCanUnloadNow")),
            "Invalid thumbnail provider")
    validate_version(THUMBNAIL, VERSION, product)
    result[THUMBNAIL.name] = shell
    for tool in SHELL_TOOLS:
        require(tool.is_file() and not tool.is_symlink(), "Missing Explorer command")
        result[tool.name] = tool.read_bytes()
    for name in (*TABLES, *WORKFLOW_IMAGES):
        path = ROOT / name
        require(path.is_file() and not path.is_symlink(), f"Missing regular file: {name}")
        result[name] = path.read_bytes()
    for path in DOCS:
        require(path.is_file() and not path.is_symlink(), f"Missing regular file: {path.name}")
        result[path.name] = path.read_bytes()
    result["SHA256.txt"] = f"{sha256(binary).hexdigest().upper()}  Irism.exe\n".encode("ascii")
    return result


def build(action, rc, revision=None, *, destination=None):
    require(0 <= rc <= 65535, "Invalid candidate number")
    require(rc or revision is None, "A stable release has no candidate revision")
    require(revision is None or 1 <= revision <= 65535, "Invalid candidate revision")
    product = (f"{VERSION}-rc{rc}" + (f".{revision}" if revision is not None else "")) if rc else VERSION
    output = (destination or ROOT / "dist") / f"Irism-{product}-win-x64-lite.zip"
    part = output.with_suffix(".zip.part")
    checksum = output.with_suffix(".zip.sha256")
    if not rc and action in ("finish", "verify"):
        native_check.verify_native()
    if action == "verify":
        check_assets(output, extras(product))
        require(checksum.read_text("ascii").strip() == f"{digest(output)}  {output.name}",
                "Local checksum differs")
        return
    require(not output.exists() and not checksum.exists(), "Use another candidate number")
    if action == "stage":
        stage(part)
        return
    files = extras(product)
    require(part.is_file() and not part.is_symlink(), "Run stage first")
    check_assets(part, {})
    with ZipFile(part, "a", compression=ZIP_DEFLATED, compresslevel=4) as archive:
        for name, content in files.items():
            archive.writestr(name, content)
    check_assets(part, files)
    total = digest(part)
    part.rename(output)
    with checksum.open("x", encoding="ascii", newline="\n") as stream:
        stream.write(f"{total}  {output.name}\n")
    print("Ready locally", output, output.stat().st_size, total, flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["stage", "finish", "verify"])
    channel = parser.add_mutually_exclusive_group()
    channel.add_argument("--rc", type=int, default=3)
    channel.add_argument("--stable", action="store_true")
    parser.add_argument("--revision", type=int, help="Omit for rcN, use 1 for rcN.1")
    args = parser.parse_args()
    require(args.rc > 0, "For a stable release use --stable")
    build(args.action, 0 if args.stable else args.rc, args.revision)
