<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { X } from 'lucide-svelte';
  import type { Announcement } from '$lib/bindings/Announcement';
  import { i18n } from '$lib/i18n';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { recordUsage } from '$lib/usage';
  import { userError } from '$lib/utils/user-error';

  let {
    notices,
    quickbar = false,
    active = true,
  }: {
    notices?: Announcement[];
    quickbar?: boolean;
    active?: boolean;
  } = $props();
  let notice = $state.raw<Announcement>();
  const currentId = $derived(notice?.id);
  let timer: ReturnType<typeof setTimeout>;

  function rolloutGroup() {
    const saved = localStorage.getItem('announcement-group');
    if (saved !== null) return Number(saved);
    const group = Math.floor(Math.random() * 100);
    localStorage.setItem('announcement-group', String(group));
    return group;
  }

  function refresh() {
    clearTimeout(timer);
    if (!active || document.hidden) {
      notice = undefined;
      return;
    }
    const now = Date.now();
    let next = Infinity;
    notice = notices?.find((item) => {
      if (quickbar !== (item.action === 'viewBeta')) return false;
      if (quickbar && localStorage.getItem('dismissed-announcement:' + item.id)) return false;
      if (item.rollout < 100 && rolloutGroup() >= item.rollout) return false;
      const start = item.startsAt ? Date.parse(item.startsAt) : -Infinity;
      const end = item.expiresAt ? Date.parse(item.expiresAt) : Infinity;
      if (end <= now) return false;
      next = Math.min(next, start > now ? start : end);
      return start <= now;
    });
    if (next < Infinity) timer = setTimeout(refresh, Math.min(next - now, 2147483647));
  }

  $effect(() => {
    refresh();
    return () => clearTimeout(timer);
  });

  function trackView(node: Element) {
    const id = currentId;
    const observer = new IntersectionObserver(([entry]) => {
      if (!entry.isIntersecting || !id || currentId !== id || !active || document.hidden) return;
      recordUsage('noticeShown', id);
      observer.disconnect();
    });
    observer.observe(node);
    return () => observer.disconnect();
  }

  function dismiss() {
    if (!notice) return;
    localStorage.setItem('dismissed-announcement:' + notice.id, '1');
    recordUsage('noticeDismissed', notice.id);
    refresh();
  }

  async function viewBeta() {
    if (!notice) return;
    recordUsage('noticeClicked', notice.id);
    try {
      await invoke('open_url', { url: 'https://github.com/RustyPiano/ClipLeaf/releases' });
    } catch (error) {
      toastStore.add(userError(error), 'error');
    }
  }
</script>

<svelte:window onfocus={refresh} onpageshow={refresh} />
<svelte:document onvisibilitychange={refresh} />

{#if notice}
  {@const title = notice.title[i18n.locale]}
  {#if quickbar}
    <div
      {@attach trackView}
      class="mx-2 mb-1 flex shrink-0 items-center gap-1 rounded-lg bg-muted pl-3 pr-1 text-xs"
    >
      <button
        type="button"
        class="min-w-0 flex-1 truncate py-1.5 text-left text-primary hover:underline"
        {title}
        onmousedown={(event) => event.preventDefault()}
        onclick={viewBeta}
      >
        {title}
      </button>
      <button
        type="button"
        class="shrink-0 rounded p-1.5 text-muted-foreground hover:text-foreground"
        aria-label={i18n.t.close}
        onmousedown={(event) => event.preventDefault()}
        onclick={dismiss}
      >
        <X class="size-3.5" />
      </button>
    </div>
  {:else}
    <p {@attach trackView} class="text-sm wrap-anywhere" role="status">{title}</p>
  {/if}
{/if}
