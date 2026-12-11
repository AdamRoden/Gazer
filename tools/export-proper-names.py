#!/usr/bin/env python3
"""Write gazer-core/data/proper-names.txt from the proper column of word-ranks.txt."""

import pathlib

ROOT = pathlib.Path(__file__).resolve().parents[1]
SRC = ROOT / "resources" / "predict" / "word-ranks.txt"
DST = ROOT / "gazer-core" / "data" / "proper-names.txt"


def main() -> None:
    names = set()
    for line in SRC.read_text(encoding="utf-8").splitlines():
        if not line or line.startswith("#"):
            continue
        cols = line.split("\t")
        if len(cols) < 3 or cols[2] != "1":
            continue
        word = cols[0].lower()
        if word:
            names.add(word)
    ordered = sorted(names)
    DST.parent.mkdir(parents=True, exist_ok=True)
    DST.write_bytes(("\n".join(ordered) + "\n").encode("ascii"))
    print(f"{len(ordered)} names -> {DST.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
