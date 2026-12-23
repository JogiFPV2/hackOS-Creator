import { useId } from 'react';

/** The hackOS Creator mark: an "h" that lands in a drive tray. Keep in step with `assets/icon.svg`. */
export default function Logo({ size = 32, className = '' }: { size?: number; className?: string }) {
  const fill = `hc-mark-${useId().replace(/:/g, '')}`;
  return (
    <svg width={size} height={size} viewBox="0 0 100 100" fill="none" className={className} aria-hidden>
      <defs>
        <linearGradient id={fill} x1="24" y1="12" x2="76" y2="72" gradientUnits="userSpaceOnUse">
          <stop stopColor="#5eead4" />
          <stop offset="1" stopColor="#0891b2" />
        </linearGradient>
      </defs>
      <path
        d="M33 16V64M33 46C33 36 40 31 50 31C60 31 67 36 67 46V64"
        stroke={`url(#${fill})`}
        strokeWidth="12"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <path d="M12 66V78C12 82.4 15.6 86 20 86H80C84.4 86 88 82.4 88 78V66" stroke="currentColor" strokeWidth="7" strokeLinecap="round" />
    </svg>
  );
}
