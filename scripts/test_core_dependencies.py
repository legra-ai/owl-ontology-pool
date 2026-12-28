"""Check that the generic pool core stays dependency-minimal and file-free.

With `default-features = false` the crate must not pull the file loader's
dependencies (`blake3`, `quick-xml`), must use Tokio for
its `sync` primitives only (no `fs`, no runtime), and its always-compiled
modules must not name any file, network or process API. No feature may
bring a codec.
"""
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parent.parent
FORBIDDEN_CRATES = {"async-fs-io", "blake3", "ignore", "quick-xml", "tempfile"}
# An application chooses its codecs; no feature of this crate brings one.
CODEC = re.compile(r".*-codec|owl-rdf-mapping")
ALLOWED_TOKIO_FEATURES = {"sync"}
FORBIDDEN_SOURCE = re.compile(
    r"\b(std::fs|tokio::fs|std::net|tokio::net|std::process|tokio::process|tokio::io|"
    r"std::env|File::|OpenOptions|read_to_string|read_dir)\b"
)


def tree(*arguments: str) -> str:
    return subprocess.check_output(
        ["cargo", "tree", "--locked", *arguments], cwd=ROOT, text=True)


def crates(*arguments: str) -> set[str]:
    listing = tree("-e", "normal", "--prefix", "none", "--format", "{p}", *arguments)
    return {line.split()[0] for line in listing.splitlines() if line.strip()}


def core_modules() -> list[str]:
    """Modules of `src/lib.rs` that no Cargo feature gates."""
    modules, gated = [], False
    for line in (ROOT / "src/lib.rs").read_text().splitlines():
        if line.startswith("#[cfg(feature"):
            gated = True
            continue
        found = re.fullmatch(r"mod (\w+);", line.strip())
        if found and not gated:
            modules.append(found.group(1))
        gated = False
    return modules


def is_gated(path: Path) -> bool:
    """Whether `path` is a submodule its parent compiles only under a feature."""
    parent = path.parent / "mod.rs"
    if not parent.exists():
        return False
    declaration = re.search(
        rf"#\[cfg\(feature[^\n]*\]\n(?:pub )?mod {re.escape(path.stem)};", parent.read_text())
    return declaration is not None


def main() -> int:
    failures = []
    core = crates("--no-default-features")
    failures += [f"the core depends on {name}" for name in sorted(core & FORBIDDEN_CRATES)]
    default = crates()
    failures += [f"the library depends on the codec {name}"
                 for name in sorted(crates("--all-features")) if CODEC.fullmatch(name)]
    for name in ("async-fs-io", "blake3", "ignore", "quick-xml"):
        if name not in default:
            failures.append(f"{name} is missing from the default tree: this check sees nothing")
    features = set(re.findall(
        r'tokio feature "([\w-]+)"',
        tree("-e", "normal,features", "--no-default-features", "-i", "tokio")))
    features.discard("default")
    extra = features - ALLOWED_TOKIO_FEATURES
    if extra:
        failures.append(f"the core enables Tokio features {sorted(extra)}")
    modules = core_modules()
    if not {"pool", "registry"} <= set(modules):
        failures.append(f"pool and registry must be core modules, found {modules}")
    for module in modules:
        for path in sorted((ROOT / "src" / module).rglob("*.rs")):
            if is_gated(path):
                continue
            for number, line in enumerate(path.read_text().splitlines(), 1):
                if FORBIDDEN_SOURCE.search(line):
                    failures.append(f"{path.relative_to(ROOT)}:{number}: {line.strip()}")
    for failure in failures:
        print(failure, file=sys.stderr)
    print(f"core: {len(core)} crates, Tokio features {sorted(features)}, "
          f"modules {modules}; {len(failures)} failures")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
