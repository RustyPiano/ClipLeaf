<script lang="ts" generics="Value">
  import type { HTMLInputAttributes } from 'svelte/elements';

  let {
    group = $bindable(),
    value,
    class: className,
    ...props
  }: Omit<HTMLInputAttributes, 'type' | 'value' | 'checked'> & {
    group?: Value;
    value: Value;
  } = $props();
</script>

<input
  type="radio"
  bind:group
  {value}
  class={[
    'settings-input-bare h-4 w-4 shrink-0 appearance-none rounded-full border border-muted-foreground/45 bg-[var(--settings-control-bg)] transition-[border-width,border-color] checked:border-[5px] checked:border-primary focus-visible:outline-none disabled:cursor-not-allowed',
    className,
  ]}
  {...props}
/>
