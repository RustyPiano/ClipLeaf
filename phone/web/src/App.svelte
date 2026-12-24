<script lang="ts">
  import { open } from '$session';
  import type { Entry, Snapshot } from './lib/types';
  import { t } from './lib/i18n';
  import Header from './components/Header.svelte';
  import Timeline from './components/Timeline.svelte';
  import Composer from './components/Composer.svelte';
  import ClosedScreen from './components/ClosedScreen.svelte';

  const hash = location.hash;
  const session = open(hash.slice(1));
  const viewport = window.visualViewport!;

  let snapshot = $state.raw<Snapshot>({ state: { kind: 'connecting' }, entries: [] });
  let announcement = $state('');
  let visible = $state({ height: viewport.height, top: viewport.offsetTop });
  let started = false;

  const keyboard = $derived(window.innerHeight - visible.height > 120);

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
    snapshot = next;
  });

  $effect(() => {
    const update = () => {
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
  class="fixed inset-x-0 top-0 flex flex-col overflow-hidden bg-background"
  style:height="{visible.height}px"
  style:transform="translateY({visible.top}px)"
>
  {#if snapshot.state.kind === 'closed'}
    <ClosedScreen reason={snapshot.state.reason} computer={snapshot.state.computer} />
  {:else}
    <Header link={snapshot.state} ondisconnect={() => session.disconnect()} />
    <Timeline
      entries={snapshot.entries}
      linked={snapshot.state.kind === 'connected'}
      onretry={(id) => session.retry(id)}
    />
    <Composer
      {keyboard}
      onsendtext={(text) => session.sendText(text)}
      onsendfiles={(files) => session.sendFiles(files)}
    />
  {/if}
  <p class="sr-only" aria-live="polite">{announcement}</p>
</div>
