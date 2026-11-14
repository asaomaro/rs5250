#!/usr/bin/env python3
"""独立UCM解析と明示oracle入力から数値表を作る。通常build/testでは呼ばない。"""
import hashlib
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import sys

UCM_FILES = {
    37: "ibm-37_P100-1999.ucm",
    273: "ibm-273_P100-1995.ucm",
    930: "ibm-930_P120-1999.ucm",
    939: "ibm-939_P120-1999.ucm",
    1399: "ibm-1399_P110-2003.ucm",
}
ENTRY = re.compile(r"<U([0-9A-Fa-f]{4,6})>\s+((?:\\x[0-9A-Fa-f]{2})+)\s+\|([0-9])")
COMPOSITE = re.compile(r"(?:<U[0-9A-Fa-f]{4,6}>){2,}\s+(?:\\x[0-9A-Fa-f]{2})+\s+\|[0-3]")
NUMBER = r"(?:0x[0-9a-fA-F]+|[0-9]+)"


def digest(data):
    """コード/Unicodeデータの指紋であり、資格情報のhashは採取しない。"""
    return hashlib.sha256(data).hexdigest()


def git(root, *args):
    """Git追跡済みコードと原版commitだけを問い合わせる。"""
    return subprocess.check_output(["git", "-C", str(root), *args]).decode("utf-8")


def read_source(root, relative, inputs):
    """明示したコード/data入力を原版内に限定し、出所を記録する。"""
    path = (root / relative).resolve(strict=True)
    if not path.is_relative_to(root) or any(p.startswith(".env") for p in path.parts):
        raise ValueError("not repository code/data")
    data = path.read_bytes()
    inputs[relative] = digest(data)
    return data


def parse_ucm(text):
    """方向flagと元の順序を保持する。未認識のCHARMAP行を無言で捨てない。"""
    header, entries, skipped = {}, [], []
    inside = False
    for line_number, raw in enumerate(text.splitlines(), 1):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        if line == "CHARMAP":
            if inside:
                raise ValueError("nested CHARMAP")
            inside = True
            continue
        if line == "END CHARMAP":
            inside = False
            continue
        if not inside:
            match = re.fullmatch(r"<([\w:]+)>\s+(.+)", line)
            if match:
                header[match[1]] = match[2].strip('"')
            continue
        match = ENTRY.fullmatch(line)
        if not match:
            if COMPOSITE.fullmatch(line):
                skipped.append(line_number)
                continue
            raise ValueError("unsupported CHARMAP entry")
        flag = int(match[3])
        cp = int(match[1], 16)
        encoded = bytes(int(value, 16) for value in re.findall(r"\\x([0-9a-fA-F]{2})", match[2]))
        if flag not in (0, 1, 2, 3) or cp > 0x10FFFF or 0xD800 <= cp <= 0xDFFF:
            raise ValueError("invalid UCM scalar or flag")
        entries.append((cp, encoded, flag))
    if inside or not entries or not {"code_set_name", "uconv_class", "subchar", "mb_cur_max"} <= header.keys():
        raise ValueError("incomplete UCM")
    return header, entries, skipped


def numeric_array(text, name, pairs=False):
    """自PJのTSから数値事実だけを取り出す。TSのコードやコメントは生成物へ写さない。"""
    match = re.search(r"export const " + re.escape(name) + r"\s*:[^=]+?=\s*\[(.*?)\];", text, re.S)
    if not match:
        raise ValueError("numeric TS array not found")
    body = re.sub(r"//[^\n]*", "", match[1])
    if pairs:
        pattern = re.compile(r"\[\s*(" + NUMBER + r")\s*,\s*(" + NUMBER + r")\s*\]")
        values = [[int(m[1], 0), int(m[2], 0)] for m in pattern.finditer(body)]
        rest = pattern.sub("", body)
    else:
        pattern = re.compile(NUMBER)
        values = [int(m[0], 0) for m in pattern.finditer(body)]
        rest = pattern.sub("", body)
    if not values or re.sub(r"[\s,]", "", rest):
        raise ValueError("non-numeric TS array content")
    return values


def validate_oracle(root, path):
    """819観測の完全性と全src/dist指紋を検査し、Latin1等で不足を補完しない。"""
    if path.name.startswith(".env") or path.suffix != ".json":
        raise ValueError("expected oracle JSON")
    raw = path.read_bytes()
    fixture = json.loads(raw)
    if type(fixture.get("schema_version")) is not int or fixture["schema_version"] != 1:
        raise ValueError("unsupported oracle schema")
    if fixture.get("source_commit") != git(root, "rev-parse", "HEAD").strip():
        raise ValueError("oracle source commit mismatch")
    runtime = fixture.get("oracle_runtime")
    if not isinstance(runtime, dict) or set(runtime) != {"node", "icu"} or any(not isinstance(runtime.get(k), str) or not runtime[k].strip() for k in ("node", "icu")):
        raise ValueError("oracle runtime unavailable")
    tracked = git(root, "ls-files", "-z").split("\0")
    sources = [p for p in tracked if p.startswith("packages/ebcdic/src/") and p.endswith(".ts")]
    if not sources:
        raise ValueError("oracle sources unavailable")
    expected = {"packages/ebcdic/package.json"}
    for p in sources:
        expected.update([p, p.replace("/src/", "/dist/")[:-3] + ".js", p.replace("/src/", "/dist/")[:-3] + ".d.ts"])
    fingerprints = fixture.get("sources")
    if not isinstance(fingerprints, dict) or set(fingerprints) != expected:
        raise ValueError("oracle source fingerprint set incomplete")
    for p in sorted(expected):
        actual = (root / p).resolve(strict=True)
        if not actual.is_relative_to(root) or fingerprints[p] != digest(actual.read_bytes()):
            raise ValueError("oracle source content mismatch")
    observed = fixture["text"]["single_byte"]["819"]
    if not isinstance(observed, list) or len(observed) != 256:
        raise ValueError("819 byte coverage incomplete")
    decode = []
    for item in observed:
        if not isinstance(item, dict) or set(item) != {"ok"} or not isinstance(item["ok"], dict):
            raise ValueError("819 byte observation failed")
        result = item["ok"]
        units = result.get("units")
        if result.get("newline") != "lf" or not isinstance(units, list) or len(units) != 1 or type(units[0]) is not int or not 0 <= units[0] <= 0xFFFF:
            raise ValueError("819 byte observation shape invalid")
        decode.append(units[0])
    return fixture, decode, {"sha256": digest(raw), "oracle_runtime": runtime, "source_commit": fixture["source_commit"]}


def reverse_first(decode, omit_replacement=False):
    """OEM/819だけは原版のfirst-byte優先を再現する。UCMのencode表には使用しない。"""
    result = {}
    for byte, cp in enumerate(decode):
        if not omit_replacement or cp != 0xFFFD:
            result.setdefault(cp, byte)
    return result


def main(argv):
    """全表とmetadataを計算・照合してから、新規出力先へ書き出す。"""
    if len(argv) != 3:
        raise ValueError("usage: generate-ebcdic-tables.py <source-root> <oracle-fixtures.json> <NEW output-dir>")
    root = Path(argv[0]).resolve(strict=True)
    fixture_path = Path(argv[1]).resolve(strict=True)
    requested = Path(argv[2]).absolute()
    output = requested.parent.resolve(strict=True) / requested.name
    if output.is_relative_to(root) or output.exists() or output.is_symlink():
        raise ValueError("output must be new and outside original")
    fixture, decoder819, oracle_input = validate_oracle(root, fixture_path)
    inputs, outputs, assets, ucm_sources = {}, {}, {}, []

    def emit(name, values, source_path, array=False):
        """固定LE形式を使い、alignmentやhost endianに依存するメモリ表現を出さない。"""
        if array:
            if len(values) != 256 or any(type(v) is not int or not 0 <= v <= 0xFFFF for v in values):
                raise ValueError("invalid SBCS decode array")
            data = struct.pack("<256H", *values)
            count, layout = 256, "u16 little-endian[256]"
        else:
            ordered = sorted(values.items())
            if any(type(k) is not int or type(v) is not int or not 0 <= k <= 0xFFFFFFFF or not 0 <= v <= 0xFFFFFFFF for k, v in ordered):
                raise ValueError("invalid mapping record")
            data = b"".join(struct.pack("<II", key, value) for key, value in ordered)
            count, layout = len(ordered), "sorted unique key/value u32 little-endian records (8 bytes)"
        if name in outputs:
            raise ValueError("duplicate generated asset")
        outputs[name] = data
        assets[name] = {"entries": count, "bytes": len(data), "sha256": digest(data), "layout": layout, "source": source_path}

    for ccsid, filename in UCM_FILES.items():
        source_path = f"tools/gen-tables/ucm/{filename}"
        header, entries, skipped = parse_ucm(read_source(root, source_path, inputs).decode("utf-8"))
        mixed = ccsid in (930, 939, 1399)
        if header["uconv_class"] != ("EBCDIC_STATEFUL" if mixed else "SBCS"):
            raise ValueError("unexpected UCM class")
        if mixed and (header["subchar"] != r"\xFE\xFE" or header.get("subchar1") != r"\x3F"):
            raise ValueError("unsupported stateful substitution header")
        sb_decode, sb_encode, db_decode, db_encode = [0xFFFD] * 256, {}, {}, {}
        for cp, encoded, flag in entries:
            if len(encoded) == 1:
                if flag in (0, 3):
                    sb_decode[encoded[0]] = cp & 0xFFFF
                if flag in (0, 1):
                    sb_encode[cp] = encoded[0]
            elif mixed and len(encoded) == 2:
                pair = int.from_bytes(encoded, "big")
                if flag in (0, 3):
                    db_decode[pair] = cp
                if flag in (0, 1):
                    db_encode[cp] = pair
            else:
                raise ValueError("unsupported UCM byte width")
        original = fixture["tables"][str(ccsid)]
        if sb_decode != original["sbcs"]["decode"] or sorted(map(list, sb_encode.items())) != original["sbcs"]["encode"]:
            raise ValueError("independent SBCS maps differ from oracle")
        emit(f"ibm{ccsid}-sbcs-decode.bin", sb_decode, source_path, array=True)
        emit(f"ibm{ccsid}-sbcs-encode.bin", sb_encode, source_path)
        if mixed:
            if sorted(map(list, db_decode.items())) != original["dbcs"]["decode"] or sorted(map(list, db_encode.items())) != original["dbcs"]["encode"]:
                raise ValueError("independent DBCS maps differ from oracle")
            emit(f"ibm{ccsid}-dbcs-decode.bin", db_decode, source_path)
            emit(f"ibm{ccsid}-dbcs-encode.bin", db_encode, source_path)
        ucm_sources.append({"file": source_path, "code_set_name": header["code_set_name"], "entries": len(entries),
                            "skipped_composite_count": len(skipped), "skipped_lines": skipped,
                            "sub_sbcs": original["sbcs"]["sub"], "sub_dbcs": original.get("dbcs", {}).get("sub")})

    oem_source = "packages/ebcdic/src/oem-tables.ts"
    oem_text = read_source(root, oem_source, inputs).decode("utf-8")
    for ccsid in (850, 437, 1252):
        high = numeric_array(oem_text, f"CP{ccsid}_HIGH")
        if len(high) != 128:
            raise ValueError("incomplete OEM numeric array")
        decode = list(range(128)) + high
        encode = reverse_first(decode)
        original = fixture["oem_tables"][str(ccsid)]
        if decode != original["decode"] or sorted(map(list, encode.items())) != original["encode"]:
            raise ValueError("independent OEM maps differ from oracle")
        emit(f"cp{ccsid}-decode.bin", decode, oem_source, array=True)
        emit(f"cp{ccsid}-encode.bin", encode, oem_source)
    if fixture["oem_tables"]["5348"] != fixture["oem_tables"]["1252"]:
        raise ValueError("OEM alias changed")

    diff_source = "packages/ebcdic/src/ccsid300.ts"
    diff_text = read_source(root, diff_source, inputs).decode("utf-8")
    for direction, export in [("decode", "CCSID300_TO_UNICODE"), ("encode", "CCSID300_FROM_UNICODE")]:
        pairs = numeric_array(diff_text, export, pairs=True)
        if pairs != fixture["ccsid300_differences"][direction] or len(dict(pairs)) != len(pairs):
            raise ValueError("CCSID300 numeric difference mismatch")
        emit(f"ccsid300-{direction}-diff.bin", dict(pairs), diff_source)
    emit("ccsid819-decode.bin", decoder819, "oracle fixture text.single_byte.819", array=True)
    emit("ccsid819-encode.bin", reverse_first(decoder819, omit_replacement=True), "oracle fixture text.single_byte.819")
    read_source(root, "tools/gen-tables/ucm/LICENSE", inputs)
    metadata = {
        "schema_version": 1, "source_commit": fixture["source_commit"], "sources": dict(sorted(inputs.items())),
        "generator_sha256": digest(Path(__file__).read_bytes()), "oracle_input": oracle_input,
        "license": {"name": "Unicode License V3", "notice": "licenses/Unicode-3.0.txt",
                    "scope": "Unicode/ICU-derived mapping data; original project OEM and CCSID300 numeric facts retain their source attribution"},
        "ucm": ucm_sources, "assets": dict(sorted(assets.items())),
        "shared_data": {"290_sbcs": "ibm930-sbcs", "1027_sbcs": "ibm939-sbcs", "16684_dbcs": "ibm1399-dbcs", "5348": "cp1252"},
        "rules": {"ucm_decode_flags": [0, 3], "ucm_encode_flags": [0, 1], "ucm_duplicate_priority": "last source entry wins",
                  "oem_and_819_duplicate_priority": "first byte wins", "819_input": "explicit oracle observation only; no inferred Latin1 fallback",
                  "runtime_patches": "930/939 apply decode diff only; 300 applies decode and encode diffs; 1399/16684 remain unpatched"},
    }
    outputs["metadata.json"] = (json.dumps(metadata, ensure_ascii=False, sort_keys=True, indent=2) + "\n").encode("utf-8")
    os.mkdir(output)
    for name, data in sorted(outputs.items()):
        with (output / name).open("xb") as stream:
            stream.write(data)
    sys.stderr.write(f"EBCDIC tables: assets={len(assets)} UCM={len(ucm_sources)} skipped={sum(v['skipped_composite_count'] for v in ucm_sources)}\n")


if __name__ == "__main__":
    try:
        main(sys.argv[1:])
    except Exception:
        sys.stderr.write("EBCDIC table generation failed (check source, oracle provenance and a new output directory outside the original)\n")
        sys.exit(1)
