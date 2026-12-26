"""Build Markdown release notes from packaged binaries and published release dates."""

import argparse
import subprocess
import sys
import tarfile
import tomllib
import zipfile
from pathlib import Path


def git(*args):
    return subprocess.check_output(["git", *args], text=True).strip()


def previous_release(current, releases):
    reachable = set(git("tag", "--merged", "HEAD", "--list", "v[0-9]*").splitlines())
    for line in sorted(releases, reverse=True):
        _, tag = line.rstrip().split("\t")
        if tag != current and tag in reachable:
            return tag
    return None


def code_stats(previous):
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
        change = "— | — | —"
        if previous:
            rows = git("diff", "--numstat", "--no-renames", previous, "HEAD", "--", pattern)
            added = removed = 0
            for row in rows.splitlines():
                plus, minus, _ = row.split("\t", 2)
                added += int(plus)
                removed += int(minus)
            change = f"{added:,} | {removed:,} | {added - removed:+,}"
        print(f"| `{folder}/` | {len(files)} | {total:,} | {change} |")
    print("\nPhysical Rust lines including comments and blanks. Moves count as removal and addition.")
    deps = tomllib.loads(Path("Cargo.toml").read_text())["dependencies"]
    print(f"Direct dependencies: {len(deps)}.\n")


def sizes(dist):
    print("## Release size\n")
    print("| Target | Executable | Download |")
    print("| --- | ---: | ---: |")
    for path in sorted(dist.glob("vid-eds-mcp-*")):
        if path.suffix == ".zip":
            with zipfile.ZipFile(path) as archive:
                size = archive.getinfo("vid-eds-mcp.exe").file_size
        else:
            with tarfile.open(path, "r:gz") as archive:
                size = archive.getmember("vid-eds-mcp").size
        target = path.name.removeprefix("vid-eds-mcp-").removesuffix(".tar.gz").removesuffix(".zip")
        print(f"| `{target}` | {size / 2**20:.2f} MiB | {path.stat().st_size / 2**20:.2f} MiB |")
    print()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("dist", type=Path)
    parser.add_argument("tag")
    args = parser.parse_args()
    code_stats(previous_release(args.tag, sys.stdin))
    sizes(args.dist)
    print((args.dist / "benchmark.md").read_text())
