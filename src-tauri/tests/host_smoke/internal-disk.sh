#!/bin/bash
# Runs on macOS: checks the Terminal command the guide gives for a separate
# internal disk. A disk image gets the partitions the Windows app writes (a
# reserved one from Windows, EFI, RECOVERY and HACKOS, the rest unallocated);
# macOS must add an APFS volume behind them and leave them untouched.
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

SECTOR, SECTORS = 512, 90 * 2**30 // 512
PARTITIONS = [
    ("E3C9E316-0B5C-4DB8-817D-F92DF00215AE", 34, 32734),
    ("C12A7328-F81F-11D2-BA4B-00A0C93EC93B", 32768, 512 * 2048),
    ("EBD0A0A2-B9E5-4433-87C0-68B6B72699C7", 32768 + 512 * 2048, 10240 * 2048),
    ("EBD0A0A2-B9E5-4433-87C0-68B6B72699C7", 32768 + 10752 * 2048, 20480 * 2048),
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
attach() {
  disk=$(hdiutil attach -nomount -imagekey diskimage-class=CRawDiskImage "$work/disk.img" | awk 'NR==1 {print $1}')
  name=${disk#/dev/}
  sleep 2
}
attach
sudo newfs_msdos -F 32 -v OPENCORE "/dev/r${name}s2"
sudo newfs_msdos -F 32 -v RECOVERY "/dev/r${name}s3"
sudo newfs_exfat -v HACKOS "/dev/r${name}s4"
# Attach again: macOS reads the volume names when a disk appears.
hdiutil detach "$disk" -force
attach
diskutil list "$disk" | tee "$work/before"
grep RECOVERY "$work/before" | grep -q "${name}s3"
grep HACKOS "$work/before" | grep -q "${name}s4"

sudo diskutil addPartition "${name}s4" APFS macOS 0
diskutil list "$disk"

value() {
  diskutil info -plist "$1" > "$work/info.plist"
  plutil -extract "$2" raw -o - "$work/info.plist"
}
set -x
[ "$(value "${name}s2" TotalSize)" = 536870912 ]
[ "$(value "${name}s3" TotalSize)" = 10737418240 ]
[ "$(value "${name}s3" VolumeName)" = RECOVERY ]
[ "$(value /Volumes/macOS FilesystemType)" = apfs ]
[ "$(value "${name}s4" TotalSize)" = 21474836480 ]
[ "$(value "${name}s4" VolumeName)" = HACKOS ]
[ "$(value "${name}s5" TotalSize)" -gt 60000000000 ]
# The mount from the guide, for a Recovery that does not mount ExFAT itself.
diskutil unmount "${name}s4" || true
sudo mkdir -p /Volumes/HACKOS
sudo mount_exfat "/dev/${name}s4" /Volumes/HACKOS
mount | grep -q "on /Volumes/HACKOS (exfat"
sudo umount /Volumes/HACKOS
set +x
echo "macOS created an APFS volume behind the EFI, RECOVERY and HACKOS partitions."
