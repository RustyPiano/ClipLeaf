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
  let draft = $state('');
  let announcement = $state('');
  let visible = $state({ height: viewport.height, top: viewport.offsetTop });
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
  class="fixed inset-x-0 top-0 flex flex-col overflow-hidden bg-background [container-type:size]"
  style:height="{visible.height}px"
  style:transform="translateY({visible.top}px)"
>
  {#if closed && !snapshot.entries.length && !draft}
    <ClosedScreen reason={closed.reason} computer={closed.computer} />
  {:else}
    <Header link={snapshot.state} ondisconnect={() => session.disconnect()} />
    <Timeline
      entries={snapshot.entries}
      linked={snapshot.state.kind === 'connected'}
      onretry={closed ? undefined : (id) => session.retry(id)}
    />
    <Composer
      bind:value={draft}
      reason={closed?.reason}
      {keyboard}
      onsendtext={(text) => session.sendText(text)}
      onsendfiles={(files) => session.sendFiles(files)}
    />
  {/if}
  <p class="sr-only" aria-live="polite">{announcement}</p>
</div>
