<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { X } from 'lucide-svelte';
  import type { Announcement } from '$lib/bindings/Announcement';
  import { i18n } from '$lib/i18n';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { userError } from '$lib/utils/user-error';

  let {
    notice,
    quickbar = false,
  }: {
    notice?: Announcement | null;
    quickbar?: boolean;
  } = $props();
  let visible = $state(false);

  function rolloutGroup() {
    const saved = localStorage.getItem('announcement-group');
    if (saved !== null) return Number(saved);
    const group = Math.floor(Math.random() * 100);
    localStorage.setItem('announcement-group', String(group));
    return group;
  }

  $effect(() => {
    visible = false;
    if (!notice || quickbar !== (notice.action === 'viewBeta')) return;
    if (quickbar && localStorage.getItem('dismissed-announcement:' + notice.id)) return;
    if (notice.rollout < 100 && rolloutGroup() >= notice.rollout) return;
    visible = true;
    if (!notice.expiresAt) return;
    const expires = Date.parse(notice.expiresAt);
    let timer: ReturnType<typeof setTimeout>;
    function checkExpiry() {
      const remaining = expires - Date.now();
      if (remaining > 0) timer = setTimeout(checkExpiry, Math.min(remaining, 2147483647));
      else visible = false;
    }
    checkExpiry();
    return () => clearTimeout(timer);
  });

  function dismiss() {
    if (notice) localStorage.setItem('dismissed-announcement:' + notice.id, '1');
    visible = false;
  }

  async function viewBeta() {
    try {
      await invoke('open_url', { url: 'https://github.com/RustyPiano/ClipLeaf/releases' });
    } catch (error) {
      toastStore.add(userError(error), 'error');
    }
  }
</script>

{#if notice && visible}
  {@const title = notice.title[i18n.locale]}
  {#if quickbar}
    <div class="mx-2 mb-1 flex shrink-0 items-center gap-1 rounded-lg bg-muted pl-3 pr-1 text-xs">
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
    <p class="text-sm wrap-anywhere" role="status">{title}</p>
  {/if}
{/if}
