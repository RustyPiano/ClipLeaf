<script lang="ts">
  let {
    id,
    value = $bindable(0),
    onchange,
    min,
    max,
    step = 1,
    disabled = false,
    class: className = '',
  }: {
    id?: string;
    value: number;
    onchange: (value: number) => void;
    min: number;
    max: number;
    step?: number;
    disabled?: boolean;
    class?: string;
  } = $props();

  const pct = $derived(
    max > min ? Math.min(100, Math.max(0, ((value - min) / (max - min)) * 100)) : 0
  );
</script>

<input
  {id}
  type="range"
  {min}
  {max}
  {step}
  {disabled}
  bind:value
  onchange={(event) => onchange(event.currentTarget.valueAsNumber)}
  style="--slider-pct: {pct}%"
  class="settings-slider {className}"
/>
