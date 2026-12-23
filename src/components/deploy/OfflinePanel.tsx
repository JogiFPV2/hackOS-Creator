import { Download } from 'lucide-react';
import type { MacOsVersion } from '../../bridge/types';
import { useT } from '../../i18n';
import { formatBytes } from '../../lib/format';
import { macosLabel } from '../../lib/macos';
import { toNum } from '../../lib/num';
import { useDeploy } from '../../stores/deploy';
import { useInstaller } from '../../stores/installer';
import { TASK_KINDS, useTasks } from '../../stores/tasks';
import { ErrorPanel } from '../feedback/ErrorPanel';
import { Badge } from '../ui/Badge';
import { Button } from '../ui/Button';
import { Toggle } from '../ui/Field';
import { Section } from '../ui/Section';
import { DownloadProgress } from './DownloadProgress';

/** The full installer on a second volume, for installing without internet. */
export function OfflinePanel({ target, disabled }: { target: MacOsVersion; disabled: boolean }) {
  const t = useT();
  const offline = useDeploy((s) => s.offline);
  const setOffline = useDeploy((s) => s.setOffline);
  const internal = useDeploy((s) => s.place === 'internal_disk');
  const s = useInstaller();
  const info = s.infoFor === target ? s.info : null;
  const downloading = s.downloading === target;
  const task = useTasks((state) => state.running(TASK_KINDS.installer));
  const partial = info && !info.available ? toNum(info.sizeBytes) : null;

  if (s.infoError) return <ErrorPanel error={s.infoError} title={t('offline.infoFailed')} compact />;
  if (!info?.supported) return null;

  return (
    <Section title={t('offline.title')} description={t(internal ? 'offline.hintInternal' : 'offline.hint')}>
      <div className="space-y-3">
        <Toggle
          checked={offline}
          onChange={setOffline}
          label={t('offline.include', { version: macosLabel(target) })}
          description={t(internal ? 'offline.includeHintInternal' : 'offline.includeHint')}
          disabled={disabled || downloading}
        />
        {offline &&
          (downloading ? (
            <DownloadProgress
              progress={s.progress}
              taskId={s.taskId ?? task?.taskId ?? null}
              label={t('offline.downloading')}
              onCancel={() => void s.cancel()}
            />
          ) : info.available ? (
            <div className="flex items-center gap-2">
              <Badge tone="success" dot>
                {t('recovery.ready')}
              </Badge>
              <span className="text-sm text-fg-3">
                macOS {info.productVersion} ({info.build}) · {formatBytes(toNum(info.sizeBytes))}
              </span>
            </div>
          ) : (
            <div className="flex items-center gap-3">
              <Button variant="primary" icon={<Download />} onClick={() => void s.download(target)} disabled={disabled}>
                {partial ? t('offline.resume') : t('offline.download')}
              </Button>
              <span className="text-sm text-fg-3">
                {partial ? t('offline.partial', { size: formatBytes(partial) }) : t('offline.size')}
              </span>
            </div>
          ))}
        {s.error && s.errorFor === target && !downloading && <ErrorPanel error={s.error} title={t('offline.failed')} compact />}
      </div>
    </Section>
  );
}
