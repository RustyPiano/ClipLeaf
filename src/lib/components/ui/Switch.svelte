<script lang="ts">
  import type { HTMLInputAttributes } from 'svelte/elements';

  type Props = Omit<HTMLInputAttributes, 'class' | 'checked' | 'type'> & {
    checked?: boolean;
    class?: string;
  };

  let { checked = $bindable(false), class: className = '', ...rest }: Props = $props();
</script>

<input
  type="checkbox"
  role="switch"
  bind:checked
  class="relative h-6 w-10 shrink-0 cursor-pointer appearance-none rounded-full transition-colors duration-(--motion-base) disabled:cursor-not-allowed disabled:opacity-50
         before:content-[''] before:absolute before:top-[3px] before:left-[3px] before:h-[18px] before:w-[18px] before:rounded-full before:bg-white before:shadow-[0_1px_2px_rgb(0_0_0_/_0.22)] before:transition-transform before:duration-(--motion-base)
         checked:before:translate-x-4 checked:shadow-none shadow-[inset_0_0_0_1px_var(--muted-foreground)] {className}"
  style:background-color={checked ? 'var(--primary)' : 'var(--settings-switch-off)'}
  {...rest}
/>
