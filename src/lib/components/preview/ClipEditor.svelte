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
    onLearn,
  }: {
    item: ClipItem;
    original?: string;
    onLearn: (key: 'edit') => void;
  } = $props();

  let editor: HTMLTextAreaElement;
  const itemId = $derived(item.id);

  function makeField() {
    const start = editor.selectionStart;
    const end = editor.selectionEnd;
    const label = editor.value.slice(start, end).trim();
    const insideField = parseTemplate(editor.value)?.parts.some(
      (part) =>
        part.field !== undefined && start < part.start + part.text.length && end > part.start
    );
    if (insideField || /[{}]/.test(editor.value.charAt(start - 1) + editor.value.charAt(end))) {
      toastStore.add(
        i18n.locale === 'zh-CN'
          ? '请选择填空以外、不紧挨花括号的文字'
          : 'Select text outside a field and away from braces.',
        'info'
      );
      return;
    }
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

  const savingContent = $derived(clipboardStore.savingContentIds.has(itemId));
  const t = $derived(i18n.t);
  const contentDraft = $derived(clipboardStore.contentDrafts[itemId]?.text ?? '');

  function cancelEditContent() {
    if (savingContent) return;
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
    clipboardStore.clearContentDraft(itemId);
    document.getElementById(SEARCH_INPUT_ID)?.focus({ preventScroll: true });
  }

  async function submit(useOnce: boolean) {
    if (savingContent || !contentDraft.trim()) return;
    const id = itemId;
    const draft = clipboardStore.contentDrafts[id];
    const current = () =>
      editor?.isConnected && itemId === id && clipboardStore.contentDrafts[id] === draft;
    clipboardStore.savingContentIds.add(id);
    try {
      if (useOnce) {
        if (!(await clipActions.useClip(item, clipActions.mode(), { draft: draft.text }))) return;
        onLearn('edit');
      } else await clipboardStore.updateClipContent(item, draft.text, current);
      const restoreFocus =
        current() && editor.closest('[data-row-editor]')?.contains(document.activeElement);
      if (clipboardStore.clearContentDraft(id, draft) && restoreFocus)
        document.getElementById(SEARCH_INPUT_ID)?.focus({ preventScroll: true });
    } catch (error) {
      toastStore.add(userError(error), 'error');
    } finally {
      clipboardStore.savingContentIds.delete(id);
    }
  }
</script>

<div data-row-editor class="flex h-full flex-col">
  <textarea
    bind:this={editor}
    aria-label={t.editContent}
    class="min-h-0 flex-1 resize-none bg-transparent px-[22px] pt-1 pb-5 text-[15px] leading-[1.7] text-foreground caret-[var(--pin-accent)] focus-visible:outline-none!"
    value={contentDraft}
    oninput={(event) => {
      clipboardStore.setContentDraft(itemId, event.currentTarget.value);
    }}
    {@attach (el) => {
      el.focus();
      return () => {
        if (document.activeElement === document.body)
          document.getElementById(SEARCH_INPUT_ID)?.focus({ preventScroll: true });
      };
    }}
    onkeydown={(event) => {
      if (event.isComposing || event.keyCode === 229) return;
      if (event.key === 'Escape') {
        event.preventDefault();
        cancelEditContent();
      } else if (quickbarAction(event) === 'oppositeAction') {
        event.preventDefault();
        if (!event.repeat) void submit(true);
      } else if (quickbarAction(event) === 'save') {
        event.preventDefault();
        void submit(false);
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
      onmousedown={(event) => event.preventDefault()}
      data-tip={t.save}
      data-tip-keys={quickbarLabel('save')}
      onclick={() => void submit(false)}
    >
      {t.save}
    </button>
    <button
      type="button"
      class="qb-go"
      disabled={savingContent || !contentDraft.trim()}
      onmousedown={(event) => event.preventDefault()}
      onclick={() => void submit(true)}
    >
      <span>{clipboardStore.autoPaste ? t.pasteOnce : t.copyOnce}</span>
      <kbd aria-hidden="true">{quickbarLabel('oppositeAction')}</kbd>
    </button>
  </footer>
</div>
