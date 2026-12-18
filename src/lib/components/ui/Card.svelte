<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLAttributes } from 'svelte/elements';

  type Props = Omit<HTMLAttributes<HTMLDivElement>, 'class'> & {
    class?: string;
    children?: Snippet;
  };

  let { class: className = '', children, ...rest }: Props = $props();
</script>

<div
  class="rounded-xl border border-border bg-card text-card-foreground {className}"
  style:box-shadow="var(--settings-card-shadow)"
  {...rest}
>
  {@render children?.()}
</div>
