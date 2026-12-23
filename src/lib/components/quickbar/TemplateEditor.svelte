<script lang="ts">
  import { quickbarAction, quickbarLabel } from '$lib/utils/quickbar-shortcuts';
  import { onMount, untrack } from 'svelte';
  import { clipActions, type TemplateForm } from '$lib/stores/clip-actions.svelte';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { i18n } from '$lib/i18n';
  import { fillTemplate } from '$lib/utils/template';
  import { shortcutLabel } from '$lib/utils/shortcut';

  let { form, close }: { form: TemplateForm; close: () => void } = $props();
  let values = $state(untrack(() => [...form.values]));
  const inputsByStart = untrack(() => {
    const positions = new Map<number, number>();
    const fields = new Set<number>();
    for (const { field, start } of form.template.parts) {
      if (field === undefined || form.values[field] || fields.has(field)) continue;
      positions.set(start, fields.size);
      fields.add(field);
    }
    return positions;
  });
  let inputs = $state<HTMLTextAreaElement[]>([]);
  const paste = $derived((form.mode === 'default') === clipboardStore.autoPaste);
  const t = $derived(i18n.t);

  onMount(() => inputs[0].focus({ preventScroll: true }));

  function submit(opposite = false, literal = false) {
    const mode = opposite ? (form.mode === 'default' ? 'opposite' : 'default') : form.mode;
    void clipActions.useTemplate(
      form.item,
      mode,
      literal ? undefined : fillTemplate(form.template, values)
    );
  }

  export function handleKey(event: KeyboardEvent) {
    if (event.isComposing || event.keyCode === 229) return;
    if (event.key === 'Escape') {
      event.preventDefault();
      if (!clipActions.isUsing) close();
    } else if (event.key === 'Tab') {
      event.preventDefault();
      const index = inputs.indexOf(document.activeElement as HTMLTextAreaElement);
      inputs[(index + (event.shiftKey ? -1 : 1) + inputs.length) % inputs.length].focus();
    } else if (event.key === 'Enter' && !event.shiftKey) {
      event.preventDefault();
      if (event.repeat) return;
      const action = quickbarAction(event);
      const opposite = action === 'oppositeAction';
      const index = inputs.indexOf(document.activeElement as HTMLTextAreaElement);
      if (index >= 0 && index < inputs.length - 1 && !opposite && !event.altKey)
        return inputs[index + 1].focus();
      submit(opposite, action === 'pasteFormat' || (opposite && event.altKey));
    }
  }
</script>

<div class="qb-fade-enter flex h-full min-w-0 flex-col text-foreground">
  <p
    class="min-h-0 flex-1 overflow-auto overscroll-contain whitespace-pre-wrap px-[22px] py-5 text-base leading-[2.2] [overflow-wrap:anywhere] select-text"
  >
    {#each form.template.parts as part (part.start)}{#if part.field === undefined}{part.text}{:else if inputsByStart.has(part.start)}<textarea
          aria-label={form.template.fields[part.field].name}
          placeholder={form.template.fields[part.field].name}
          bind:this={inputs[inputsByStart.get(part.start)!]}
          bind:value={values[part.field]}
          autocomplete="off"
          rows="1"
          class="max-h-36 min-h-7 w-auto max-w-full min-w-14 resize-none rounded-md bg-[var(--qb-pick)] px-1.5 align-middle leading-7 outline-none [field-sizing:content] placeholder:text-[var(--pin-accent)]"
        ></textarea>{:else}<span class="rounded-md bg-[var(--qb-hover)] px-1.5 py-1">
          {values[part.field] || form.template.fields[part.field].name}
        </span>{/if}{/each}
  </p>
  <footer class="qb-takebar">
    <button
      type="button"
      class="qb-action mr-auto"
      title={t.cancel + ' · Esc'}
      onclick={close}
      disabled={clipActions.isUsing}
    >
      {t.cancel}
    </button>
    <button
      type="button"
      class="qb-action"
      title={(paste ? t.copy : t.paste) + ' · ' + quickbarLabel('oppositeAction')}
      onclick={() => submit(true)}
      disabled={clipActions.isUsing}
    >
      {paste ? t.copy : t.paste}
    </button>
    <button type="button" class="qb-go" onclick={() => submit()} disabled={clipActions.isUsing}>
      {paste ? t.paste : t.copy}<kbd>{shortcutLabel('Enter')}</kbd>
    </button>
  </footer>
</div>
