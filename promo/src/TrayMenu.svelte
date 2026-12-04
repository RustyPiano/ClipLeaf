<script lang="ts">
  import { TRAY_MENU, type Rect } from './layout';
  import { pushedClips } from './story';
  import { system } from './system';
  import type { Point } from './timeline';
  import { story } from './variant';

  interface Props {
    opacity: number;
    cursor: Point;
  }

  let { opacity, cursor }: Props = $props();

  function truncate(text: string, max = story.trayTextLength): string {
    const flat = text.split(/\s+/).filter(Boolean).join(' ');
    const chars = [...flat];
    if (chars.length <= max) return flat;
    const startLength = Math.max(1, Math.floor(((max - 3) * 2) / 3));
    const endLength = max - startLength - 3;
    return chars.slice(0, startLength).join('') + '...' + chars.slice(-endLength).join('');
  }

  const labels = story.tray;
  const pushed = pushedClips(story);
  const recent = [pushed.policy, pushed.route, ...story.recentClips].slice(0, 6).map((clip) => ({
    label: clip.kind === 'image' ? labels.image : truncate(clip.text),
    image: clip.kind === 'image',
  }));

  type Row = { kind: 'item' | 'header' | 'separator'; label?: string; image?: boolean };
  const rows: Row[] = [
    { kind: 'item', label: labels.open },
    { kind: 'separator' },
    { kind: 'header', label: labels.recent },
    ...recent.map((entry) => ({ kind: 'item' as const, ...entry })),
    { kind: 'separator' },
    { kind: 'item', label: labels.clear },
    { kind: 'item', label: labels.pause },
    { kind: 'item', label: labels.settings },
    { kind: 'item', label: labels.quit },
  ];

  const PADDING = 5;
  const ROW = 24;
  const SEPARATOR = 11;
  const placed = (() => {
    let top = PADDING;
    return rows.map((row) => {
      const height = row.kind === 'separator' ? SEPARATOR : ROW;
      const entry = { ...row, top, height };
      top += height;
      return entry;
    });
  })();
  const menuHeight = placed[placed.length - 1].top + ROW + PADDING;
  const frame: Rect = {
    x: TRAY_MENU.x,
    y: TRAY_MENU.y,
    width: TRAY_MENU.width,
    height: menuHeight,
  };

  const hovered = $derived(
    placed.findIndex(
      (row) =>
        row.kind === 'item' &&
        cursor.x >= frame.x &&
        cursor.x <= frame.x + frame.width &&
        cursor.y >= frame.y + row.top &&
        cursor.y < frame.y + row.top + row.height
    )
  );
</script>

<div
  class="menu"
  style:left="{frame.x}px"
  style:top="{frame.y}px"
  style:width="{frame.width}px"
  style:height="{frame.height}px"
  style:opacity
>
  {#each placed as row, index (index)}
    {#if row.kind === 'separator'}
      <span class="separator" style:top="{row.top + 5}px"></span>
    {:else}
      <span
        class="row"
        class:header={row.kind === 'header'}
        class:hovered={index === hovered}
        style:top="{row.top}px"
        style:background={index === hovered ? system.manifest.colors.accent : 'transparent'}
      >
        {#if row.image}<span class="thumb"></span>{/if}{row.label}
      </span>
    {/if}
  {/each}
</div>

<style>
  .menu {
    position: absolute;
    z-index: 70;
    border-radius: 12px;
    background: rgba(246, 246, 246, 0.95);
    backdrop-filter: blur(30px) saturate(1.8);
    box-shadow:
      0 0 0 0.5px rgba(0, 0, 0, 0.14),
      inset 0 0 0 0.5px rgba(255, 255, 255, 0.6),
      0 14px 40px rgba(0, 0, 0, 0.22);
    font-size: 13px;
    color: #1d1d1f;
  }

  .row {
    position: absolute;
    left: 5px;
    right: 5px;
    height: 24px;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 10px;
    border-radius: 6px;
    white-space: nowrap;
    overflow: hidden;
  }

  .row.header {
    color: #8e8e93;
  }

  .row.hovered {
    color: #ffffff;
  }

  .separator {
    position: absolute;
    left: 14px;
    right: 14px;
    height: 1px;
    background: rgba(0, 0, 0, 0.1);
  }

  .thumb {
    width: 18px;
    height: 12px;
    border-radius: 2px;
    background: linear-gradient(180deg, #f2d1aa 0%, #e3a47c 55%, #5c4d5a 100%);
  }
</style>
