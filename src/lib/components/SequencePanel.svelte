<script lang="ts">
  import { prefersReducedMotion } from 'svelte/motion';
  import { clipImageUrl } from '$lib/utils/clip-image';
  import { getAbortSignal, onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { Check } from 'lucide-svelte';
  import { i18n } from '$lib/i18n';
  import type { PasteProgress } from '$lib/types';
  import { describeClip, fileBasename } from '$lib/utils/clip-items';
  import { shortcutLabel } from '$lib/utils/shortcut';
  import ClipGlyph from './ClipGlyph.svelte';

  let progress = $state.raw<PasteProgress | null>(null);
  let showContent = $state(false);
  let avoiding = $state(false);
  const t = $derived(i18n.t);
  const next = $derived(progress?.next);
  const clip = $derived(next && showContent ? describeClip(next, t.emptyContent) : null);
  let failedThumbnail = $state<string>();
  const thumbnail = $derived(
    clip && next?.contentType === 'image' && next.imageVersion
      ? clipImageUrl('thumb', next.id, next.imageVersion)
      : null
  );
  const active = $derived(next || progress?.fragment != null);
  const visible = $derived(progress !== null);
  const label = $derived(showContent ? next?.label?.trim() : '');
  const summary = $derived.by(() => {
    if (progress?.fragment != null) {
      if (progress.fragment === '') return i18n.format(t.emptyCell, { n: progress.completed + 1 });
      return showContent ? progress.fragment : t.text;
    }
    if (!next) return '';
    if (!clip || next.contentType === 'image') return t[next.contentType];
    if (next.contentType === 'text') return clip.text.trim() || t.emptyContent;
    const name = fileBasename(clip.paths[0]) || clip.paths[0];
    return next.fileCount > 1 ? name + ' +' + (next.fileCount - 1) : name;
  });

  $effect(() => {
    if (!visible) return;
    const signal = getAbortSignal();
    let timer: ReturnType<typeof setTimeout>;
    async function checkPointer() {
      try {
        const inside = await invoke<boolean>('sequence_pointer_inside');
        if (signal.aborted) return;
        avoiding = inside;
      } catch (error) {
        if (!signal.aborted) {
          avoiding = false;
          console.error('Could not check the pointer over paste progress', error);
        }
        return;
      }
      timer = setTimeout(checkPointer, 80);
    }
    void checkPointer();
    return () => {
      clearTimeout(timer);
      avoiding = false;
    };
  });

  let panel = $state<HTMLDivElement>();
  let departure: Animation | undefined;
  function update(value: PasteProgress | null) {
    departure?.cancel();
    departure = undefined;
    if (
      value &&
      progress &&
      value.completed > progress.completed &&
      panel &&
      !prefersReducedMotion.current
    ) {
      const animation = panel.animate(
        [{}, { transform: 'translate(-60px,-30px) scale(.9)', opacity: 0 }],
        {
          duration: 130,
          easing: 'cubic-bezier(.2,.8,.2,1)',
        }
      );
      departure = animation;
      animation.onfinish = () => {
        if (departure !== animation) return;
        departure = undefined;
        display(value);
      };
    } else display(value);
  }

  function display(value: PasteProgress | null) {
    if (value) i18n.setLocale(value.locale);
    showContent = localStorage.getItem('preview-enabled') !== 'false';
    failedThumbnail = undefined;
    progress = value;
  }

  onMount(() => {
    document.documentElement.classList.add('quickbar-window');
    let received = false;
    const subscription = listen<PasteProgress | null>('paste-progress', ({ payload }) => {
      received = true;
      update(payload);
    });
    void subscription.then(async () => {
      const current = await invoke<PasteProgress | null>('get_paste_progress');
      if (!received) update(current);
    });
    return () => {
      departure?.cancel();
      void subscription.then((stop) => stop());
    };
  });
</script>

{#if progress}
  <div
    role="status"
    aria-atomic="true"
    class="overlay grid h-screen grid-cols-1 grid-rows-1 place-items-center"
    class:avoiding
    class:stack={active && progress.total - progress.completed > 1}
    class:deep={active && progress.total - progress.completed > 2}
  >
    <div
      bind:this={panel}
      class={[
        'panel relative flex flex-col justify-center overflow-hidden',
        active ? 'quickbar-panel rounded-xl px-3.5 py-2.5' : 'finished qb-toast-pill',
      ]}
    >
      {#if active}
        <div class="flex items-center justify-between text-xs font-medium text-muted-foreground">
          <span>{t.sequence}</span>
          <span>
            {t.sequencePasted}
            <span class="ml-1 tabular-nums text-foreground">
              {progress.completed} / {progress.total}
            </span>
          </span>
        </div>
        {#key progress.completed}
          <div class="item flex min-w-0 flex-1 items-center gap-2.5">
            {#if thumbnail && thumbnail !== failedThumbnail}
              <img
                src={thumbnail}
                onerror={(event) =>
                  (failedThumbnail = event.currentTarget.getAttribute('src') ?? undefined)}
                class="h-8 max-w-16 rounded border object-contain"
                alt=""
              />
            {:else if clip}
              <span
                aria-hidden="true"
                class="shrink-0 text-muted-foreground"
                class:qb-link-text={clip.kind === 'link'}
              >
                <ClipGlyph {clip} />
              </span>
            {/if}
            <div class="min-w-0">
              {#if label}
                <div class="truncate text-[13px] font-medium leading-[18px]" dir="auto">
                  {label}
                </div>
              {/if}
              <div
                class={[
                  'truncate',
                  label ? 'text-xs text-muted-foreground' : 'text-sm font-medium',
                  { 'qb-link-text': clip?.kind === 'link', 'font-mono': clip?.kind === 'code' },
                ]}
                dir="auto"
              >
                {summary}
              </div>
            </div>
          </div>
        {/key}
        <div class="flex items-center gap-1.5 text-[11px] text-muted-foreground">
          <kbd class="kbd-keycap">{shortcutLabel('CommandOrControl+V')}</kbd>{t.sequenceNext}
          <kbd class="kbd-keycap ml-2">Esc</kbd>{t.sequenceEnd}
        </div>
      {:else}
        <span
          class="confirmation inline-flex items-center justify-center gap-1.5 whitespace-nowrap text-xs font-medium"
        >
          <Check class="h-3.5 w-3.5 text-emerald-400" />
          {i18n.format(t.sequenceDone, { n: progress.total })}
        </span>
      {/if}
      <div class="track absolute inset-x-0 bottom-0 h-0.5 bg-muted" aria-hidden="true">
        <div
          class="fill h-full origin-left bg-primary"
          style:transform={'scaleX(' + progress.completed / progress.total + ')'}
        ></div>
      </div>
    </div>
  </div>
{/if}

<style>
  .overlay.avoiding {
    opacity: 0.14;
  }
  .panel {
    width: 100%;
    height: 100%;
  }
  .stack {
    position: relative;
    align-items: end;
  }
  .stack .panel {
    height: calc(100% - 16px);
  }
  .stack::before,
  .deep::after {
    content: '';
    position: absolute;
    inset: 8px 9px 12px;
    background: var(--card);
    border: 1px solid var(--border);
    border-radius: 14px;
  }
  .deep::after {
    inset: 1px 18px 20px;
    z-index: -1;
  }
  .panel.quickbar-panel {
    background: var(--card);
    border-radius: 14px;
  }
  .panel.finished {
    width: 192px;
    height: 34px;
    border-radius: 17px;
  }
  .finished .fill {
    background: var(--success-accent);
  }
  .finished .track {
    opacity: 0;
  }
  @media (prefers-reduced-motion: no-preference) {
    .overlay {
      transition: opacity 90ms ease-out;
    }
    .panel {
      animation: arrive 120ms ease-out;
    }

    .fill {
      transition: transform 150ms ease-out;
    }
    .panel.finished {
      transition:
        width 180ms ease-out,
        height 180ms ease-out,
        border-radius 180ms ease-out,
        background-color 180ms ease-out;
      animation: disappear 150ms 1080ms ease-in forwards;
    }
    .finished .track {
      transition: opacity 80ms 100ms ease-in;
    }
    .confirmation {
      animation: arrive 120ms 60ms ease-out backwards;
    }

    @keyframes arrive {
      from {
        opacity: 0;
        transform: translateY(4px);
      }
      to {
        opacity: 1;
        transform: translateY(0);
      }
    }
    @keyframes disappear {
      to {
        opacity: 0;
      }
    }
  }
</style>
