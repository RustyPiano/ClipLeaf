<script lang="ts">
  import type { HTMLInputAttributes } from 'svelte/elements';

  type Props = Omit<HTMLInputAttributes, 'class' | 'value'> & {
    value?: string;
    class?: string;
  };

  let { value = $bindable(''), class: className = '', ...rest }: Props = $props();
</script>

<input
  class="settings-input-bare flex h-8 w-full rounded-lg border border-input bg-[var(--settings-control-bg)] px-2.5 py-1 text-sm text-foreground transition-colors file:border-0 file:bg-transparent file:text-sm file:font-medium placeholder:text-muted-foreground/75 hover:border-foreground/25 focus-visible:border-foreground/35 focus-visible:ring-2 focus-visible:ring-ring/25 focus-visible:outline-none disabled:cursor-not-allowed disabled:opacity-50 {className}"
  bind:value
  {...rest}
/>
