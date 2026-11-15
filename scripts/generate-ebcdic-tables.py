#!/usr/bin/env python3
"""Pinned IBM932/943 numeric UCM data -> native tables; never invoked by build/runtime."""
import hashlib
import json
from pathlib import Path
import re
import struct
import sys

SOURCES = {
    932: ("ibm-932_P120-1999.ucm", "97ebd47dc1e2d61ed563ce7f1739ffb20ad5737618d5726aff859b9aafa69d6c"),
    943: ("ibm-943_P130-1999.ucm", "14773a8df800465dbc98249b1e6cc91377b40ee849dcb978e937937515e4ac61"),
}
BASE_URL = "https://raw.githubusercontent.com/unicode-org/icu-data/main/charset/data/ucm/"
ENTRY = re.compile(r"<U([0-9A-Fa-f]{4,6})>\s+((?:\\x[0-9A-Fa-f]{2})+)\s+\|([0-3])")


def digest(data):
    """Fingerprint public numeric data, never environment or credential files."""
    return hashlib.sha256(data).hexdigest()


def parse(data, ccsid):
    """Reject unknown CHARMAP syntax instead of silently omitting mappings."""
    header, entries = {}, []
    active = ended = False
    for line in data.decode("ascii").splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        if line == "CHARMAP":
            if active or ended:
                raise ValueError("duplicate CHARMAP")
            active = True
        elif line == "END CHARMAP":
            if not active:
                raise ValueError("unexpected CHARMAP end")
            active, ended = False, True
        elif active:
            match = ENTRY.fullmatch(line)
            if not match:
                raise ValueError("unsupported mapping entry")
            cp = int(match[1], 16)
            raw = bytes(int(n, 16) for n in re.findall(r"\\x([0-9A-Fa-f]{2})", match[2]))
            if cp > 0x10FFFF or 0xD800 <= cp <= 0xDFFF or len(raw) not in (1, 2):
                raise ValueError("invalid scalar or byte length")
            entries.append((cp, raw, int(match[3])))
        elif not ended:
            match = re.fullmatch(r"<([\w:]+)>\s+(.+)", line)
            if not match:
                raise ValueError("unsupported header")
            header.setdefault(match[1], []).append(match[2].strip('"'))
        else:
            raise ValueError("unexpected data after CHARMAP")
    expected = {"code_set_name": SOURCES[ccsid][0][:-4], "uconv_class": "MBCS",
                "mb_cur_min": "1", "mb_cur_max": "2", "subchar": r"\xFC\xFC", "subchar1": r"\x7F"}
    if active or not ended or not entries or any(header.get(k) != [v] for k, v in expected.items()):
        raise ValueError("incomplete or different converter")
    return entries


def maps(entries):
    """Keep directions distinct; roundtrip wins over a one-way encode fallback."""
    decode, encode, priority = {}, {}, {}
    for cp, raw, flag in entries:
        packed = len(raw) << 16 | int.from_bytes(raw, "big")
        if flag in (0, 3):
            if packed in decode and decode[packed] != cp:
                raise ValueError("conflicting decode mapping")
            decode[packed] = cp
        if flag in (0, 1):
            rank = 0 if flag == 0 else 1
            if cp in encode and priority[cp] == rank and encode[cp] != packed:
                raise ValueError("conflicting encode mapping")
            if cp not in encode or rank < priority[cp]:
                encode[cp], priority[cp] = packed, rank
    return decode, encode


def main():
    """Calculate/validate all outputs before creating a new output directory."""
    if len(sys.argv) != 3:
        raise ValueError("usage: generate-ebcdic-tables.py <UCM directory> <NEW output directory>")
    source = Path(sys.argv[1]).resolve(strict=True)
    output = Path(sys.argv[2]).absolute()
    if not source.is_dir() or output.exists() or output.is_symlink():
        raise ValueError("expected data directory and new output directory")
    outputs, assets, inputs = {}, {}, {}
    for ccsid, (name, expected_hash) in SOURCES.items():
        path = source / name
        if path.is_symlink():
            raise ValueError("symlink input is not allowed")
        data = path.read_bytes()
        if digest(data) != expected_hash:
            raise ValueError("source fingerprint differs")
        entries = parse(data, ccsid)
        inputs[str(ccsid)] = {"file": name, "url": BASE_URL + name, "sha256": expected_hash,
                              "entries": len(entries), "subchar": "fcfc", "subchar1": "7f"}
        for direction, values in zip(("decode", "encode"), maps(entries), strict=True):
            filename = f"ibm{ccsid}-mbcs-{direction}.bin"
            raw = b"".join(struct.pack("<II", key, value) for key, value in sorted(values.items()))
            outputs[filename] = raw
            assets[filename] = {"entries": len(values), "bytes": len(raw), "sha256": digest(raw),
                                "source": BASE_URL + name,
                                "layout": "sorted u32 LE key/value; byte sequence = length<<16 | big-endian bytes"}
    metadata = {"schema_version": 1, "sources": inputs, "assets": assets,
                "generator_sha256": digest(Path(__file__).read_bytes()),
                "rules": {"decode_flags": [0, 3], "encode_flags": [0, 1],
                          "encode_priority": "roundtrip before fallback", "flag2": "substitution-only; not a mapping"},
                "license": {"name": "Unicode License V3", "notice": "licenses/Unicode-icu-data-3.0.txt"}}
    outputs["metadata-mbcs.json"] = (json.dumps(metadata, indent=2, sort_keys=True) + "\n").encode()
    output.mkdir()
    for name, raw in outputs.items():
        (output / name).write_bytes(raw)
    print(f"native numeric tables: {len(assets)} assets", file=sys.stderr)


if __name__ == "__main__":
    main()
