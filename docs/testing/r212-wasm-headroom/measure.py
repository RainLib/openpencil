"""Attribute the R212 tables and model their replacement without a build.

The replacement bytes are only a gzip proxy. They are not an executable Wasm
file and this script does not write to, link, or optimize any input.
"""

import argparse
import gzip
import hashlib
import re
import struct
import subprocess
from pathlib import Path


WASM = b"\0asm\1\0\0\0"
HANGUL_START = 0xAC00
HANGUL_END = 0xD7A4


def gz(data):
    return len(gzip.compress(data, compresslevel=6, mtime=0))


def leb(data, pos, signed=False):
    value = shift = 0
    while True:
        byte = data[pos]
        pos += 1
        value |= (byte & 127) << shift
        shift += 7
        if byte < 128:
            if signed and byte & 64:
                value -= 1 << shift
            return value, pos


def object_section(archive, section_id):
    assert archive[:8] == b"!<arch>\n"
    pos = 8
    while pos < len(archive):
        size = int(archive[pos + 48 : pos + 58])
        member = archive[pos + 60 : pos + 60 + size]
        pos += 60 + size + size % 2
        if member.startswith(WASM):
            data, start = section(member, section_id)
            if data is not None:
                return member[start : start + data]
    raise ValueError(f"no section {section_id} in archive objects")


def section(wasm, section_id):
    assert wasm.startswith(WASM)
    pos = 8
    while pos < len(wasm):
        ident = wasm[pos]
        size, start = leb(wasm, pos + 1)
        if ident == section_id:
            return size, start
        pos = start + size
    return None, None


def report_host_code(path):
    archive = path.read_bytes()
    print("host archive sha256", hashlib.sha256(archive).hexdigest())
    code = object_section(archive, 10)
    names = subprocess.check_output(
        ["xcrun", "llvm-nm", "--defined-only", "--print-size", "--demangle", path],
        text=True,
    )
    for name, pattern in (
        ("VS Code bridge's document parser", r"document_json::parse_document_json"),
        ("settings theme's typed map visitor", r"SettingsPayload.*Visitor.*::visit_map"),
    ):
        for line in names.splitlines():
            match = re.fullmatch(r"([0-9a-f]+) ([0-9a-f]+) [tT] (.+)", line)
            if match is None or not re.search(pattern, match[3]):
                continue
            offset, size = [int(number, 16) for number in match.groups()[:2]]
            print(f"{name}: {size} code bytes, {gz(code[offset : offset + size])} gzip proxy")
    assert archive == path.read_bytes(), "host archive changed while being inspected"


def active_ranges(wasm, start, length):
    """Yield active section data as (memory address, file offset, length)."""
    end = start + length
    count, pos = leb(wasm, start)
    for _ in range(count):
        flag, pos = leb(wasm, pos)
        if flag == 2:
            memory, pos = leb(wasm, pos)
            assert memory == 0, "expected the editor's single memory"
        assert flag in (0, 2) and wasm[pos] == 0x41, "expected i32.const data offsets"
        address, pos = leb(wasm, pos + 1, signed=True)
        assert wasm[pos] == 0x0B, "expected end of data offset expression"
        size, offset = leb(wasm, pos + 1)
        pos = offset + size
        yield address, offset, size
    assert pos == end


def baseline_fragments(wasm, pointers, pool):
    """Locate contiguous old tables in memory, including zero gaps on disk."""
    size, start = section(wasm, 11)
    segments = list(active_ranges(wasm, start, size))
    anchor = []
    for address, offset, size in segments:
        i = wasm.find(pool, offset, offset + size)
        if i >= 0:
            anchor.append(address + i - offset)
    assert len(anchor) == 1, "cannot locate the old text pool uniquely"
    begin, end = anchor[0] - len(pointers), anchor[0] + len(pool)
    restored = bytearray(end - begin)
    ranges = []
    for address, offset, size in segments:
        left, right = max(address, begin), min(address + size, end)
        if left < right:
            file_offset = offset + left - address
            restored[left - begin : right - begin] = wasm[file_offset : file_offset + right - left]
            ranges.append((file_offset, right - left))
    assert restored == pointers + pool, "reconstructed tables differ from locked upstream"
    return sorted(ranges)


def source_mappings(pointers, pool):
    for low, high, length in zip(pointers[::3], pointers[1::3], pointers[2::3]):
        offset = low | high << 8
        if length <= 2:
            yield bytes((low, high))[:length]
        else:
            yield pool[offset : offset + length] if offset + length <= len(pool) else None


def scalar_values():
    return (n for n in range(0x110000) if not 0xD800 <= n < 0xE000)


def index_row(scalar):
    if scalar < HANGUL_START:
        return scalar
    assert scalar >= HANGUL_END
    return scalar - (HANGUL_END - HANGUL_START)


def planes(offsets):
    packed = b"".join(struct.pack("<H", offset) for offset in offsets)
    return packed[::2] + packed[1::2]


def packed_tables(original):
    rows, words, ids = [], [], {}
    ends = [0]
    for n in scalar_values():
        if HANGUL_START <= n < HANGUL_END or n >= len(original):
            continue
        word = original[n]
        if word is None:
            continue
        assert word.isascii()
        if word not in ids:
            words.append(word)
            ids[word] = len(words)
            ends.append(ends[-1] + len(word))
        row = index_row(n)
        rows.extend([0] * (row + 1 - len(rows)))
        rows[row] = ids[word]
    return struct.pack("<IH", len(rows), len(ends)) + planes(rows) + planes(ends), b"".join(words)


def check_parity(index, pool, original):
    rows, ends = struct.unpack_from("<IH", index)
    assert len(index) == 6 + 2 * rows + 2 * ends
    boundaries = 6 + 2 * rows

    def read(base, width, i):
        return index[base + i] | index[base + width + i] << 8

    def look(scalar):
        row = index_row(scalar)
        if row < rows and (ident := read(6, rows, row)):
            return pool[read(boundaries, ends, ident - 1) : read(boundaries, ends, ident)]
        return None

    for n in scalar_values():
        if HANGUL_START <= n < HANGUL_END:
            lead, rest = divmod(n - HANGUL_START, 21 * 28)
            medial, tail = divmod(rest, 28)
            decoded = look(0x1100 + lead) + look(0x1161 + medial)
            if tail:
                decoded += look(0x11A7 + tail)
        else:
            decoded = look(n)
        expected = original[n] if n < len(original) else None
        assert decoded == expected, f"transliteration differs at U+{n:04X}"
    print(f"all 1,112,064 scalars match, including {HANGUL_END - HANGUL_START} Hangul syllables")


def replaced_gzip(wasm, ranges, index, pool):
    # Keep every surrounding byte and insert the new table once where the
    # first attributed old fragment was stored. This is not a valid rebuild.
    pos, data = 0, bytearray()
    for i, (offset, length) in enumerate(ranges):
        assert offset >= pos
        data += wasm[pos:offset]
        if i == 0:
            data += index + pool
        pos = offset + length
    return gz(data + wasm[pos:])


def main():
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("host_archive", type=Path)
    args.add_argument("deunicode_archive", type=Path)
    args.add_argument("baseline_wasm", type=Path, help="already optimized R209 Wasm")
    args.add_argument("deunicode_source", type=Path, help="locked deunicode-1.6.2 crate root")
    args.add_argument("--generated-dir", type=Path, help="also compare Cargo's generated tables")
    args = args.parse_args()

    report_host_code(args.host_archive)
    pointers = (args.deunicode_source / "src/pointers.bin").read_bytes()
    pool = (args.deunicode_source / "src/mapping.txt").read_bytes()
    archive = args.deunicode_archive.read_bytes()
    data = object_section(archive, 11)
    assert data.count(pointers) == 1 and data.count(pool) == 1
    print("deunicode archive sha256", hashlib.sha256(archive).hexdigest())
    print(f"object: {len(pointers)} pointer bytes + {len(pool)} text bytes, {gz(pointers + pool)} gzip")

    wasm = args.baseline_wasm.read_bytes()
    print("optimized baseline sha256", hashlib.sha256(wasm).hexdigest())
    fragments = baseline_fragments(wasm, pointers, pool)
    print(f"optimized data: {sum(size for _, size in fragments)} bytes in {len(fragments)} fragments")

    original = list(source_mappings(pointers, pool))
    index, text = packed_tables(original)
    check_parity(index, text, original)
    print(f"model: {len(index)} index bytes + {len(text)} text bytes, {gz(index + text)} gzip")
    before, after = gz(wasm), replaced_gzip(wasm, fragments, index, text)
    print(f"whole-file gzip PROXY (not linked): {before} -> {after}, delta -{before - after} bytes")
    if args.generated_dir:
        assert index == (args.generated_dir / "action-slug-index.bin").read_bytes()
        assert text == (args.generated_dir / "action-slug-pool.txt").read_bytes()
        print("Cargo-generated tables match the independent model byte for byte")


if __name__ == "__main__":
    main()
