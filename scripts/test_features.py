"""Lint and test the crate under each Cargo feature on its own.

The default build hides a missing `cfg`: this builds the generic core with
no feature, then each feature alone, and runs the tests of the core.
"""
from pathlib import Path
import subprocess
import sys
import tomllib

ROOT = Path(__file__).resolve().parent.parent
# `default` is what every other CI step builds; `rdf-mapping` is the shared
# part of the RDF syntaxes and is documented as not useful on its own.
SKIPPED = {"default", "rdf-mapping"}


def cargo(*arguments: str) -> bool:
    print("+ cargo", *arguments, flush=True)
    return subprocess.run(["cargo", *arguments], cwd=ROOT).returncode == 0


def main() -> int:
    features = tomllib.loads((ROOT / "Cargo.toml").read_text())["features"]
    selections = [[]] + [["--features", name] for name in sorted(features) if name not in SKIPPED]
    failed = []
    for selection in selections:
        name = selection[-1] if selection else "(none)"
        for target in ("--lib", "--tests"):
            lint = ("clippy", "--locked", "--no-default-features", *selection, target,
                    "--", "-D", "warnings")
            if not cargo(*lint):
                failed.append(f"clippy {target} with {name}")
    if not cargo("test", "--locked", "--no-default-features", "--lib", "--tests"):
        failed.append("tests of the core")
    if not cargo("doc", "--locked", "--no-deps", "--no-default-features"):
        failed.append("documentation of the core")
    for failure in failed:
        print(f"FAILED: {failure}", file=sys.stderr)
    print(f"{len(selections)} feature selections checked, {len(failed)} failures")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
