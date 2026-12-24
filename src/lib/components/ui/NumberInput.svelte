<script lang="ts">
  import type { FormEventHandler, KeyboardEventHandler } from 'svelte/elements';

  let {
    id,
    value,
    min,
    max,
    step,
    required = false,
    disabled = false,
    invalid = false,
    unit = '',
    describedBy,
    class: className = '',
    inputElement = $bindable(),
    oninput,
    onchange,
    onkeydown,
  }: {
    id?: string;
    value: number | string;
    min?: number | string;
    max?: number | string;
    step?: number | string;
    required?: boolean;
    disabled?: boolean;
    invalid?: boolean;
    unit?: string;
    describedBy?: string;
    class?: string;
    inputElement?: HTMLInputElement;
    oninput?: FormEventHandler<HTMLInputElement>;
    onchange?: FormEventHandler<HTMLInputElement>;
    onkeydown?: KeyboardEventHandler<HTMLInputElement>;
  } = $props();
  let draft = $state<string>();
</script>

<div
  class={[
    'inline-flex h-8 items-center rounded-lg border bg-[var(--settings-control-bg)] transition-colors',
    invalid
      ? 'border-destructive focus-within:ring-2 focus-within:ring-destructive/25'
      : 'border-input hover:border-foreground/25 focus-within:border-foreground/35 focus-within:ring-2 focus-within:ring-ring/25',
    disabled ? 'cursor-not-allowed opacity-50' : '',
    className,
  ]}
>
  <input
    bind:this={inputElement}
    {id}
    type="number"
    {min}
    {max}
    {step}
    {required}
    value={draft ?? (invalid ? inputElement?.value : value)}
    {disabled}
    aria-invalid={invalid}
    aria-describedby={describedBy}
    oninput={(event) => {
      draft = event.currentTarget.value;
      oninput?.(event);
    }}
    onchange={(event) => {
      draft = undefined;
      onchange?.(event);
    }}
    {onkeydown}
    class={[
      'settings-number settings-input-bare h-full min-w-0 flex-1 bg-transparent pl-2.5 text-right text-sm tabular-nums text-foreground focus:outline-none disabled:cursor-not-allowed',
      unit ? 'pr-1.5' : 'pr-2.5',
    ]}
  />
  {#if unit}
    <span class="shrink-0 select-none pr-2.5 text-xs text-muted-foreground">{unit}</span>
  {/if}
</div>
