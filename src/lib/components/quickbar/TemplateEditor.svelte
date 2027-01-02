<script lang="ts">
  import { quickbarLabel } from '$lib/utils/quickbar-shortcuts';
  import TemplateFields from './TemplateFields.svelte';
  import { growButton } from './grow-button';
  import { onMount, untrack } from 'svelte';
  import { clipActions, type TemplateForm } from '$lib/stores/clip-actions.svelte';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { i18n } from '$lib/i18n';
  import { emptyField, fillTemplate } from '$lib/utils/template';
  import { shortcutLabel } from '$lib/utils/shortcut';

  let { form, close }: { form: TemplateForm; close: () => void } = $props();
  let values = $state(untrack(() => [...form.values]));
  let fields: TemplateFields;
  let missing = $state<number>();
  const paste = $derived(form.mode === 'paste');
  const t = $derived(i18n.t);

  onMount(() => fields.focus(undefined, form.start));

  async function submit(opposite = false, literal = false) {
    if (!literal) {
      const field = emptyField(values, missing);
      if (field !== undefined) {
        missing = field;
        return;
      }
    }
    const mode = opposite ? (paste ? 'copy' : 'paste') : form.mode;
    const text = literal ? undefined : fillTemplate(form.template, values);
    const submitted = values;
    const id = form.item.id;
    const draft = form.draft === undefined ? undefined : clipboardStore.contentDrafts[id];
    const used =
      form.draft !== undefined
        ? await clipActions.useDraft(text ?? form.draft, mode)
        : await clipActions.useTemplate(form.item, mode, text);
    if (!used || submitted !== values) return;
    if (draft) clipboardStore.clearContentDraft(id, draft);
    if (fields) close();
  }
</script>

<div class="qb-fade-enter flex h-full min-w-0 flex-col text-foreground">
  <div class="min-h-0 flex-1 overflow-auto overscroll-contain px-[22px] py-5 text-[15px]">
    <TemplateFields
      bind:this={fields}
      {missing}
      onEdit={() => (missing = undefined)}
      template={form.template}
      initialValues={form.values}
      bind:values
      onSubmit={submit}
    />
  </div>
  <footer class="qb-takebar">
    <button
      type="button"
      class="qb-action mr-auto"
      data-tip={t.cancel}
      data-tip-keys="Esc"
      onclick={close}
      disabled={clipActions.isUsing}
    >
      {t.cancel}
    </button>
    <button
      type="button"
      class="qb-action"
      data-tip={paste ? t.copy : t.paste}
      data-tip-keys={quickbarLabel('oppositeAction')}
      onclick={() => submit(true)}
      disabled={clipActions.isUsing}
    >
      {paste ? t.copy : t.paste}
    </button>
    <button
      type="button"
      class="qb-go"
      {@attach growButton}
      onclick={() => submit()}
      disabled={clipActions.isUsing}
    >
      {paste ? t.paste : t.copy}<kbd>{shortcutLabel('Enter')}</kbd>
    </button>
  </footer>
</div>
