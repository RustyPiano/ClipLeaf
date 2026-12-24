<script lang="ts">
  import { Monitor, Smartphone, Tablet } from 'lucide-svelte';
  import type { ClipItem } from '$lib/types';

  let { item }: { item: ClipItem } = $props();
  const Icon = $derived(
    !item.fromPhone ? Monitor : item.sourceDevice === 'iPad' ? Tablet : Smartphone
  );
</script>

<Icon size={14} class="shrink-0" aria-hidden="true" />
