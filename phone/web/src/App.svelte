<script lang="ts">
  import { open } from '$session';
  import { fade } from '$lib/motion';
  import type { Entry, Snapshot } from './lib/types';
  import { t } from './lib/i18n';
  import { loadPreview } from './lib/previews';
  import { groupRows, keepEntries, type Row } from './lib/rows';
  import Header from './components/Header.svelte';
  import Timeline from './components/Timeline.svelte';
  import Composer from './components/Composer.svelte';
  import ClosedScreen from './components/ClosedScreen.svelte';
  import Welcome from './components/Welcome.svelte';

  const hash = location.hash;
  const session = open(hash.slice(1));
  const viewport = window.visualViewport!;

  let snapshot = $state.raw<Snapshot>({ state: { kind: 'connecting' }, entries: [] });
  let rows = $state.raw<Row[]>([]);
  let draft = $state('');
  let announcement = $state('');
  let visible = $state({ height: viewport.height, top: viewport.offsetTop });
  let composer = $state<ReturnType<typeof Composer>>();
  let started = false;

  const keyboard = $derived(window.innerHeight - visible.height > 120);
  const closed = $derived(snapshot.state.kind === 'closed' ? snapshot.state : undefined);

  function describe(before: Entry[], after: Entry[]) {
    const previous = new Map(before.map((entry) => [entry.id, entry.status]));
    let message: string | undefined;
    for (const entry of after) {
      if (previous.get(entry.id) === entry.status) continue;
      if (entry.status === 'done') {
        message = entry.from === 'computer' ? t.received[entry.kind] : t.stored;
      } else if (entry.status === 'unavailable') {
        message = entry.from === 'computer' ? t.resendFromComputer : t.sendFailed;
      } else if (entry.status === 'failed') {
        message = entry.from === 'computer' ? t.receiveFailed : t.sendFailed;
      }
    }
    return message;
  }

  session.subscribe((next) => {
    if (started) announcement = describe(snapshot.entries, next.entries) ?? announcement;
    started = true;
    const entries = keepEntries(snapshot.entries, next.entries);
    snapshot = { state: next.state, entries };
    rows = groupRows(entries, rows);
    for (const entry of entries) if (entry.kind === 'image') void loadPreview(entry);
  });

  $effect(() => {
    const update = () => {
      if (viewport.scale > 1) return;
      visible = { height: viewport.height, top: viewport.offsetTop };
    };
    viewport.addEventListener('resize', update);
    viewport.addEventListener('scroll', update);
    return () => {
      viewport.removeEventListener('resize', update);
      viewport.removeEventListener('scroll', update);
    };
  });
</script>

<svelte:window
  onhashchange={() => {
    if (location.hash === hash) return;
    session.disconnect();
    location.reload();
  }}
/>

<div
  class="fixed inset-x-0 top-0 flex flex-col overflow-hidden bg-background [container-type:size]"
  style:height="{visible.height}px"
  style:transform="translateY({visible.top}px)"
>
  {#if closed && !rows.length && !draft}
    <ClosedScreen reason={closed.reason} computer={closed.computer} />
  {:else}
    <div class="absolute inset-0 flex flex-col" out:fade={{ speed: 'slow' }}>
      <Header link={snapshot.state} ondisconnect={() => session.disconnect()} />
      <div class="relative min-h-0 flex-1">
        <Timeline
          {rows}
          linked={snapshot.state.kind === 'connected'}
          onretry={closed ? undefined : (id) => session.retry(id)}
        />
        {#if !closed && !rows.length}
          <Welcome onchoose={() => composer!.pick()} />
        {/if}
      </div>
      <Composer
        bind:this={composer}
        bind:value={draft}
        reason={closed?.reason}
        {keyboard}
        onsendtext={(text) => session.sendText(text)}
        onsendfiles={(files) => session.sendFiles(files)}
      />
    </div>
  {/if}
  <p class="sr-only" aria-live="polite">{announcement}</p>
</div>
