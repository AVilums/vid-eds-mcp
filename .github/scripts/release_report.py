"""Usage: release_report.py DIST TAG < published-releases.tsv"""

import subprocess
import sys
import tarfile
import tomllib
import zipfile
from pathlib import Path


def git(*args):
    return subprocess.check_output(["git", *args], text=True).strip()


def changes(previous, pattern):
    if not previous:
        return "— | — | —"
    rows = git("diff", "--numstat", "--no-renames", previous, "HEAD", "--", pattern)
    counts = [row.split("\t", 2) for row in rows.splitlines()]
    added = sum(int(row[0]) for row in counts)
    removed = sum(int(row[1]) for row in counts)
    return f"{added:,} | {removed:,} | {added - removed:+,}"


def executable_size(path):
    if path.suffix == ".zip":
        with zipfile.ZipFile(path) as archive:
            return archive.getinfo("vid-eds-mcp.exe").file_size
    with tarfile.open(path, "r:gz") as archive:
        return archive.getmember("vid-eds-mcp").size


if len(sys.argv) != 3:
    raise SystemExit(__doc__)
dist = Path(sys.argv[1])
reachable = set(git("tag", "--merged", "HEAD", "--list", "v[0-9]*").splitlines())
reachable.discard(sys.argv[2])
tags = (line.rstrip().split("\t")[1] for line in sorted(sys.stdin, reverse=True))
previous = next((tag for tag in tags if tag in reachable), None)

print("## Code footprint\n")
if previous:
    commits = git("rev-list", "--count", f"{previous}..HEAD")
    print(f"Compared with `{previous}` · {commits} commits since that release.\n")
else:
    print("No earlier published release found in this history.\n")
print("| Directory | Rust files | Lines | Added | Removed | Net |")
print("| --- | ---: | ---: | ---: | ---: | ---: |")
for folder in ("src", "tests"):
    pattern = f"{folder}/*.rs"
    files = git("ls-files", "--", pattern).splitlines()
    total = sum(len(Path(name).read_bytes().splitlines()) for name in files)
    print(f"| `{folder}/` | {len(files)} | {total:,} | {changes(previous, pattern)} |")

deps = tomllib.loads(Path("Cargo.toml").read_text())["dependencies"]
print("\nPhysical Rust lines including comments and blanks. Moves count as removal and addition.")
print(f"Direct dependencies: {len(deps)}.\n")
print("## Release size\n")
print("| Target | Executable | Download |")
print("| --- | ---: | ---: |")
for path in sorted(dist.glob("vid-eds-mcp-*")):
    target = path.name.removeprefix("vid-eds-mcp-").removesuffix(".tar.gz").removesuffix(".zip")
    print(f"| `{target}` | {executable_size(path) / 2**20:.2f} MiB | {path.stat().st_size / 2**20:.2f} MiB |")
print()
print((dist / "benchmark.md").read_text())
