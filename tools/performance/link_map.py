"""Estimate linked code by library from an MSVC /MAP file.

Count from each code symbol up to the next in the same section. This
includes padding and unnamed code. Folded aliases share one span, assigned
to the first library in the map. The data sections have many fewer names,
so report their sizes separately instead of guessing their owners.
"""

import argparse
import collections
import re
from pathlib import Path


def analyze(path):
    sections = collections.Counter()
    code_end = {}
    symbols = collections.defaultdict(dict)
    with path.open(encoding="utf-8", errors="replace") as lines:
        for line in lines:
            fields = line.split()
            if len(fields) < 4 or not re.fullmatch(r"[0-9A-Fa-f]{4}:[0-9A-Fa-f]+", fields[0]):
                continue
            segment, offset = fields[0].split(":")
            offset = int(offset, 16)
            if fields[1].endswith("H") and fields[3] in ("CODE", "DATA"):
                size = int(fields[1][:-1], 16)
                sections[fields[2].split("$")[0]] += size
                if fields[3] == "CODE":
                    code_end[segment] = max(code_end.get(segment, 0), offset + size)
            elif segment in code_end and offset < code_end[segment]:
                owner = fields[-1].split(":")[0]
                owner = re.split(r"-[0-9a-f]{16}(?:\.|$)", owner)[0]
                if owner.endswith(".rcgu.o"):
                    owner = owner.split(".")[0]
                symbols[segment].setdefault(offset, owner)

    libraries = collections.Counter()
    for segment, end in code_end.items():
        for offset, library in sorted(symbols[segment].items(), reverse=True):
            libraries[library] += end - offset
            end = offset
        libraries["unattributed"] += end
    return sections, libraries


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("maps", type=Path, nargs="+")
    for path in parser.parse_args().maps:
        sections, libraries = analyze(path)
        if not libraries:
            parser.error(f"no code sections in {path}")
        print(path.name, "sections", sections.most_common())
        print("code bytes", sum(libraries.values()))
        for name, size in libraries.most_common(10):
            print(f"{size:>10} {name}")


if __name__ == "__main__":
    main()
