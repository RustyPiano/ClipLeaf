interface HoverContext {
  displayItems: readonly { id: string }[];
  selectedIndex: number;
  showPreview: boolean;
  menuOpen: boolean;
  blocked: boolean;
}

export function createQuickbarHover(context: () => HoverContext, select: (index: number) => void) {
  let hoverSelectArmed = false;
  let directionX = 0;
  let directionY = 0;
  let lastMove = 0;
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

  function pointerMove(event: PointerEvent) {
    if (event.timeStamp - lastMove > 90) {
      directionX = 0;
      directionY = 0;
    }
    lastMove = event.timeStamp;
    directionX = directionX * 0.6 + event.clientX - pointerX;
    directionY = directionY * 0.6 + event.clientY - pointerY;
    pointerX = event.clientX;
    pointerY = event.clientY;
    cancel();
    const { displayItems, selectedIndex, showPreview, menuOpen, blocked } = context();
    if (event.pointerType !== 'mouse' || event.buttons || menuOpen || blocked) return;
    if (!hoverSelectArmed) {
      if (Math.hypot(pointerX - disarmedX, pointerY - disarmedY) <= 6) return;
      hoverSelectArmed = true;
    }
    const row = (event.target as HTMLElement).closest<HTMLElement>('.clip-row');
    if (!row) return;
    const index = Number(row.getAttribute('aria-rowindex')) - 1;
    if (index === selectedIndex) return;
    if (showPreview && directionX > 0 && directionX >= Math.abs(directionY) * 0.3) {
      const id = displayItems[index]?.id;
      const list = row.parentElement!;
      const scroll = list.scrollTop;
      hoverTimer = setTimeout(() => {
        const current = context();
        if (
          list.scrollTop === scroll &&
          row.matches(':hover') &&
          id === current.displayItems[index]?.id &&
          !current.blocked &&
          !current.menuOpen
        )
          select(index);
      }, 140);
    } else select(index);
  }

  function disarm() {
    cancel();
    lastMove = 0;
    hoverSelectArmed = false;
    disarmedX = pointerX;
    disarmedY = pointerY;
  }

  return { pointerMove, pointerDown, disarm, cancel };
}
