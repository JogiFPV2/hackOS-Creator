#!/bin/bash
# Runs on macOS: checks the Terminal command the guide gives for a separate
# internal disk. A disk image gets the partitions the Windows app writes (a
# reserved one from Windows, EFI and RECOVERY, the rest unallocated); macOS must add an APFS volume behind
# them and leave both untouched.
set -euo pipefail

work=$(mktemp -d)
disk=
cleanup() {
  [ -z "$disk" ] || hdiutil detach "$disk" -force >/dev/null || true
  rm -rf "$work"
}
trap cleanup EXIT

# macOS refuses to change a partition table with `gpt` (SIP), so the image gets
# its GPT before it is attached: same order and sizes as in the Windows job.
python3 - "$work/disk.img" <<'PY'
import struct, sys, uuid, zlib

SECTOR, SECTORS = 512, 70 * 2**30 // 512
PARTITIONS = [
    ("E3C9E316-0B5C-4DB8-817D-F92DF00215AE", 34, 32734),
    ("C12A7328-F81F-11D2-BA4B-00A0C93EC93B", 32768, 512 * 2048),
    ("EBD0A0A2-B9E5-4433-87C0-68B6B72699C7", 32768 + 512 * 2048, 10240 * 2048),
]
entries = b"".join(
    uuid.UUID(kind).bytes_le + uuid.uuid4().bytes_le + struct.pack("<QQQ", start, start + size - 1, 0) + bytes(72)
    for kind, start, size in PARTITIONS
).ljust(128 * 128, b"\0")
disk_id = uuid.uuid4().bytes_le


def header(here, other, table):
    def pack(crc):
        return struct.pack(
            "<8sIIIIQQQQ16sQIII", b"EFI PART", 0x10000, 92, crc, 0, here, other, 34, SECTORS - 34,
            disk_id, table, 128, 128, zlib.crc32(entries),
        )
    return pack(zlib.crc32(pack(0))).ljust(SECTOR, b"\0")


mbr = bytes(446) + struct.pack("<B3sB3sII", 0, b"\0\2\0", 0xEE, b"\xff" * 3, 1, SECTORS - 1) + bytes(48) + b"\x55\xaa"
with open(sys.argv[1], "wb") as image:
    image.truncate(SECTORS * SECTOR)
    image.write(mbr + header(1, SECTORS - 1, 2) + entries)
    image.seek((SECTORS - 33) * SECTOR)
    image.write(entries + header(SECTORS - 1, 1, SECTORS - 33))
PY
disk=$(hdiutil attach -nomount -imagekey diskimage-class=CRawDiskImage "$work/disk.img" | awk 'NR==1 {print $1}')
name=${disk#/dev/}
sleep 2
sudo newfs_msdos -F 32 -v OPENCORE "/dev/r${name}s2"
sudo newfs_msdos -F 32 -v RECOVERY "/dev/r${name}s3"
diskutil list "$disk"

sudo diskutil addPartition "${name}s3" APFS macOS 0
diskutil list "$disk"

test "$(diskutil info -plist "${name}s2" | plutil -extract TotalSize raw -)" = 536870912
test "$(diskutil info -plist "${name}s3" | plutil -extract TotalSize raw -)" = 10737418240
free=$(diskutil info -plist /Volumes/macOS | plutil -extract APFSContainerSize raw -)
[ "$free" -gt 60000000000 ]
diskutil info "${name}s3" | grep -q RECOVERY
echo "macOS created an APFS volume behind the EFI and RECOVERY partitions."
