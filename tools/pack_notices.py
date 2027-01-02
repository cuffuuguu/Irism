"""Collect license files from the locked build instead of copying an older product ZIP."""
import json
import os
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parents[1]


def collect():
    env = os.environ.copy()
    if (ROOT / ".cargo-data/registry").is_dir():
        env.setdefault("CARGO_HOME", str(ROOT / ".cargo-data"))
    def output(*args):
        return subprocess.check_output(args, cwd=ROOT, env=env).decode("utf8").strip()
    metadata = json.loads(output("cargo", "metadata", "--locked", "--offline",
                                 "--filter-platform", "x86_64-pc-windows-msvc", "--format-version", "1"))
    files = {"notices/PROFILES.md": (ROOT / "core/resources/PROFILES.md").read_bytes()}
    dependencies = []
    for dep in sorted(metadata["packages"], key=lambda p: (p["name"], p["version"])):
        if not dep["source"]:
            continue
        name, version = dep["name"], dep["version"]
        folder = Path(dep["manifest_path"]).parent
        legal = [p for p in folder.iterdir() if p.is_file() and not p.is_symlink()
                 and re.match(r"^(licen[sc]e|copying|copyright|notice)", p.name, re.I)]
        if not legal and name == "brushkit-abr":
            legal = [ROOT / "tools/licenses/brushkit/LICENSE"]
        if not legal and name in ("rust-motion-psd", "rust-motion-color", "rust-motion-cms") and "Apache-2.0" in dep["license"]:
            legal = [ROOT / "tools/licenses/apache/LICENSE-APACHE"]
        if not legal:
            raise ValueError(f"No license for {name}-{version}")
        for path in sorted(legal):
            files[f"notices/{name}-{version}/{path.name}"] = path.read_bytes()
        dependencies.append(f"{name}-{version}   {dep['license']}   https://crates.io/crates/{name}/{version}")
    files["notices/dependencies.txt"] = ("\n".join(dependencies) + "\n").encode()
    docs = Path(output("rustc", "--print", "sysroot")) / "share/doc/rust"
    if (docs / "COPYRIGHT-library.html").is_file():
        files["notices/COPYRIGHT-library.html"] = (docs / "COPYRIGHT-library.html").read_bytes()
        for path in sorted((docs / "licenses").rglob("*")):
            if path.is_file() and not path.is_symlink():
                files["notices/" + path.relative_to(docs).as_posix()] = path.read_bytes()
    return files
