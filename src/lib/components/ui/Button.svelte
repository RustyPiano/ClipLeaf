<script lang="ts">
  import { Loader2 } from 'lucide-svelte';
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';

  type Props = Omit<HTMLButtonAttributes, 'class'> & {
    variant?: 'default' | 'secondary' | 'ghost' | 'destructive' | 'outline';
    size?: 'sm' | 'default' | 'icon';
    class?: string;
    pending?: boolean;
    children?: Snippet;
  };

  let {
    variant = 'default',
    size = 'default',
    class: className = '',
    pending,
    children,
    type = 'button',
    ...rest
  }: Props = $props();

  const variants = {
    default: 'bg-primary text-primary-foreground hover:bg-primary/90 shadow-sm',
    secondary: 'bg-secondary text-secondary-foreground hover:bg-secondary/80',
    ghost: 'hover:bg-accent hover:text-accent-foreground',
    destructive: 'bg-destructive text-destructive-foreground hover:bg-destructive/90 shadow-sm',
    outline: 'border border-input bg-background hover:bg-accent hover:text-accent-foreground',
  };

  const sizes = {
    default: 'h-9 px-4 py-2',
    sm: 'h-8 rounded-md px-3 text-xs',
    icon: 'h-9 w-9',
  };
</script>

<button
  class="pressable relative inline-flex items-center justify-center whitespace-nowrap rounded-md text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-50 {variants[
    variant
  ]} {sizes[size]} {className}"
  data-variant={variant}
  {type}
  {...rest}
>
  {#if pending === undefined}
    {@render children?.()}
  {:else}
    <span class={['label', { pending }]}>{@render children?.()}</span>
    <span class={['spinner', { pending }]} aria-hidden="true">
      <Loader2 class="h-3.5 w-3.5 animate-spin" />
    </span>
  {/if}
</button>

<style>
  .label,
  .spinner {
    display: inline-flex;
    align-items: center;
    gap: inherit;
    transition: opacity var(--motion-base) ease-out;
  }
  .label.pending,
  .spinner.pending {
    transition-delay: 150ms;
  }
  .spinner {
    position: absolute;
  }
  .label.pending,
  .spinner:not(.pending) {
    opacity: 0;
  }
</style>
