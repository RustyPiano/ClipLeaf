<script lang="ts">
  import { quickbarAction } from '$lib/utils/quickbar-shortcuts';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { userError } from '$lib/utils/user-error';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { i18n } from '$lib/i18n';
  import { SEARCH_INPUT_ID } from '$lib/constants';
  import { Check, X } from 'lucide-svelte';
  import Button from '../ui/Button.svelte';

  let {
    itemId,
    suggested,
    onSaved,
    onLearn,
  }: {
    itemId: string;
    suggested: boolean;
    onSaved: (id: string, content: string) => void;
    onLearn: (key: 'edit') => void;
  } = $props();

  let savingContent = $state(false);
  const t = $derived(i18n.t);
  const contentDraft = $derived(clipboardStore.contentDrafts[itemId] ?? '');

  function finishEdit(id: string) {
    clipboardStore.clearContentDraft(id);
    if (clipboardStore.editingClipId === id) clipboardStore.editingClipId = null;
  }

  function cancelEditContent() {
    finishEdit(itemId);
    document.getElementById(SEARCH_INPUT_ID)?.focus({ preventScroll: true });
  }

  async function useDraftOnce() {
    if (savingContent || !contentDraft.trim()) return;
    const id = itemId;
    savingContent = true;
    try {
      if (await clipActions.useDraft(contentDraft)) {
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
      await clipboardStore.updateClipContent(targetId, nextContent);
      finishEdit(targetId);
      onSaved(targetId, nextContent);
      document.getElementById(SEARCH_INPUT_ID)?.focus({ preventScroll: true });
    } catch (error) {
      toastStore.add(userError(error), 'error');
    } finally {
      savingContent = false;
    }
  }
</script>

<div data-row-editor class="flex h-full flex-col gap-2">
  <textarea
    aria-label={t.editContent}
    class="min-h-[180px] flex-1 resize-none rounded-md border border-input bg-background p-3 font-mono text-xs leading-relaxed text-foreground focus-visible:outline-none"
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
        void saveContent();
      }
    }}></textarea>
  <div class="flex flex-wrap justify-end gap-1.5">
    <Button variant="ghost" size="sm" disabled={savingContent} onclick={cancelEditContent}>
      <X class="mr-1 h-3.5 w-3.5" />{t.cancel}
    </Button>
    <Button
      size="sm"
      variant="outline"
      disabled={savingContent || !contentDraft.trim()}
      onclick={() => void saveContent()}
    >
      <Check class="mr-1 h-3.5 w-3.5" />{t.save}
    </Button>
    <Button
      size="sm"
      class={suggested ? 'ring-2 ring-primary/25 ring-offset-2 ring-offset-card' : ''}
      disabled={savingContent || !contentDraft.trim()}
      onclick={() => void useDraftOnce()}
    >
      {clipboardStore.autoPaste ? t.pasteOnce : t.copyOnce}
    </Button>
  </div>
</div>
