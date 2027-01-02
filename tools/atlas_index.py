"""Package the data1 reference pages separately from any version of Irism."""
from hashlib import sha256, file_digest
from pathlib import Path
import argparse
import json

ROOT = Path(__file__).resolve().parents[1]
INDEX = ROOT/'windows/src/updates/atlas-data1.json'
SIZE = 16 * 1024 * 1024
PART_SIZE = 1_700_000_000
TOTAL = 8_432_880_846
DEFAULT_OUT = ROOT/'dist/reference-v0.0.2'


def volume_name(i):
    return f'Irism-reference-data1-{i+1:02}.bin'


def verify_parts(folder, manifest):
    volumes = manifest['volumes']
    if len(volumes) != 5 or sum(v['size'] for v in volumes) != TOTAL:
        raise ValueError('Unexpected data1 volume map')
    for i, record in enumerate(volumes):
        p = folder / volume_name(i)
        if (not p.is_file() or p.is_symlink() or p.stat().st_size != record['size']
                or not 0 < record['size'] < 2 * 1024**3):
            raise ValueError(f'Wrong size for {p.name}')
        with p.open('rb') as f:
            if file_digest(f, 'sha256').hexdigest() != record['sha256']:
                raise ValueError(f'Changed reference volume {p.name}')


def pack(source, folder, manifest):
    """Revalidate every original data1 block before including it in a release."""
    folder.mkdir(parents=True, exist_ok=True)
    expected = [f'{kind}-{i:02}.{ext}' for kind, ext in [('pose','irsa'),('light','irsl')] for i in range(13)]
    if [f['name'] for f in manifest['files']] != expected:
        raise ValueError('Unexpected reference list')
    out = None
    offset = 0
    volumes, files = [], []
    try:
        for item in manifest['files']:
            path = source/item['name']
            start = offset
            if not path.is_file() or path.is_symlink() or path.stat().st_size != item['size']:
                raise ValueError(f'Invalid reference page {path.name}')
            with path.open('rb') as src:
                for digest in item['chunks']:
                    data = src.read(SIZE)
                    if not data or sha256(data).hexdigest() != digest:
                        raise ValueError(f'Unverified data1 block in {path.name}')
                    while data:
                        if out is None:
                            name = folder/volume_name(len(volumes))
                            out = name.open('xb')
                            hasher = sha256()
                        block = data[:PART_SIZE-out.tell()]
                        out.write(block)
                        hasher.update(block)
                        offset += len(block)
                        data = data[len(block):]
                        if out.tell() == PART_SIZE or offset == TOTAL:
                            volumes.append(dict(size=out.tell(), sha256=hasher.hexdigest()))
                            out.close()
                            print('Verified blocks for', name.name, volumes[-1], flush=True)
                            out = None
                if src.read(1) or offset-start != item['size']:
                    raise ValueError(f'Unexpected data1 length for {path.name}')
            files.append(dict(item, start=start))
    finally:
        if out is not None:
            out.close()
    if offset != TOTAL or len(volumes) != 5:
        raise ValueError('Incomplete data1 package')
    return dict(volumes=volumes, files=files)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--write', action='store_true', help='build new reference volumes in an empty destination')
    parser.add_argument('--source', type=Path, default=ROOT/'target/m3/knowledge-v2')
    parser.add_argument('--out', type=Path, default=DEFAULT_OUT)
    args=parser.parse_args()
    original = json.loads(INDEX.read_text('ascii'))
    manifest = pack(args.source,args.out,original) if args.write else original
    verify_parts(args.out,manifest)
    if args.write:
        staged = INDEX.with_suffix('.json.part')
        staged.write_text(json.dumps(manifest,indent=2)+'\n',encoding='ascii',newline='\n')
        staged.replace(INDEX)
    print('data1 verified, 5 volumes and 26 reference files')


if __name__ == '__main__':
    main()
