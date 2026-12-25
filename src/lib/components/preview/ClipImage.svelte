<script lang="ts">
  import { onDestroy } from 'svelte';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { clipImageUrl } from '$lib/utils/clip-image';
  import { userError } from '$lib/utils/user-error';

  let {
    id,
    version,
    original,
    loading = false,
    alt = '',
    onShow,
    onFail,
  }: {
    id: string;
    version: string;
    original: boolean;
    loading?: boolean;
    alt?: string;
    onShow: (image: { version: string; original: boolean; width: number; height: number }) => void;
    onFail?: () => void;
  } = $props();

  const thumbnail = $derived(clipImageUrl('thumb', id, version));
  const full = $derived(clipImageUrl('image', id, version));
  let shown = $state.raw<string>();
  let sharp = $state(false);
  let failed = $state.raw<string>();
  let destroyed = false;
  onDestroy(() => (destroyed = true));
  const sources = $derived.by(() => {
    if (shown === full) return [full];
    if (sharp && shown && (original || loading) && failed !== full) {
      return original ? [shown, full] : [shown];
    }
    const urls = shown && shown !== thumbnail ? [shown, thumbnail] : [thumbnail];
    return original ? [...urls, full] : urls;
  });

  function fail(url: string) {
    if (destroyed) return;
    if (url === full) failed = url;
    onFail?.();
  }

  async function show(event: Event, url: string) {
    const image = event.currentTarget as HTMLImageElement;
    try {
      await image.decode();
    } catch (error) {
      if (destroyed || !sources.includes(url)) return;
      toastStore.add(userError(error), 'error');
      return fail(url);
    }
    if (destroyed || !sources.includes(url) || shown === full) return;
    if (!image.naturalWidth || !image.naturalHeight) return;
    shown = url;
    sharp = url === full;
    onShow({
      version,
      original: sharp,
      width: image.naturalWidth,
      height: image.naturalHeight,
    });
  }
</script>

{#each sources as url (url)}
  <img
    src={url}
    {alt}
    draggable="false"
    class={shown === url ? 'block size-full' : 'hidden'}
    onload={(event) => show(event, url)}
    onerror={() => fail(url)}
  />
{/each}
