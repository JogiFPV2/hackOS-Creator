#!/bin/bash
# Runs on macOS: checks the Terminal command the guide gives for a separate
# internal disk. A disk image gets the partitions the Windows app writes (EFI
# and RECOVERY, the rest unallocated); macOS must add an APFS volume behind
# them and leave both untouched.
set -euo pipefail

work=$(mktemp -d)
disk=
cleanup() {
  [ -z "$disk" ] || hdiutil detach "$disk" -force >/dev/null || true
  rm -rf "$work"
}
trap cleanup EXIT

hdiutil create -size 70g -type SPARSE -layout NONE "$work/disk" >/dev/null
disk=$(hdiutil attach -nomount "$work/disk.sparseimage" | awk 'NR==1 {print $1}')
name=${disk#/dev/}
sudo gpt create "$disk"
sudo gpt add -b 2048 -s 1048576 -t C12A7328-F81F-11D2-BA4B-00A0C93EC93B "$disk"
sudo gpt add -b 1050624 -s 20971520 -t EBD0A0A2-B9E5-4433-87C0-68B6B72699C7 "$disk"
sleep 2
sudo newfs_msdos -F 32 -v OPENCORE "/dev/r${name}s1"
sudo newfs_msdos -F 32 -v RECOVERY "/dev/r${name}s2"
diskutil list "$disk"

sudo diskutil addPartition "${name}s2" APFS macOS 0
diskutil list "$disk"

test "$(diskutil info -plist "${name}s1" | plutil -extract TotalSize raw -)" = 536870912
test "$(diskutil info -plist "${name}s2" | plutil -extract TotalSize raw -)" = 10737418240
free=$(diskutil info -plist /Volumes/macOS | plutil -extract APFSContainerSize raw -)
[ "$free" -gt 60000000000 ]
diskutil info "${name}s2" | grep -q RECOVERY
echo "macOS created an APFS volume behind the EFI and RECOVERY partitions."
