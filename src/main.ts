import './app.css';
import { mount } from 'svelte';
import App from './routes/+page.svelte';

const textInputTypes = new Set(['text', 'search', 'email', 'url', 'tel', 'password', 'number']);

window.addEventListener('contextmenu', (event) => {
  const { target, clientX, clientY } = event;
  if (target instanceof HTMLTextAreaElement) return;
  if (target instanceof HTMLInputElement && textInputTypes.has(target.type)) return;
  if (target instanceof HTMLElement && target.isContentEditable) return;

  const selection = window.getSelection();
  if (selection?.toString()) {
    for (let i = 0; i < selection.rangeCount; i++) {
      for (const { left, right, top, bottom } of selection.getRangeAt(i).getClientRects()) {
        if (clientX >= left && clientX < right && clientY >= top && clientY < bottom) return;
      }
    }
  }
  event.preventDefault();
});

mount(App, {
  target: document.getElementById('app')!,
});
