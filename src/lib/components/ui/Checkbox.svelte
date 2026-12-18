<script lang="ts">
  import { Check } from 'lucide-svelte';

  let {
    id,
    checked = $bindable(false),
    disabled = false,
    class: className = '',
  }: {
    id?: string;
    checked?: boolean;
    disabled?: boolean;
    class?: string;
  } = $props();
</script>

<span class="relative inline-flex h-4 w-4 shrink-0 items-center justify-center {className}">
  <input
    {id}
    type="checkbox"
    bind:checked
    {disabled}
    class="peer settings-no-press h-4 w-4 cursor-pointer appearance-none rounded-[5px] border border-input bg-[var(--settings-control-bg)] transition-colors hover:border-foreground/30 checked:border-primary checked:bg-primary disabled:cursor-not-allowed disabled:opacity-50"
  />
  <Check
    class="settings-check-icon pointer-events-none absolute h-3 w-3 text-primary-foreground opacity-0 transition-opacity peer-checked:opacity-100"
    aria-hidden="true"
  />
</span>
