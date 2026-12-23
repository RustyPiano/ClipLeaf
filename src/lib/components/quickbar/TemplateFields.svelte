<script lang="ts">
  import { untrack } from 'svelte';
  import { i18n } from '$lib/i18n';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { templateFits, type Template } from '$lib/utils/template';

  let {
    template,
    values = $bindable(),
    name,
    onSubmit,
  }: {
    template: Template;
    values: string[];
    name?: string;
    onSubmit?: (opposite: boolean, literal: boolean) => void;
  } = $props();

  let root: HTMLParagraphElement;
  let warned = false;
  const readOnly = untrack(() =>
    template.fields.map((field, i) => !!field.automatic && !!values[i])
  );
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

  export function warnEmpty() {
    const missing = inputs().find((input) => !input.value.trim());
    if (!missing || warned) return false;
    warned = true;
    select(missing);
    toastStore.add(i18n.locale === 'zh-CN' ? '还有空没填' : 'Some fields are empty');
    return true;
  }

  export function next(direction: 1 | -1) {
    const list = inputs();
    const current = list.findIndex((input) => input === document.activeElement);
    const seen = new Set(list.slice(0, current + 1).map((input) => input.dataset.field));
    const input =
      direction < 0
        ? list[current - 1]
        : list.slice(current + 1).find((input) => !seen.has(input.dataset.field));
    if (!input) return false;
    select(input);
    return true;
  }

  function key(event: KeyboardEvent) {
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
  {#each template.parts as part (part.start)}{#if part.field === undefined}{part.text}{:else if readOnly[part.field]}<span
        class="automatic"
      >
        {values[part.field]}
      </span>{:else}{@const label = template.fields[part.field].name}<textarea
        aria-label={name ? name + ' · ' + label : label}
        placeholder={label}
        data-field={part.field}
        data-start={part.start}
        bind:value={values[part.field]}
        onkeydown={key}
        oninput={(event) => {
          const index = Number(event.currentTarget.dataset.field);
          const next = [...values];
          next[index] = event.currentTarget.value;
          if (!templateFits(template, next)) {
            event.currentTarget.value = values[index];
            toastStore.add(i18n.t.mergeTooLarge, 'error');
          }
          warned = false;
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
