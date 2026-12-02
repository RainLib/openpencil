"""Verify the selected Pen renderer member without executing or exporting it."""

import hashlib
import json
from pathlib import Path
import plistlib
import struct
import sys


APP = Path(sys.argv[1]) if len(sys.argv) > 1 else Path("/Applications/Pen.app")
MEMBER = "out/editor/assets/index.js"
ASAR_SHA256 = "bd2358de18503aeced02246c3e586f4162c692de0861938ee923748c4d14189f"
MEMBER_SHA256 = "78a6db99580bad6c2eade66b92ec2911e68854747ad347c521a866a843bcb0c6"

with (APP / "Contents/Info.plist").open("rb") as plist:
    version = plistlib.load(plist)["CFBundleShortVersionString"]
assert version == "1.2.27", version

with (APP / "Contents/Resources/app.asar").open("rb") as archive:
    digest = hashlib.sha256()
    for chunk in iter(lambda: archive.read(1024 * 1024), b""):
        digest.update(chunk)
    assert digest.hexdigest() == ASAR_SHA256, "whole archive differs"
    archive.seek(0)
    outer, span, _, json_size = struct.unpack("<4I", archive.read(16))
    assert outer == 4 and json_size <= span - 8
    entry = json.loads(archive.read(json_size))
    for component in MEMBER.split("/"):
        entry = entry["files"][component]
    assert not entry.get("unpacked") and entry["size"] == 11_177_087
    offset = 8 + span + int(entry["offset"])
    assert offset == 12_689_055
    archive.seek(offset)
    member = archive.read(entry["size"])

integrity = entry["integrity"]
assert len(member) == entry["size"] and integrity["algorithm"] == "SHA256"
assert hashlib.sha256(member).hexdigest() == integrity["hash"] == MEMBER_SHA256
block_size = integrity["blockSize"]
assert [
    hashlib.sha256(member[i : i + block_size]).hexdigest()
    for i in range(0, len(member), block_size)
] == integrity["blocks"]

# These ranges and anchors select the command and Settings controls only.
# Output names, not the proprietary renderer bytes.
regions = {
    "account settings and activation dispatch": (
        10_476_902, 10_477_053, ["refreshBilling", "openSettings", "showActivation"]
    ),
    "native Share capability and command dispatch": (
        10_478_495, 10_479_415, ["isReadonly", "Lr.Share", "onPresent", "onToggleBrowserView"]
    ),
    "browser review command split": (
        10_890_735, 10_891_328, ["titlebar.downloadFile", "QTt"]
    ),
    "browser token and per-link capability projection": (
        10_923_388, 10_924_570,
        ["scenegraph.isReadonly", "shareCapabilities?.download",
         "shareCapabilities?.comment", "enableOwner"]
    ),
    "appearance and language preferences": (
        11_072_979, 11_074_686,
        ["settings.general.appearance", "aria-pressed", "settings.general.languageSystem"]
    ),
    "native command sizes, account summary and compact break": (
        11_169_537, 11_170_836,
        ["min-w-7", "max-[700px]/titlebar", "account.initial", "account.planName"]
    ),
    "native sign-in, Share branch and trailing tools": (
        11_172_736, 11_173_914,
        ["isSignedIn", "Ux.Hidden", "Lr.Goodies", "Lr.Settings", "Lr.Present", "Lr.BrowserView"]
    ),
}
for name, (start, end, anchors) in regions.items():
    region = member[start:end]
    assert all(anchor.encode() in region for anchor in anchors), name

print(json.dumps({
    "version": version, "archiveSha256": ASAR_SHA256, "member": MEMBER,
    "memberOffsetInArchive": offset, "memberBytes": len(member),
    "memberSha256": MEMBER_SHA256, "matchingIntegrityBlocks": len(integrity["blocks"]),
    "verifiedMemberRanges": {k: v[:2] for k, v in regions.items()},
}, indent=2))
