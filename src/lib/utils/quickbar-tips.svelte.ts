export type PreviewTip = 'edit' | 'join' | 'qr' | 'clean';
type Tip = PreviewTip | 'sequence' | 'favorite' | 'firstUse';

interface TipContext {
  enabled: boolean;
  multiCount: number;
  firstUse: boolean;
  favorite: boolean;
}

export function createQuickbarTips(context: () => TipContext) {
  let preview = $state<PreviewTip | null>(null);
  let active = $state<Tip | null>(null);
  let shown = false;

  const suggested = $derived.by((): Tip | null => {
    const { enabled, multiCount, firstUse, favorite } = context();
    if (!enabled) return null;
    if (multiCount) return multiCount >= 2 ? 'sequence' : null;
    if (firstUse) return 'firstUse';
    if (favorite && !localStorage.getItem('learned-favorite')) return 'favorite';
    return preview;
  });

  $effect(() => {
    const key = suggested;
    if (!key || shown || localStorage.getItem('learned-' + key)) return;
    let hide: ReturnType<typeof setTimeout>;
    const timer = setTimeout(
      () => {
        if (localStorage.getItem('learned-' + key)) return;
        shown = true;
        active = key;
        localStorage.setItem('learned-' + key, '1');
        hide = setTimeout(() => (active = null), 4500);
      },
      key === 'firstUse' ? 100 : 650
    );
    return () => {
      clearTimeout(timer);
      clearTimeout(hide);
      active = null;
    };
  });

  return {
    get active() {
      return active === suggested ? active : null;
    },
    suggestPreview(key: PreviewTip | null) {
      preview = key;
    },
    learn(key: Tip) {
      localStorage.setItem('learned-' + key, '1');
      if (active === key) active = null;
    },
    reset() {
      shown = false;
      active = null;
    },
  };
}
