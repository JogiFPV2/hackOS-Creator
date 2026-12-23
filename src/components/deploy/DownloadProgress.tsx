import type { RecoveryProgress } from '../../bridge/types';
import { useT } from '../../i18n';
import { formatBytes, formatPercent } from '../../lib/format';
import { recoveryPhaseLabel } from '../../lib/labels';
import { toNum } from '../../lib/num';
import { useTasks } from '../../stores/tasks';
import { Button } from '../ui/Button';
import { Progress } from '../ui/Progress';

/** Phase, bytes and a cancel button of a running download from Apple. */
export function DownloadProgress({
  progress,
  taskId,
  label,
  onCancel,
}: {
  progress: RecoveryProgress | null;
  taskId: string | null;
  label: string;
  onCancel: () => void;
}) {
  const t = useT();
  const cancelState = useTasks((s) => (taskId ? s.cancels[taskId] : undefined));
  const percent = progress ? formatPercent(progress.progress) : null;
  return (
    <div className="space-y-1.5">
      <div className="flex items-center justify-between text-sm">
        <span className="text-fg-2">{t(recoveryPhaseLabel(progress?.phase))}</span>
        <span className="tabular-nums text-fg-3">
          {progress
            ? `${formatBytes(toNum(progress.downloaded))} / ${progress.total !== null ? formatBytes(toNum(progress.total)) : '?'}`
            : ''}
          {percent ? ` · ${percent}` : ''}
        </span>
      </div>
      <Progress value={progress?.progress ?? null} label={label} />
      <div className="flex justify-end">
        <Button size="sm" variant="ghost" onClick={onCancel} disabled={taskId === null || cancelState !== undefined}>
          {cancelState === 'requested' ? t('task.cancelling') : t('common.cancel')}
        </Button>
      </div>
    </div>
  );
}
