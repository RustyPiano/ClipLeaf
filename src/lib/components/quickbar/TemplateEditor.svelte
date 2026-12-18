<script lang="ts">
  import { quickbarAction, quickbarLabel } from '$lib/utils/quickbar-shortcuts';
  import { onMount, untrack } from 'svelte';
  import { clipActions, type TemplateForm } from '$lib/stores/clip-actions.svelte';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { i18n } from '$lib/i18n';
  import { fillTemplate } from '$lib/utils/template';
  import { shortcutLabel } from '$lib/utils/shortcut';
  import Button from '../ui/Button.svelte';

  let { form, close }: { form: TemplateForm; close: () => void } = $props();
  let values = $state(untrack(() => [...form.values]));
  const empty = untrack(() => form.values.flatMap((value, index) => (value ? [] : [index])));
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
      submit(opposite, action === 'pasteFormat' || (opposite && event.altKey));
    }
  }
</script>

<div class="qb-fade-enter flex h-full min-w-0 flex-col text-foreground">
  <div class="flex min-h-0 flex-1 flex-col px-4 py-3">
    <p
      class="mb-3 max-h-[42%] shrink-0 overflow-auto overscroll-contain whitespace-pre-wrap text-[13px] leading-relaxed [overflow-wrap:anywhere] select-text"
    >
      {#each form.template.parts as part, index (index)}{#if part.field === undefined}{part.text}{:else}<span
            class="rounded bg-primary/10 text-primary"
          >
            {values[part.field] || form.template.fields[part.field].name}
          </span>{/if}{/each}
    </p>
    <div
      class="-mx-1 min-h-0 space-y-3 overflow-auto overscroll-contain border-t border-border px-1 pt-3 pb-1"
    >
      {#each empty as field, index (field)}
        <label class="block text-xs font-medium [overflow-wrap:anywhere]">
          {form.template.fields[field].name}
          <textarea
            bind:this={inputs[index]}
            bind:value={values[field]}
            rows="1"
            autocomplete="off"
            class="mt-1.5 block max-h-32 min-h-8 w-full resize-none rounded-md border border-input bg-background px-2.5 py-1.5 text-[13px] font-normal leading-5 outline-none focus:border-ring focus:ring-2 focus:ring-ring/15 [field-sizing:content]"
          ></textarea>
        </label>
      {/each}
    </div>
  </div>
  <footer
    class="flex flex-none items-center justify-between gap-2 border-t border-border px-3 py-2"
  >
    <Button
      variant="ghost"
      size="sm"
      title={t.cancel + ' · Esc'}
      onclick={close}
      disabled={clipActions.isUsing}
    >
      {t.cancel}
    </Button>
    <div class="flex items-center gap-1">
      <Button
        variant="ghost"
        size="sm"
        title={(paste ? t.copy : t.paste) + ' · ' + quickbarLabel('oppositeAction')}
        onclick={() => submit(true)}
        disabled={clipActions.isUsing}
      >
        {paste ? t.copy : t.paste}
      </Button>
      <Button
        size="sm"
        class="h-7 gap-1.5"
        title={(paste ? t.paste : t.copy) + ' · ' + shortcutLabel('Enter')}
        onclick={() => submit()}
        disabled={clipActions.isUsing}
      >
        {paste ? t.paste : t.copy}
        <span class="text-[10px] opacity-65">{shortcutLabel('Enter')}</span>
      </Button>
    </div>
  </footer>
</div>
