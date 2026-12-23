#!/usr/bin/env python3
"""Prints the licenses of the libraries that are part of the program.

Most ask that their text goes with every copy, and the plugin's zip holds
copies of the program. Run in this folder; `cargo` gives the libraries, for
all the systems the program is built for, and their files.
"""

import json
import pathlib
import re
import subprocess
import sys

NAMED = re.compile(r"(licen[sc]e|copying|notice|unlicense)", re.IGNORECASE)


def libraries() -> list[dict]:
    """The packages that end up in the program, by name: not those that only build or test it."""
    told = subprocess.run(
        ["cargo", "metadata", "--locked", "--format-version", "1"],
        check=True, stdout=subprocess.PIPE,
    )
    data = json.loads(told.stdout)
    nodes = {node["id"]: node for node in data["resolve"]["nodes"]}
    root = data["resolve"]["root"]
    found, waiting = set(), [root]
    while waiting:
        one = waiting.pop()
        if one in found:
            continue
        found.add(one)
        waiting += [
            needed["pkg"] for needed in nodes[one]["deps"]
            if any(kind["kind"] is None for kind in needed["dep_kinds"])
        ]
    packages = [one for one in data["packages"] if one["id"] in found - {root}]
    return sorted(packages, key=lambda one: (one["name"], one["version"]))


def texts(package: dict) -> list[str]:
    """What the package's own license files say."""
    folder = pathlib.Path(package["manifest_path"]).parent
    files = [one for one in sorted(folder.iterdir()) if one.is_file() and NAMED.search(one.name)]
    return [one.read_text(encoding="utf-8", errors="replace").strip() for one in files]


def main() -> None:
    sys.stdout.reconfigure(encoding="utf-8")
    packages = libraries()
    if not packages:
        sys.exit("There are no libraries, which cannot be.")
    users: dict[str, list[str]] = {}
    print("The ledger-pane program holds these libraries, each under its own license.")
    print("SQLite, which it holds too, is in the public domain.\n")
    for one in packages:
        found = texts(one)
        if not one["license"] and not found:
            sys.exit(f"{one['name']} {one['version']} names no license.")
        kept = "" if found else f", which has no file of it: {one['repository']}"
        print(f"- {one['name']} {one['version']}: {one['license'] or 'see its text'}{kept}")
        for text in found:
            users.setdefault(text, []).append(one["name"])
    for text, names in sorted(users.items(), key=lambda pair: pair[1]):
        print(f"\n{'=' * 72}\n{', '.join(dict.fromkeys(names))}\n{'=' * 72}\n\n{text}")


main()
