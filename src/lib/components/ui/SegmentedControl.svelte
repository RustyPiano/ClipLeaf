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
    onReselect,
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
    onReselect?: () => void;
    id?: string;
    labelledBy?: string;
    label?: string;
    disabled?: boolean;
    layout?: 'inline' | 'responsive-grid';
    class?: string;
  } = $props();

  let groupEl: HTMLDivElement;
  let indicator: HTMLSpanElement;
  const selectedIndex = $derived(options.findIndex((option) => option.value === value));
  let previousIndex = -1;

  function positionIndicator(index: number, slide: boolean) {
    indicator.hidden = index < 0;
    if (index < 0) return;
    const group = groupEl.getBoundingClientRect();
    const button = groupEl.querySelectorAll('button')[index].getBoundingClientRect();
    indicator.classList.toggle('sliding', slide);
    indicator.style.transform = `translate(${button.left - group.left}px, ${button.top - group.top}px)`;
    indicator.style.width = button.width + 'px';
    indicator.style.height = button.height + 'px';
  }

  $effect(() => {
    positionIndicator(selectedIndex, previousIndex >= 0 && previousIndex !== selectedIndex);
    previousIndex = selectedIndex;
  });

  $effect(() => {
    const observer = new ResizeObserver(() => positionIndicator(selectedIndex, false));
    observer.observe(groupEl);
    groupEl.querySelectorAll('button').forEach((button) => observer.observe(button));
    return () => observer.disconnect();
  });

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
    'relative rounded-lg bg-[var(--settings-segment-track)] p-0.5',
    layout === 'responsive-grid'
      ? 'grid grid-cols-2 gap-0.5 sm:inline-flex sm:items-center sm:gap-0'
      : 'inline-flex items-center',
    className,
  ]}
>
  <span
    bind:this={indicator}
    aria-hidden="true"
    class="pointer-events-none absolute left-0 top-0 rounded-[6px] bg-[var(--settings-segment-active)]"
    style:box-shadow="var(--settings-segment-shadow)"
  ></span>
  {#each options as option, index (option.value)}
    {@const selected = option.value === value}
    <button
      type="button"
      role="radio"
      aria-checked={selected}
      tabindex={selected || (selectedIndex < 0 && index === 0) ? 0 : -1}
      disabled={disabled || option.disabled}
      class={[
        'relative flex-1 rounded-[6px] px-2.5 py-[5px] text-center text-[13px] leading-normal max-[760px]:px-[7px] max-[760px]:text-[12px] whitespace-nowrap disabled:cursor-not-allowed disabled:opacity-45 sm:flex-initial',
        selected ? 'text-foreground' : 'text-muted-foreground hover:text-foreground',
      ]}
      onclick={() => {
        if (selected) onReselect?.();
        else onSelect(option.value);
      }}
      onkeydown={(event) => handleKeyDown(event, index)}
    >
      {option.label}
    </button>
  {/each}
</div>

<style>
  @media (prefers-reduced-motion: no-preference) {
    span:global(.sliding) {
      transition:
        transform var(--motion-base) var(--qb-ease),
        width var(--motion-base) var(--qb-ease);
    }
  }
</style>
