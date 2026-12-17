for (const source of document.querySelectorAll('[data-drag]')) {
  source.addEventListener('mousedown', (down) => {
    down.preventDefault();
    const move = (event) => {
      if (Math.hypot(event.clientX - down.clientX, event.clientY - down.clientY) < 5) return;
      stop();
      window.__TAURI__.core.invoke('start_drag', { kind: source.dataset.drag });
    };
    const stop = () => {
      window.removeEventListener('mousemove', move);
      window.removeEventListener('mouseup', stop);
    };
    window.addEventListener('mousemove', move);
    window.addEventListener('mouseup', stop);
  });
}
