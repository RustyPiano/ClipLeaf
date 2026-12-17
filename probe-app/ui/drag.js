for (const source of document.querySelectorAll('[data-drag]')) {
  source.addEventListener('pointerdown', down => {
    if (down.button !== 0) return;
    down.preventDefault();
    source.setPointerCapture(down.pointerId);
    const stop = () => {
      source.removeEventListener('pointermove', move);
      source.removeEventListener('lostpointercapture', stop);
      if (source.hasPointerCapture(down.pointerId)) source.releasePointerCapture(down.pointerId);
    };
    const move = event => {
      if (event.pointerId !== down.pointerId) return;
      if (!(event.buttons & 1)) return stop();
      if (Math.hypot(event.clientX - down.clientX, event.clientY - down.clientY) < 5) return;
      stop();
      window.__TAURI__.core.invoke('start_drag', { kind: source.dataset.drag });
    };
    source.addEventListener('pointermove', move);
    source.addEventListener('lostpointercapture', stop);
  });
}
