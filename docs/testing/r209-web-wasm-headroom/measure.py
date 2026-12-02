"""Read-only serializer attribution in an existing macOS Web release archive.

Report the direct-call model for the tracked serializer roots. The gzip
proxy compresses object code, not the linked and optimized Web package.
"""

import bisect
import collections
import gzip
import hashlib
import re
import subprocess
import sys
from pathlib import Path


def leb(data, pos):
    value = shift = 0
    while True:
        byte = data[pos]
        pos += 1
        value |= (byte & 127) << shift
        if byte < 128:
            return value, pos
        shift += 7


def code_section(archive):
    assert archive[:8] == b"!<arch>\n"
    member_at = 8
    while member_at < len(archive):
        size = int(archive[member_at + 48 : member_at + 58])
        start = member_at + 60
        member_at = start + size + size % 2
        member = archive[start : start + size]
        if not member.startswith(b"\0asm\x01\0\0\0"):
            continue
        pos = 8
        while pos < len(member):
            section = member[pos]
            length, start = leb(member, pos + 1)
            pos = start + length
            if section == 10:
                return member[start:pos]
    raise ValueError("no Wasm CODE section in archive")


path = Path(sys.argv[1])
archive = path.read_bytes()
code = code_section(archive)
nm = subprocess.check_output(["xcrun", "llvm-nm", "--defined-only", "--print-size", path], text=True)
relocations = subprocess.check_output(["xcrun", "llvm-objdump", "-r", path], text=True)
assert archive == path.read_bytes(), "the integration archive changed during inspection"
symbols = {}
for row in nm.splitlines():
    if match := re.fullmatch(r"([0-9a-f]+) ([0-9a-f]+) ([tTwW]) (\S+)", row):
        offset, count, visibility, name = match.groups()
        if int(count, 16):
            symbols[name] = (int(offset, 16), int(count, 16), visibility)

entries = sorted((offset, name) for name, (offset, _, _) in symbols.items())
starts = [offset for offset, _ in entries]
calls, incoming = collections.defaultdict(set), collections.defaultdict(set)
section = None
for row in relocations.splitlines():
    if match := re.fullmatch(r"RELOCATION RECORDS FOR \[([^]]+)\]:", row):
        section = match[1]
    match = re.fullmatch(r"([0-9a-f]+) R_WASM_(?:FUNCTION|TABLE)_INDEX_\S+\s+(\S+)\+0", row)
    if not match or match[2] not in symbols:
        continue
    target = match[2]
    if section != "CODE":
        incoming[target].add(f"<{section}>")
        continue
    position = int(match[1], 16)
    index = bisect.bisect_right(starts, position) - 1
    if index >= 0:
        start, caller = entries[index]
        if position < start + symbols[caller][1]:
            calls[caller].add(target)
            incoming[target].add(caller)


def reachable(root):
    seen, queue = {root}, [root]
    while queue:
        new = calls[queue.pop()] - seen
        queue.extend(new)
        seen.update(new)
    return seen


def exclusive(root, node=None, replaced=()):
    pending = reachable(root)
    while True:
        retained = {
            f for f in pending
            if f == root or (
                symbols[f][2] == "t" and not (
                    incoming[f] - pending - (set(replaced) if f == node else set())
                )
            )
        }
        if pending == retained:
            return retained
        pending = retained


def report(label, functions):
    bodies = b"".join(code[start : start + size] for start, size, _ in sorted(symbols[f] for f in functions))
    print(label, len(functions), "functions,", len(bodies), "raw bytes,",
          len(gzip.compress(bodies, compresslevel=6, mtime=0)), "object-code gzip bytes")


print("archive sha256", hashlib.sha256(archive).hexdigest())
sync = next(f for f in symbols if "23serialize_sync_document" in f)
capture = next(f for f in symbols if "BridgeDocumentSnapshot7capture" in f)
node = next(f for f in reachable(capture) if "PenNode$GT$9serialize" in f)
shared_callers = sorted(f for f in incoming[node] if any(label in f for label in (
    "apply_property_action", "web_generator_runner3run", "CkInner7repaint",
)))
assert len(shared_callers) == 3, "unexpected callers; check the baseline revision"
print("direct users of the same uncapped PenNode serializer:", *shared_callers, sep="\n  ")
report("capped serializer root and private descendants:", exclusive(sync))
report("snapshot-only root and private descendants:", exclusive(capture))
report("uncapped branch after changing the three intervening call edges:",
       exclusive(capture, node, shared_callers))
