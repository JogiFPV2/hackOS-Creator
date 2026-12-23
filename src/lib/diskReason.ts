import type { MessageKey, Translate } from '../i18n';

/** Reasons written by `safety/disks/windows.rs` and `platform/windows/disk.rs`. */
const REASONS: [RegExp, MessageKey][] = [
  [/Some partitions of this disk could not be read/, 'disk.reason.unread'],
  [/Contains a BitLocker-encrypted volume \((\w):\); decrypt or format it in Windows first/, 'disk.reason.bitlocker'],
  [/The disk is write-protected/, 'disk.reason.readOnly'],
  [/The disk controller is in RAID\/RST mode, which macOS does not support; switch it to AHCI in the BIOS/, 'disk.reason.raid'],
  [/The disk is offline in Windows, so its contents cannot be checked/, 'disk.reason.offline'],
  [/The partition table of this disk is not recognised/, 'disk.reason.table'],
  [/Partition (\d+) belongs to another system or starts one \([^)]*\)/, 'disk.reason.otherSystem'],
  [/Windows cannot read partition (\d+); it may belong to Linux or macOS/, 'disk.reason.unknown'],
  [/Partition (\d+) has no drive letter, so its contents cannot be checked/, 'disk.reason.noLetter'],
  [/Partition (\d+) holds files of an operating system/, 'disk.reason.systemFiles'],
  [/The disk has data but no partition table Windows knows; it may belong to another system/, 'disk.reason.noTable'],
];

/** The backend's block reasons in the user's language; anything unknown stays as it is. */
export function blockReason(t: Translate, reason: string): string {
  let rest = reason;
  const found: string[] = [];
  for (const [pattern, key] of REASONS) {
    for (let match = pattern.exec(rest); match; match = pattern.exec(rest)) {
      found.push(t(key, { name: match[1] ?? '' }));
      rest = rest.slice(0, match.index) + rest.slice(match.index + match[0].length);
    }
  }
  const unknown = rest.split(';').map((part) => part.trim()).filter(Boolean);
  return [...found, ...unknown].join(' ');
}
