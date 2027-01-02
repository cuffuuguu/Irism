"""Local, offline inputs to the experimental desktop and tablet kits."""
from pathlib import Path
import hashlib
import os
import tarfile
import tomllib

ROOT = Path(__file__).resolve().parents[1]
BASE_VERSION = (ROOT / 'windows/VERSION').read_text().strip()
VERSION = BASE_VERSION


def sqlite_source():
    """Use only Cargo's authenticated source archive, never the local DB."""
    package, = (item for item in tomllib.loads((ROOT / 'Cargo.lock').read_text())['package']
                if item['name'] == 'libsqlite3-sys')
    name = package['name'] + '-' + package['version']
    homes = [Path(os.environ.get('CARGO_HOME', Path.home() / '.cargo')), ROOT / '.cargo-data']
    for home in homes:
        for path in (home / 'registry/cache').glob('*/' + name + '.crate'):
            with path.open('rb') as stream:
                if hashlib.file_digest(stream, 'sha256').hexdigest() != package['checksum']:
                    continue
                stream.seek(0)
                with tarfile.open(fileobj=stream, mode='r:gz') as arc:
                    return arc.extractfile(name + '/sqlite3/sqlite3.c').read()
    raise FileNotFoundError('Missing verified ' + name + '.crate in the Cargo cache')


def notices():
    folder = ROOT / 'dist' / ('Irism-' + VERSION.lower() + '-win-x64-lite') / 'notices'
    if not (folder / 'dependencies.txt').is_file():
        raise FileNotFoundError('Prepare the matching dependency notices before packaging')
    for p in sorted(folder.rglob('*')):
        if p.is_file() and p.resolve() == p and p.suffix.lower() in ('.txt', '.md', '.html', '', '.0', '.tsv'):
            yield 'notices/' + p.relative_to(folder).as_posix(), p.read_bytes()
    yield 'LICENSE.md', (ROOT / 'LICENSE.md').read_bytes()
