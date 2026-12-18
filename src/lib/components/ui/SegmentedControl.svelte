<script lang="ts" module>
  export interface SegmentOption<V extends string | number> {
    value: V;
    label: string;
    disabled?: boolean;
  }
</script>

<script lang="ts" generics="T extends string | number">
  let {
    options,
    value,
    onSelect,
    id,
    labelledBy,
    label,
    disabled = false,
    layout = 'inline',
    class: className = '',
  }: {
    options: readonly SegmentOption<T>[];
    value: T;
    onSelect: (value: T) => void;
    id?: string;
    labelledBy?: string;
    label?: string;
    disabled?: boolean;
    layout?: 'inline' | 'responsive-grid';
    class?: string;
  } = $props();

  let groupEl: HTMLDivElement;

  const hasMatch = $derived(options.some((opt) => opt.value === value));

  function handleKeyDown(event: KeyboardEvent, currentIndex: number) {
    const keys = ['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End'];
    if (!keys.includes(event.key)) return;
    const enabledIndices = options
      .map((opt, idx) => (!disabled && !opt.disabled ? idx : -1))
      .filter((idx) => idx >= 0);
    if (!enabledIndices.length) return;
    event.preventDefault();
    const pos = enabledIndices.indexOf(currentIndex);
    let nextIndex: number;
    if (event.key === 'Home') {
      nextIndex = enabledIndices[0];
    } else if (event.key === 'End') {
      nextIndex = enabledIndices[enabledIndices.length - 1];
    } else if (event.key === 'ArrowRight' || event.key === 'ArrowDown') {
      nextIndex = enabledIndices[(pos + 1) % enabledIndices.length];
    } else {
      nextIndex = enabledIndices[(pos - 1 + enabledIndices.length) % enabledIndices.length];
    }
    const target = options[nextIndex];
    onSelect(target.value);
    const buttons = groupEl?.querySelectorAll<HTMLButtonElement>('[role="radio"]');
    buttons?.[nextIndex]?.focus();
  }
</script>

<div
  bind:this={groupEl}
  {id}
  role="radiogroup"
  aria-labelledby={labelledBy}
  aria-label={label}
  class={[
    'rounded-lg bg-[var(--settings-segment-track)] p-0.5',
    layout === 'responsive-grid'
      ? 'grid grid-cols-2 gap-0.5 sm:inline-flex sm:items-center sm:gap-0'
      : 'inline-flex items-center',
    className,
  ]}
>
  {#each options as option, index (option.value)}
    {@const selected = option.value === value}
    <button
      type="button"
      role="radio"
      aria-checked={selected}
      tabindex={selected || (!hasMatch && index === 0) ? 0 : -1}
      disabled={disabled || option.disabled}
      style:box-shadow={selected ? 'var(--settings-segment-shadow)' : undefined}
      class={[
        'settings-no-press flex-1 rounded-[6px] px-2.5 py-1 text-center text-xs font-medium whitespace-nowrap transition-[color,background-color] duration-150 disabled:cursor-not-allowed disabled:opacity-45 sm:flex-initial',
        selected
          ? 'bg-[var(--settings-segment-active)] text-foreground'
          : 'text-muted-foreground hover:text-foreground',
      ]}
      onclick={() => {
        if (!selected) onSelect(option.value);
      }}
      onkeydown={(event) => handleKeyDown(event, index)}
    >
      {option.label}
    </button>
  {/each}
</div>
