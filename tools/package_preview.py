"""Stable Windows package. Reuse the same offline allowlist as release candidates."""
import argparse
if __package__:
    from .package_rc import build, ROOT, VERSION
else:
    from package_rc import build, ROOT, VERSION

OUTPUT = ROOT / f"dist/Irism-{VERSION}-win-x64-lite.zip"


def stage():
    build("stage", 0)


def finish():
    build("finish", 0)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("stage", "finish", "verify"))
    build(parser.parse_args().action, 0)
