import { Download } from 'lucide-react';
import type { MacOsVersion } from '../../bridge/types';
import { useT } from '../../i18n';
import { formatBytes } from '../../lib/format';
import { macosLabel } from '../../lib/macos';
import { toNum } from '../../lib/num';
import { useDeploy } from '../../stores/deploy';
import { TASK_KINDS, useTasks } from '../../stores/tasks';
import { ErrorPanel } from '../feedback/ErrorPanel';
import { Badge } from '../ui/Badge';
import { Button } from '../ui/Button';
import { Toggle } from '../ui/Field';
import { Section } from '../ui/Section';
import { DownloadProgress } from './DownloadProgress';

/** Recovery image for the same macOS the EFI was built for. */
export function RecoveryPanel({ target, disabled }: { target: MacOsVersion; disabled: boolean }) {
  const t = useT();
  const d = useDeploy();
  const info = d.recoveryInfoFor === target ? d.recoveryInfo : null;
  const ready = info?.available === true && info.verified && info.version === target;
  const progress = d.recoveryProgress;
  const downloading = d.recoveryDownloading && d.recoveryFor === target;
  const task = useTasks((s) => s.running(TASK_KINDS.recovery));
  const taskId = d.recoveryTaskId ?? task?.taskId ?? null;

  return (
    <Section title={t('recovery.title', { version: macosLabel(target) })} description={t(d.place === 'usb' ? 'recovery.hint' : 'recovery.hintInternal')}>
      <div className="space-y-3">
        {d.place === 'usb' && <Toggle
          checked={d.includeRecovery}
          onChange={d.setIncludeRecovery}
          label={t('recovery.include')}
          description={d.includeRecovery ? t('recovery.includeHint') : t('recovery.efiOnlyHint')}
          disabled={disabled || downloading}
        />}

        {d.includeRecovery && (
          <>
            {downloading ? (
              <DownloadProgress
                progress={progress}
                taskId={taskId}
                label={t('recovery.downloading')}
                onCancel={() => void d.cancelRecovery()}
              />
            ) : ready ? (
              <div className="flex items-center gap-2">
                <Badge tone="success" dot>
                  {t('recovery.ready')}
                </Badge>
                <span className="text-sm text-fg-3">{formatBytes(toNum(info?.sizeBytes))}</span>
              </div>
            ) : (
              <div className="flex items-center gap-3">
                <Button variant="primary" icon={<Download />} onClick={() => void d.downloadRecovery(target)} disabled={disabled}>
                  {info?.available && !info.verified ? t('recovery.redownload') : t('recovery.download')}
                </Button>
                <span className="text-sm text-fg-3">{t('recovery.size')}</span>
              </div>
            )}
            {d.recoveryError && d.recoveryFor === target && !downloading && (
              <ErrorPanel error={d.recoveryError} title={t('recovery.failed')} compact />
            )}
            {d.recoveryInfoError && <ErrorPanel error={d.recoveryInfoError} title={t('recovery.infoFailed')} compact />}
          </>
        )}
      </div>
    </Section>
  );
}
