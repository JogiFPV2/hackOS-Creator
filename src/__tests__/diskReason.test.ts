import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { blockReason } from '../lib/diskReason';
import type { Translate } from '../i18n';

const t = ((key: string, params?: Record<string, string>) => `${key}(${params?.name ?? ''})`) as unknown as Translate;

describe('block reasons', () => {
  it('translates joined reasons and keeps unknown ones', () => {
    expect(
      blockReason(t, 'Windows cannot read partition 2; it may belong to Linux or macOS; Partition 4 belongs to another system or starts one (Linux, macOS, recovery or EFI); Something new'),
    ).toBe('disk.reason.otherSystem(4) disk.reason.unknown(2) Something new');
    expect(blockReason(t, 'Contains a BitLocker-encrypted volume (F:); decrypt or format it in Windows first')).toBe('disk.reason.bitlocker(F)');
  });

  it('knows every reason the backend writes', () => {
    const sources = ['src-tauri/src/safety/disks/windows.rs', 'src-tauri/src/platform/windows/disk.rs']
      .map((file) => readFileSync(file, 'utf8').split('#[cfg(test)]')[0])
      .join('\n');
    const reasons = [...sources.matchAll(/(?:verdict\.block\((?:format!\()?|Some\()"([^"]{20,})"/g)].map((m) =>
      m[1].replace('{number}', '3').replace('{letter}', 'F'),
    );
    expect(reasons.length).toBeGreaterThanOrEqual(11);
    for (const reason of reasons) expect(blockReason(t, reason)).toMatch(/^disk\.reason\.\w+\(\w?\)$/);
  });
});
