export function createPointerAim() {
  let x = 0;
  let y = 0;
  let last = 0;

  function reset() {
    last = 0;
  }

  function reaches(event: PointerEvent, moveX: number, moveY: number, edge: number) {
    if (event.timeStamp - last > 90) x = y = 0;
    last = event.timeStamp;
    x = x * 0.6 + moveX;
    y = y * 0.6 + moveY;
    if (x <= 0) return false;
    const landing = event.clientY + ((edge - event.clientX) * y) / x;
    return landing >= 0 && landing <= window.innerHeight;
  }

  return { reaches, reset };
}
