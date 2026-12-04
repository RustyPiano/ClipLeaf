<script lang="ts">
  import MacWindow from './MacWindow.svelte';
  import Symbol from './Symbol.svelte';
  import { DOC_SLOTS, TEXTEDIT } from './layout';
  import { story } from './variant';

  interface Props {
    active: boolean;
    z: number;
    edited: boolean;
    route: 'empty' | 'messy' | 'clean';
    policy: 'empty' | 'broken' | 'merged';
    invoice: boolean;
    caret: keyof typeof DOC_SLOTS | null;
  }

  let { active, z, edited, route, policy, invoice, caret }: Props = $props();
  const TITLE = 32;
  const CHROME = 70;
  const slotTop = (slot: keyof typeof DOC_SLOTS) => DOC_SLOTS[slot] - TEXTEDIT.y - CHROME;
  const LINE_HEIGHT = 28;
  const doc = story.textedit;
  const policyLines = story.preview.policyLines;
  const link = story.safari.link;
  const pushDown = $derived(policy === 'broken' ? (policyLines.length - 2) * LINE_HEIGHT : 0);
</script>

<MacWindow rect={TEXTEDIT} {active} {z} radius={16} chromeHeight={CHROME} lightsHeight={TITLE}>
  {#snippet chrome()}
    <div class="titlebar" class:inactive={!active}>
      {doc.fileName}{#if edited}<span class="edited">{doc.edited}</span>{/if}
    </div>
    <div class="formatbar" class:inactive={!active}>
      <span class="popup" style:width="44px">¶<Symbol name="chevron.down" size={8} /></span>
      <span class="popup" style:width="112px"
        >{doc.font}<Symbol name="chevron.down" size={8} /></span
      >
      <span class="popup" style:width="66px"
        >{doc.style}<Symbol name="chevron.down" size={8} /></span
      >
      <span class="popup" style:width="52px">16<Symbol name="chevron.down" size={8} /></span>
      <span class="well"><span class="swatch"></span></span>
      <span class="group">
        <Symbol name="bold" size={12} />
        <Symbol name="italic" size={12} />
        <Symbol name="underline" size={12} />
      </span>
      <span class="group" style:width="120px">
        <Symbol name="text.alignleft" size={12} />
        <Symbol name="text.aligncenter" size={12} />
        <Symbol name="text.alignright" size={12} />
        <Symbol name="text.justify" size={12} />
      </span>
      <span class="popup" style:width="56px">1.0<Symbol name="chevron.down" size={8} /></span>
      <span class="popup" style:width="48px"
        ><Symbol name="list.bullet" size={12} /><Symbol name="chevron.down" size={8} /></span
      >
    </div>
  {/snippet}
  <div class="doc" style:--doc-font={story.fonts.doc} style:--web-font={story.fonts.web}>
    <h1 class="title">{doc.title}</h1>
    <p class="meta">{doc.meta}</p>
    <h2 class="heading" style:top="126px">{doc.headings[0]}</h2>
    <h2 class="heading" style:top="302px">{doc.headings[1]}</h2>
    <h2 class="heading" style:top="{428 + pushDown}px">{doc.headings[2]}</h2>

    {#if route === 'messy'}
      <p class="messy" style:top="{slotTop('route')}px" style:font-size="{doc.messySize}px">
        {#each story.routeText.split(link) as part, partIndex (partIndex)}
          {#if partIndex > 0}<span class="messy-link">{link}</span>{/if}{part}
        {/each}
      </p>
    {:else if route === 'clean'}
      <p class="body" style:top="{slotTop('route')}px">{story.routeText}</p>
    {/if}
    {#if policy === 'broken'}
      <div class="body" style:top="{slotTop('policy')}px">
        {#each policyLines as line (line)}
          <p>{line}</p>
        {/each}
      </div>
    {:else if policy === 'merged'}
      <p class="body" style:top="{slotTop('policy')}px">{story.policyText}</p>
    {/if}
    {#if invoice}
      <div class="body" style:top="{slotTop('invoice')}px">
        {#each story.invoiceLines as line (line)}
          <p>{line}</p>
        {/each}
      </div>
    {/if}
    {#if caret && active}
      <span class="caret" style:top="{slotTop(caret) + 4}px"></span>
    {/if}
  </div>
</MacWindow>

<style>
  .titlebar {
    position: absolute;
    left: 0;
    right: 0;
    top: 0;
    height: 32px;
    line-height: 32px;
    text-align: center;
    font-size: 13px;
    font-weight: 600;
    color: #1d1d1f;
  }

  .edited {
    font-weight: 400;
    color: #8e8e93;
  }

  .titlebar.inactive {
    color: #8e8e93;
  }

  .formatbar {
    position: absolute;
    left: 0;
    right: 0;
    top: 32px;
    height: 38px;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 14px;
    font-size: 12px;
    color: #3c3c43;
    border-bottom: 0.5px solid rgba(0, 0, 0, 0.12);
  }

  .formatbar.inactive {
    color: #a1a1a6;
  }

  .popup,
  .group,
  .well {
    height: 24px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    padding: 0 8px;
    box-sizing: border-box;
    border-radius: 7px;
    background: rgba(120, 120, 128, 0.09);
    box-shadow: inset 0 0.5px 0 rgba(255, 255, 255, 0.8);
  }

  .group {
    width: 84px;
    justify-content: space-around;
  }

  .well {
    width: 34px;
    justify-content: center;
  }

  .swatch {
    width: 16px;
    height: 12px;
    border-radius: 3px;
    background: #1d1d1f;
  }

  .doc {
    position: absolute;
    inset: 0;
  }

  .doc > * {
    position: absolute;
    margin: 0;
  }

  .title {
    left: 44px;
    top: 30px;
    font-family: var(--doc-font), serif;
    font-size: 26px;
    font-weight: 700;
    color: #1d1d1f;
  }

  .meta {
    left: 44px;
    top: 80px;
    font-family: var(--doc-font), serif;
    font-size: 14px;
    color: #6e6e73;
  }

  .heading {
    left: 44px;
    font-family: var(--doc-font), serif;
    font-size: 17px;
    font-weight: 700;
    color: #1d1d1f;
  }

  .body {
    left: 44px;
    width: 602px;
    font-family: var(--doc-font), serif;
    font-size: 16px;
    line-height: 28px;
    color: #1d1d1f;
  }

  .body p {
    margin: 0;
  }

  .messy {
    left: 44px;
    width: 590px;
    padding: 4px 6px;
    font-family: var(--web-font), sans-serif;
    line-height: 36px;
    font-weight: 500;
    color: #333333;
    background: #eef0f3;
  }

  .messy-link {
    color: #0066cc;
    text-decoration: underline;
  }

  .caret {
    left: 44px;
    width: 1.5px;
    height: 20px;
    background: #1d1d1f;
  }
</style>
