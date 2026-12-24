<script lang="ts">
  import { untrack } from 'svelte';
  import { i18n } from '$lib/i18n';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { templateFits, type Template } from '$lib/utils/template';

  let {
    template,
    values = $bindable(),
    name,
    missing,
    onEdit,
    onSubmit,
  }: {
    template: Template;
    values: string[];
    name?: string;
    missing?: number;
    onEdit: () => void;
    onSubmit?: (opposite: boolean, literal: boolean) => void;
  } = $props();

  let root: HTMLParagraphElement;
  const fields = $derived(template.fields);
  const readOnly = $derived(
    fields.map((field, i) => !!field.automatic && untrack(() => !!values[i]))
  );
  const parts = $derived.by(() => {
    const occurrences = new Map<string, number>();
    return template.parts.map((part) => {
      if (part.field === undefined) return { part, key: part.start };
      const name = fields[part.field].name;
      const count = occurrences.get(name) ?? 0;
      occurrences.set(name, count + 1);
      return { part, key: name + ':' + count };
    });
  });
  const firstOccurrence = $derived.by(() => {
    const starts: number[] = [];
    for (const part of template.parts) {
      if (part.field !== undefined) starts[part.field] ??= part.start;
    }
    return starts;
  });
  function inputs() {
    return [...root.querySelectorAll('textarea')];
  }

  function select(input: HTMLTextAreaElement) {
    input.focus();
    input.select();
  }

  export function focus(field?: number, start?: number) {
    const list = inputs();
    const input =
      list.find((el) => Number(el.dataset.start) === start) ??
      list.find((el) => Number(el.dataset.field) === field) ??
      list[0];
    if (input) select(input);
  }

  $effect(() => {
    if (missing === undefined) return;
    focus(missing);
    untrack(() => toastStore.add(i18n.locale === 'zh-CN' ? '还有空没填' : 'Some fields are empty'));
  });

  function next(direction: 1 | -1) {
    const list = inputs();
    const current = list.findIndex((input) => input === document.activeElement);
    const input =
      direction < 0
        ? list
            .slice(0, current)
            .reverse()
            .find((input) => input.tabIndex === 0)
        : list.slice(current + 1).find((input) => input.tabIndex === 0);
    if (!input) return false;
    select(input);
    return true;
  }

  function handleKey(event: KeyboardEvent) {
    if (event.isComposing || event.keyCode === 229 || event.defaultPrevented) return;
    if (event.key === 'Tab') {
      if (next(event.shiftKey ? -1 : 1)) event.preventDefault();
    } else if (event.key === 'Enter' && !event.shiftKey) {
      event.preventDefault();
      if (event.repeat) return;
      const opposite = event.metaKey || event.ctrlKey;
      if (!opposite && !event.altKey && next(1)) return;
      onSubmit?.(opposite, event.altKey);
    }
  }
</script>

<p bind:this={root} class="fields">
  {#each parts as { part, key } (key)}{#if part.field === undefined}{part.text}{:else if readOnly[part.field]}<span
        class="automatic"
      >
        {values[part.field]}
      </span>{:else}{@const label = template.fields[part.field].name}<textarea
        aria-label={name ? name + ' · ' + label : label}
        placeholder={label}
        data-field={part.field}
        data-start={part.start}
        tabindex={part.start === firstOccurrence[part.field] ? 0 : -1}
        value={values[part.field]}
        onkeydown={handleKey}
        oninput={(event) => {
          const index = Number(event.currentTarget.dataset.field);
          const next = [...values];
          next[index] = event.currentTarget.value;
          if (!templateFits(template, next)) {
            event.currentTarget.value = values[index];
            toastStore.add(i18n.t.mergeTooLarge, 'error');
            return;
          }
          values[index] = next[index];
          onEdit();
        }}
        autocomplete="off"
        rows="1"
        style:width={Math.min(
          24,
          Array.from((values[part.field] || label).slice(0, 42)).reduce(
            (width, c) => width + (c.charCodeAt(0) > 255 ? 1 : 0.6),
            1.6
          )
        ) + 'em'}></textarea>{/if}{/each}
</p>

<style>
  .fields {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    line-height: 2.1;
    user-select: text;
  }
  .automatic {
    background: var(--qb-hover);
    border-radius: 5px;
    padding: 2px 5px;
  }
  textarea {
    display: inline-block;
    vertical-align: middle;
    max-width: 100%;
    min-width: 3em;
    min-height: 28px;
    max-height: 144px;
    field-sizing: content;
    resize: none;
    background: var(--qb-pick);
    line-height: 28px;
    font-size: 15px;
    padding: 0 6px;
    margin: 0 2px;
    border-radius: 6px;
  }
  textarea::placeholder {
    color: var(--muted-foreground);
  }
  textarea:focus {
    outline: 1.5px solid var(--pin-accent);
  }
</style>
