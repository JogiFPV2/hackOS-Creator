import type { InstallTarget } from '../../bridge/types';
import { useT, type MessageKey } from '../../i18n';
import { useDeploy } from '../../stores/deploy';
import { Section } from '../ui/Section';

const PLACES: { value: InstallTarget; title: MessageKey; hint: MessageKey }[] = [
  { value: 'usb', title: 'place.usb', hint: 'place.usbHint' },
  { value: 'internal_disk', title: 'place.internal', hint: 'place.internalHint' },
];

/** USB drive, or a separate internal disk that starts the installation itself. */
export function PlacePanel({ disabled }: { disabled: boolean }) {
  const t = useT();
  const place = useDeploy((s) => s.place);
  const setPlace = useDeploy((s) => s.setPlace);
  return (
    <Section title={t('place.title')}>
      <div role="radiogroup" aria-label={t('place.title')} className="grid gap-2 sm:grid-cols-2">
        {PLACES.map(({ value, title, hint }) => (
          <button
            key={value}
            type="button"
            role="radio"
            aria-checked={place === value}
            disabled={disabled}
            onClick={() => setPlace(value)}
            className={`rounded-md border px-3.5 py-2.5 text-left transition-colors disabled:cursor-not-allowed disabled:opacity-60 ${
              place === value ? 'border-accent bg-accent-soft' : 'border-line hover:bg-panel-2'
            }`}
          >
            <span className="block text-base font-medium text-fg">{t(title)}</span>
            <span className="mt-0.5 block text-sm text-fg-3">{t(hint)}</span>
          </button>
        ))}
      </div>
    </Section>
  );
}
