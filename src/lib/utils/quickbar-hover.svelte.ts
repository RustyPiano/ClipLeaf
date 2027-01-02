import { createPointerAim } from './pointer-aim';

interface HoverContext {
  displayItems: readonly { id: string }[];
  layer: string;
  multiCount: number;
  showPreview: boolean;
  blocked: boolean;
}

export function createQuickbarHover(
  context: () => HoverContext,
  selectedIndex: () => number,
  scrollPosition: () => number | undefined,
  select: (index: number) => void
) {
  let armed: { index: number; scrollTop: number | undefined } | undefined;
  const aim = createPointerAim();
  let pointerX = 0;
  let pointerY = 0;
  let disarmedX = 0;
  let disarmedY = 0;
  let hoverTimer: ReturnType<typeof setTimeout> | undefined;

  function cancel() {
    clearTimeout(hoverTimer);
  }

  function pointerDown(event: PointerEvent) {
    cancel();
    pointerX = event.clientX;
    pointerY = event.clientY;
  }

  function pointerEnter(event: PointerEvent) {
    pointerX = event.clientX;
    pointerY = event.clientY;
    disarm();
  }

  function pointerMove(event: PointerEvent) {
    if (event.clientX === pointerX && event.clientY === pointerY) return;
    const row = (event.target as HTMLElement).closest<HTMLElement>('.clip-row');
    const list = row?.parentElement;
    const edge = list?.getBoundingClientRect().right ?? 0;
    const aiming = aim.reaches(event, event.clientX - pointerX, event.clientY - pointerY, edge);
    pointerX = event.clientX;
    pointerY = event.clientY;
    cancel();
    const { showPreview, blocked } = context();
    if (event.pointerType !== 'mouse' || event.buttons || blocked) return;
    if (!armed && Math.hypot(pointerX - disarmedX, pointerY - disarmedY) <= 6) return;
    const scrollTop = list ? list.scrollTop : scrollPosition();
    armed = { index: selectedIndex(), scrollTop };
    if (!row || !list) return;
    const index = Number(row.getAttribute('aria-rowindex')) - 1;
    if (index === armed.index) return;
    const choose = () => {
      armed = { index, scrollTop };
      select(index);
    };
    if (showPreview && aiming) {
      hoverTimer = setTimeout(() => {
        if (list.scrollTop === scrollTop && row.matches(':hover')) choose();
      }, 140);
    } else choose();
  }

  function disarm() {
    cancel();
    aim.reset();
    armed = undefined;
    disarmedX = pointerX;
    disarmedY = pointerY;
  }

  $effect(() => {
    context();
    return disarm;
  });

  $effect(() => {
    if (selectedIndex() !== armed?.index) disarm();
  });

  $effect(() => {
    if (scrollPosition() !== armed?.scrollTop) disarm();
  });

  return { pointerMove, pointerDown, pointerEnter };
}
