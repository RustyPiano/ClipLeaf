<script lang="ts">
  import MacWindow from './MacWindow.svelte';
  import Symbol from './Symbol.svelte';
  import { MESSAGES, MESSAGES_SIDEBAR } from './layout';
  import { easeOut, progress } from './timeline';
  import { story } from './variant';

  interface Props {
    active: boolean;
    z: number;
    time: number;
    incomingAt: number;
    draft: string;
    sentAt: number | null;
    caret: boolean;
  }

  let { active, z, time, incomingAt, draft, sentAt, caret }: Props = $props();
  const chat = story.messages;
  const contact = chat.contacts[0];
  const incoming = $derived(easeOut(progress(time, incomingAt, 0.35)));
  const sent = $derived(sentAt === null ? 0 : easeOut(progress(time, sentAt, 0.35)));
  const sentText = $derived(sentAt !== null && time >= sentAt ? draft : '');
  const inputText = $derived(sentAt !== null && time >= sentAt ? '' : draft);
</script>

<MacWindow rect={MESSAGES} {active} {z} radius={16} chromeHeight={52} lightsHeight={52}>
  {#snippet chrome()}
    <div class="chrome-sidebar" style:width="{MESSAGES_SIDEBAR}px"></div>
    <div class="header" style:left="{MESSAGES_SIDEBAR}px" class:inactive={!active}>
      <span class="header-avatar" style:background={contact.color}>{contact.name.slice(0, 1)}</span>
      <span class="header-name">{contact.name}</span>
    </div>
  {/snippet}
  <div class="sidebar" style:width="{MESSAGES_SIDEBAR}px">
    <div class="search">
      <Symbol name="magnifyingglass" size={11} color="#8e8e93" />
    </div>
    {#each chat.contacts as entry, index (entry.name)}
      <div class="conversation" class:selected={index === 0}>
        <span class="avatar" style:background={entry.color}>{entry.name.slice(0, 1)}</span>
        <span class="conversation-text">
          <span class="conversation-name">{entry.name}</span>
          <span class="conversation-preview">{entry.preview}</span>
        </span>
      </div>
    {/each}
  </div>
  <div class="thread" style:left="{MESSAGES_SIDEBAR}px">
    <p class="day">{chat.today}</p>
    {#if incoming > 0}
      <p
        class="bubble incoming"
        style:opacity={incoming}
        style:transform="translateY({(1 - incoming) * 12}px) scale({0.92 + 0.08 * incoming})"
      >
        {chat.incoming}
      </p>
    {/if}
    {#if sentText}
      <p
        class="bubble outgoing"
        style:opacity={sent}
        style:transform="translateY({(1 - sent) * 16}px) scale({0.92 + 0.08 * sent})"
      >
        {sentText}
      </p>
    {/if}
    <div class="input">
      {#if inputText}
        <span class="input-text">{inputText}</span>
        {#if caret && active}<span class="caret"></span>{/if}
      {:else}
        {#if caret && active}<span class="caret"></span>{/if}
        <span class="placeholder">{chat.placeholder}</span>
      {/if}
    </div>
  </div>
</MacWindow>

<style>
  .chrome-sidebar {
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    background: #f1f1f3;
    border-right: 0.5px solid rgba(0, 0, 0, 0.1);
  }

  .header {
    position: absolute;
    right: 0;
    top: 0;
    bottom: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    border-bottom: 0.5px solid rgba(0, 0, 0, 0.1);
    font-size: 13px;
    font-weight: 600;
    color: #1d1d1f;
  }

  .header.inactive {
    color: #8e8e93;
  }

  .header-avatar,
  .avatar {
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 50%;
    color: #ffffff;
    font-weight: 600;
  }

  .header-avatar {
    width: 24px;
    height: 24px;
    font-size: 11px;
  }

  .sidebar {
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    padding: 4px 10px;
    box-sizing: border-box;
    background: #f1f1f3;
    border-right: 0.5px solid rgba(0, 0, 0, 0.1);
  }

  .search {
    height: 26px;
    display: flex;
    align-items: center;
    padding: 0 8px;
    margin-bottom: 8px;
    border-radius: 7px;
    background: rgba(120, 120, 128, 0.12);
  }

  .conversation {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 9px 8px;
    border-radius: 9px;
  }

  .conversation.selected {
    background: rgba(120, 120, 128, 0.16);
  }

  .avatar {
    flex: none;
    width: 38px;
    height: 38px;
    font-size: 15px;
  }

  .conversation-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .conversation-name {
    font-size: 13px;
    font-weight: 600;
    color: #1d1d1f;
  }

  .conversation-preview {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 12px;
    color: #8e8e93;
  }

  .thread {
    position: absolute;
    right: 0;
    top: 0;
    bottom: 0;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 10px;
    padding: 18px 22px 70px;
    box-sizing: border-box;
    background: #ffffff;
  }

  .day {
    align-self: center;
    margin: 0 0 6px;
    font-size: 11px;
    color: #8e8e93;
  }

  .bubble {
    max-width: 72%;
    margin: 0;
    padding: 9px 14px;
    border-radius: 18px;
    font-size: 15px;
    line-height: 1.4;
    transform-origin: left bottom;
  }

  .incoming {
    background: #e9e9eb;
    color: #1d1d1f;
  }

  .outgoing {
    align-self: flex-end;
    transform-origin: right bottom;
    background: #0a84ff;
    color: #ffffff;
  }

  .input {
    position: absolute;
    left: 22px;
    right: 22px;
    bottom: 16px;
    min-height: 34px;
    display: flex;
    align-items: center;
    padding: 6px 14px;
    box-sizing: border-box;
    border-radius: 17px;
    box-shadow: inset 0 0 0 1px rgba(0, 0, 0, 0.14);
    font-size: 15px;
    line-height: 1.4;
  }

  .placeholder {
    color: #b0b0b5;
  }

  .input-text {
    color: #1d1d1f;
  }

  .caret {
    width: 1.5px;
    height: 18px;
    margin-left: 1px;
    background: #1d1d1f;
  }
</style>
