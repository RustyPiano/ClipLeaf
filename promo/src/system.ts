export const SYSTEM_BASE = '/promo/out/system';

export const SYMBOLS = [
  'apple.logo',
  'battery.100percent',
  'wifi',
  'magnifyingglass',
  'switch.2',
  'sidebar.left',
  'chevron.down',
  'chevron.left',
  'chevron.right',
  'arrow.clockwise',
  'square.and.arrow.up',
  'plus',
  'square.on.square',
  'info.circle',
  'minus.magnifyingglass',
  'plus.magnifyingglass',
  'highlighter',
  'pencil.tip.crop.circle',
  'bold',
  'italic',
  'underline',
  'text.alignleft',
  'text.aligncenter',
  'text.alignright',
  'text.justify',
  'list.bullet',
  'doc.text',
];

interface SystemManifest {
  symbols: Record<string, { width: number; height: number }>;
  cursors: Record<string, { width: number; height: number; hotX: number; hotY: number }>;
  colors: Record<string, string>;
}

export const system: { manifest: SystemManifest } = {
  manifest: { symbols: {}, cursors: {}, colors: {} },
};

export async function loadSystem(): Promise<void> {
  const response = await fetch(`${SYSTEM_BASE}/manifest.json`);
  if (!response.ok) throw new Error('Run bun run promo:render once to extract system assets');
  system.manifest = await response.json();
}

export function iconUrl(app: string): string {
  return `${SYSTEM_BASE}/icons/${app}.png`;
}
