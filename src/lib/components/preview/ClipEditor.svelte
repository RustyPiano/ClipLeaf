<script lang="ts">
  import { quickbarAction, quickbarLabel } from '$lib/utils/quickbar-shortcuts';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { userError } from '$lib/utils/user-error';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { i18n } from '$lib/i18n';
  import { SEARCH_INPUT_ID } from '$lib/constants';
  import { parseTemplate } from '$lib/utils/template';
  import type { ClipItem } from '$lib/types';
  import { selectionStore } from '$lib/stores/selection.svelte';

  let {
    item,
    original,
    onSaved,
    onLearn,
  }: {
    item: ClipItem;
    original?: string;
    onSaved: (id: string, content: string) => void;
    onLearn: (key: 'edit') => void;
  } = $props();

  let editor: HTMLTextAreaElement;
  const itemId = $derived(item.id);

  function makeField() {
    const start = editor.selectionStart;
    const end = editor.selectionEnd;
    const label = editor.value.slice(start, end).trim();
    const slot = '{{' + label + '}}';
    if (parseTemplate(slot)?.fields[0]?.name !== label) {
      toastStore.add(
        i18n.locale === 'zh-CN' ? '先选中要设为填空的文字' : 'Select a field name first',
        'info'
      );
      return;
    }
    editor.setRangeText(slot, start, end, 'end');
    clipboardStore.setContentDraft(itemId, editor.value);
    editor.focus();
  }

  let savingContent = $state(false);
  const t = $derived(i18n.t);
  const contentDraft = $derived(clipboardStore.contentDrafts[itemId] ?? '');

  function finishEdit(id: string) {
    clipboardStore.clearContentDraft(id);
    if (clipboardStore.editingClipId === id) clipboardStore.editingClipId = null;
  }

  function cancelEditContent() {
    const id = itemId;
    const draft = contentDraft;
    if (draft !== original)
      clipboardStore.dismissDiscard = toastStore.add(
        i18n.locale === 'zh-CN' ? '已放弃修改' : 'Changes discarded',
        'info',
        () => {
          if (!clipboardStore.panelItems.some((row) => row.id === id)) return;
          selectionStore.selectedId = id;
          clipboardStore.setContentDraft(id, draft);
          clipboardStore.editingClipId = id;
        }
      );
    finishEdit(itemId);
    document.getElementById(SEARCH_INPUT_ID)?.focus({ preventScroll: true });
  }

  async function useDraftOnce() {
    if (savingContent || !contentDraft.trim()) return;
    const id = itemId;
    savingContent = true;
    try {
      if (await clipActions.useClip(item, 'default', { draft: contentDraft })) {
        onLearn('edit');
        finishEdit(id);
      }
    } finally {
      savingContent = false;
    }
  }

  async function saveContent() {
    if (savingContent || !contentDraft.trim()) return;
    savingContent = true;
    const targetId = itemId;
    const nextContent = contentDraft;
    try {
      const saved = await clipboardStore.updateClipContent(item, nextContent);
      finishEdit(targetId);
      if (saved === targetId) onSaved(targetId, nextContent);
      document.getElementById(SEARCH_INPUT_ID)?.focus({ preventScroll: true });
    } catch (error) {
      toastStore.add(userError(error), 'error');
    } finally {
      savingContent = false;
    }
  }
</script>

<div data-row-editor class="flex h-full flex-col">
  <textarea
    bind:this={editor}
    aria-label={t.editContent}
    class="min-h-0 flex-1 resize-none bg-transparent px-[22px] pt-1 pb-5 text-base leading-[1.8] text-foreground caret-[var(--pin-accent)] focus-visible:outline-none"
    value={contentDraft}
    disabled={savingContent}
    oninput={(event) => {
      clipboardStore.setContentDraft(itemId, event.currentTarget.value);
    }}
    {@attach (el) => el.focus()}
    onkeydown={(event) => {
      if (event.isComposing || event.keyCode === 229) return;
      if (event.key === 'Escape') {
        event.preventDefault();
        cancelEditContent();
      } else if (quickbarAction(event) === 'oppositeAction') {
        event.preventDefault();
        if (!event.repeat) void useDraftOnce();
      } else if (quickbarAction(event) === 'save') {
        event.preventDefault();
        void saveContent();
      }
    }}></textarea>
  <footer class="qb-takebar">
    <button type="button" class="qb-action" disabled={savingContent} onclick={cancelEditContent}>
      {t.cancel}
    </button>
    {#if item.isPinned}
      <button
        type="button"
        class="qb-action"
        disabled={savingContent}
        onmousedown={(event) => event.preventDefault()}
        onclick={makeField}
      >
        {i18n.locale === 'zh-CN' ? '设为填空' : 'Make field'}
      </button>
    {/if}
    <button
      type="button"
      class="qb-action ml-auto"
      disabled={savingContent || !contentDraft.trim()}
      title={t.save + ' ' + quickbarLabel('save')}
      onclick={() => void saveContent()}
    >
      {t.save}
    </button>
    <button
      type="button"
      class="qb-go"
      disabled={savingContent || !contentDraft.trim()}
      onclick={() => void useDraftOnce()}
    >
      <span>{clipboardStore.autoPaste ? t.pasteOnce : t.copyOnce}</span>
      <kbd aria-hidden="true">{quickbarLabel('oppositeAction')}</kbd>
    </button>
  </footer>
</div>
