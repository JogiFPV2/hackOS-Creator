import { useEffect, useState } from 'react';
import { api } from '../../bridge/api';
import { toAppError, type AppError } from '../../bridge/errors';
import type { UsbLiveController, UsbMapInfo } from '../../bridge/types';
import { useT } from '../../i18n';
import {
  CONNECTORS,
  EMPTY_MAPPER,
  PORT_LIMIT,
  connectorOf,
  isKept,
  isProfileOfThisPc,
  keptCount,
  noteConnected,
  portKey,
  setChoice,
  setConnector,
  toSelection,
} from '../../lib/usbMapper';
import { useHardware } from '../../stores/hardware';
import { ErrorPanel } from '../feedback/ErrorPanel';
import { Badge } from '../ui/Badge';
import { Banner } from '../ui/Banner';
import { Button } from '../ui/Button';
import { Select } from '../ui/Field';
import { Modal } from '../ui/Modal';

const POLL_MS = 1000;

/**
 * Live list of this PC's USB ports: the user plugs a device into every socket,
 * the ports that reacted are kept and become a UTBMap.
 */
export function UsbMapper({ open, onClose, onCreate }: {
  open: boolean;
  onClose: () => void;
  onCreate: (map: UsbMapInfo) => void;
}) {
  const t = useT();
  const profile = useHardware((s) => s.profile);
  const [controllers, setControllers] = useState<UsbLiveController[] | null>(null);
  const [state, setState] = useState(EMPTY_MAPPER);
  const [error, setError] = useState<AppError | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!open) return;
    let stopped = false;
    let timer = 0;
    // The next read starts after the last one ended, so slow hubs never pile up.
    const read = async () => {
      try {
        const now = await api.getUsbPorts();
        if (stopped) return;
        setControllers(now);
        setState((s) => noteConnected(s, now));
        setError(null);
      } catch (err) {
        if (!stopped) setError(toAppError(err));
      }
      if (!stopped) timer = window.setTimeout(() => void read(), POLL_MS);
    };
    void read();
    return () => {
      stopped = true;
      window.clearTimeout(timer);
    };
  }, [open]);

  const list = controllers ?? [];
  const foreign = profile !== null && !isProfileOfThisPc(profile);
  const counts = list.map((c) => keptCount(state, c));
  const tooMany = counts.some((n) => n > PORT_LIMIT);
  const total = counts.reduce((sum, n) => sum + n, 0);

  const create = async () => {
    setSaving(true);
    setError(null);
    try {
      onCreate(await api.createUsbMap(toSelection(state, list)));
      onClose();
    } catch (err) {
      setError(toAppError(err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      busy={saving}
      width="max-w-3xl"
      title={t('usbMapper.title')}
      footer={
        <>
          <Button variant="ghost" onClick={onClose} disabled={saving}>{t('common.cancel')}</Button>
          <Button
            variant="primary"
            loading={saving}
            disabled={total === 0 || tooMany || foreign}
            onClick={() => void create()}
          >
            {t('usbMapper.create')}
          </Button>
        </>
      }
    >
      <div className="space-y-4">
        <ol className="list-decimal space-y-1 pl-5 text-sm text-fg-2">
          <li>{t('usbMapper.step1')}</li>
          <li>{t('usbMapper.step2')}</li>
          <li>{t('usbMapper.step3')}</li>
        </ol>
        {error && <ErrorPanel error={error} title={t('usbMapper.failed')} compact />}
        {foreign && <Banner tone="danger" title={t('usbMapper.foreign')}>{t('usbMapper.foreignHint')}</Banner>}
        {controllers?.length === 0 && <Banner tone="warning" title={t('usbMapper.none')} />}
        {controllers === null && !error && <p className="text-sm text-fg-3">{t('usbMapper.reading')}</p>}
        {list.map((controller, i) => (
          <section key={controller.id} aria-label={controller.name} className="rounded-md border border-line">
            <header className="flex items-center justify-between gap-3 border-b border-line px-3.5 py-2.5">
              <h3 className="min-w-0 truncate text-sm font-medium text-fg">{controller.name}</h3>
              <Badge tone={counts[i] > PORT_LIMIT ? 'danger' : 'neutral'} className="shrink-0">
                {t('usbMapper.count', { count: counts[i], limit: PORT_LIMIT })}
              </Badge>
            </header>
            {counts[i] > PORT_LIMIT && (
              <p className="px-3.5 pt-2.5 text-sm text-err-fg">{t('usbMapper.tooMany', { limit: PORT_LIMIT })}</p>
            )}
            {controller.ports.length === 0 && (
              <p className="px-3.5 py-2.5 text-sm text-fg-3">{t('usbMapper.noPorts')}</p>
            )}
            <ul className="divide-y divide-line">
              {controller.ports.map((port) => {
                const key = portKey(controller, port.index);
                const kept = isKept(state, controller, port);
                const name = t('usbMapper.port', { port: port.index });
                return (
                  <li key={port.index} className="flex flex-wrap items-center gap-x-3 gap-y-1.5 px-3.5 py-2">
                    <label className="flex w-44 shrink-0 cursor-pointer items-center gap-2.5 text-sm text-fg">
                      <input
                        type="checkbox"
                        checked={kept}
                        disabled={saving}
                        onChange={(e) => {
                          const keep = e.target.checked;
                          setState((s) => setChoice(s, key, { keep }));
                        }}
                        className="size-3.5 shrink-0 cursor-pointer accent-accent"
                      />
                      {name}
                      <span className="text-fg-3">{port.speedClass === 'usb3' ? 'USB 3' : 'USB 2'}</span>
                    </label>
                    <span className="min-w-0 flex-1 text-sm text-fg-3">
                      {port.connected ? (
                        <Badge tone="success" dot>
                          {port.isHub ? t('usbMapper.hub') : t('usbMapper.connected')}
                          {port.deviceId && <span className="font-mono">{port.deviceId}</span>}
                        </Badge>
                      ) : state.seen[key] ? (
                        t('usbMapper.seen')
                      ) : null}
                      {port.companion !== null && (
                        <span className="ml-2 text-xs">{t('usbMapper.companion', { port: port.companion })}</span>
                      )}
                    </span>
                    <div className="w-52 shrink-0">
                      <Select
                        value={String(connectorOf(state, controller, port))}
                        ariaLabel={t('usbMapper.connectorOf', { port: port.index })}
                        disabled={!kept || saving}
                        options={CONNECTORS.map((c) => ({ value: String(c), label: t(`usbMapper.type.${c}`) }))}
                        onChange={(value) => setState((s) => setConnector(s, controller, port, Number(value)))}
                      />
                    </div>
                  </li>
                );
              })}
            </ul>
          </section>
        ))}
        {list.length > 0 && <p className="text-xs text-fg-3">{t('usbMapper.typeCHint')}</p>}
      </div>
    </Modal>
  );
}
