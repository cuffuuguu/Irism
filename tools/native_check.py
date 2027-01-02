"""Run the frozen drawing regression suite before making a stable deliverable."""
from pathlib import Path
import os
import re
import subprocess

ROOT = Path(__file__).resolve().parents[1]
# The public checkout contains the original M1 fixture, round-trip and recovery tests.
REQUIRED = frozenset({
    "old_fixture_can_be_saved_as_v2_without_editing_original",
    "format_roundtrip_and_corruption", "interrupted_save_recovery_and_png",
    "failed_save_does_not_damage_previous_document",
    "damaged_blocks_with_valid_checksum_are_rejected",
})


def check_output(output):
    passed = set(re.findall(r"^test (\w+) \.\.\. ok\s*$", output, re.MULTILINE))
    if not REQUIRED <= passed:
        raise ValueError("Missing native format coverage: " + ", ".join(sorted(REQUIRED - passed)))
    if len(re.findall(r"^test result: ok\. \d+ passed; 0 failed; 0 ignored;", output, re.MULTILINE)) != 2:
        raise ValueError("Incomplete native format tests")


def verify_native():
    env = os.environ.copy()
    if (ROOT / ".cargo-data/registry").is_dir():
        env.setdefault("CARGO_HOME", str(ROOT / ".cargo-data"))
    command = ["cargo", "test", "--locked", "-p", "irism-core",
               "--test", "document", "--test", "engine", "--", "--format=pretty", "--test-threads=1"]
    result = subprocess.run(command, cwd=ROOT, env=env, stdout=subprocess.PIPE,
                            text=True, encoding="utf-8", errors="replace")
    print(result.stdout, flush=True)
    result.check_returncode()
    check_output(result.stdout)


if __name__ == "__main__":
    verify_native()
