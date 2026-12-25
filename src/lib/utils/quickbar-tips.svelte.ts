export type PreviewTip = 'edit' | 'join' | 'clean';
export type Tip = PreviewTip | 'sequence' | 'favorite' | 'firstUse' | 'menu' | 'drag' | 'reorder';

interface TipContext {
  enabled: boolean;
  newFavorite: boolean;
  drag: boolean;
  menu: boolean;
  reorder: boolean;
  multiCount: number;
  firstUse: boolean;
  favorite: boolean;
}

const MAX_VIEWS = 3;

function views(key: Tip) {
  return Number(localStorage.getItem('learned-' + key));
}

export function finishTip(key: Tip) {
  localStorage.setItem('learned-' + key, String(MAX_VIEWS));
}

export function createQuickbarTips(context: () => TipContext) {
  let preview = $state<PreviewTip | null>(null);
  let active = $state<Tip | null>(null);
  let shown = false;
  let wasCreating = false;
  const creating = $derived(context().newFavorite);

  const suggested = $derived.by((): Tip | null => {
    const { enabled, multiCount, firstUse, favorite, drag, menu, reorder } = context();
    if (!enabled) return null;
    if (multiCount) return multiCount >= 2 ? 'sequence' : null;
    if (firstUse && views('firstUse') < MAX_VIEWS) return 'firstUse';
    if (preview && views(preview) < MAX_VIEWS) return preview;
    if (drag && views('drag') < MAX_VIEWS) return 'drag';
    if (reorder && views('reorder') < MAX_VIEWS) return 'reorder';
    if (favorite && views('favorite') < MAX_VIEWS) return 'favorite';
    if (menu && views('firstUse') >= MAX_VIEWS && views('menu') < MAX_VIEWS) return 'menu';
    return null;
  });

  $effect(() => {
    const closingForm = wasCreating && !creating;
    wasCreating = creating;
    const key = suggested;
    if (!key || shown || views(key) >= MAX_VIEWS) return;
    let count: ReturnType<typeof setTimeout>;
    let hide: ReturnType<typeof setTimeout>;
    const timer = setTimeout(
      () => {
        if (views(key) >= MAX_VIEWS) return;
        shown = true;
        active = key;
        count = setTimeout(() => {
          if (active === key && views(key) < MAX_VIEWS) {
            localStorage.setItem('learned-' + key, String(views(key) + 1));
          }
        }, 2000);
        hide = setTimeout(() => (active = null), 8000);
      },
      closingForm ? 0 : key === 'firstUse' ? 100 : 650
    );
    return () => {
      clearTimeout(timer);
      clearTimeout(count);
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
      finishTip(key);
      if (active === key) active = null;
    },
    reset() {
      shown = false;
      active = null;
    },
  };
}
