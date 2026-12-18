<script lang="ts">
  import { onMount, onDestroy, tick, type Snippet } from 'svelte';
  import { Check, ChevronRight, Search } from 'lucide-svelte';
  import { matchesAction, type Action, type MenuEntry } from '$lib/actions';
  import { actionIcons } from './quickbar/action-icons';
  import { i18n } from '$lib/i18n';
  import { quickbarLabels } from '$lib/i18n/quickbar';
  import { shortcutLabel } from '$lib/utils/shortcut';

  let {
    groups,
    position,
    close,
    execute,
    label,
    shortcuts,
    status,
  }: {
    groups: MenuEntry[][];
    position: {
      x: number;
      y: number;
      anchor?: string;
      above?: boolean;
      search?: boolean;
      keyboard?: boolean;
    };
    close: () => void;
    execute: (action: Action) => void;
    label: string;
    shortcuts?: Snippet;
    status?: string;
  } = $props();

  let root: HTMLDivElement;
  let input: HTMLInputElement | undefined = $state();
  let scroller: HTMLDivElement;
  let query = $state('');
  let composing = false;
  let selected = $state<string>();
  let parent = $state<string>();
  let childTop = $state(0);
  let pointerX = 0;
  let timer: ReturnType<typeof setTimeout>;
  let width = $state(0);
  let height = $state(0);
  let childHeight = $state(0);
  let viewportWidth = $state(window.innerWidth);
  let viewportHeight = $state(window.innerHeight);
  const left = $derived(
    Math.max(
      6,
      Math.min(
        position.x - (position.anchor && position.anchor !== 'selection' ? width : 0),
        viewportWidth - width - 6
      )
    )
  );
  const top = $derived(
    Math.max(6, Math.min(position.y - (position.above ? height : 0), viewportHeight - height - 6))
  );
  const roomRight = $derived(viewportWidth - left - width - 8);
  const roomLeft = $derived(left - 8);
  const right = $derived(roomRight >= width || (roomLeft < width && roomRight >= roomLeft));
  const childWidth = $derived(Math.min(width, Math.max(160, right ? roomRight : roomLeft)));
  const childLeft = $derived(
    right
      ? Math.min(left + width + 2, viewportWidth - childWidth - 6)
      : Math.max(6, left - childWidth - 2)
  );
  const visible = $derived.by(() => {
    if (!query.trim()) return groups;
    const matches = groups.flat().flatMap((entry) => {
      if (!('children' in entry)) return matchesAction(entry, query) ? [entry] : [];
      if (matchesAction(entry, query)) return entry.children;
      return entry.children.filter((action) => matchesAction(action, query));
    });
    return matches.length ? [matches] : [];
  });
  const entries = $derived(visible.flat());
  const branch = $derived(entries.find((entry) => entry.id === parent));
  const children = $derived(branch && 'children' in branch ? branch.children : undefined);
  const options = $derived(
    (children?.length && selected !== parent ? children : entries).filter(
      (entry) => !entry.disabled
    )
  );
  const startAtFirst = $derived(!!(position.search || position.keyboard || parent));
  const current = $derived(
    options.find((entry) => entry.id === selected) ?? (startAtFirst ? options[0] : undefined)
  );
  const activeId = $derived(current ? 'action-' + current.id : undefined);
  const searchLabel = $derived(quickbarLabels[i18n.locale].searchActions);

  onMount(() => {
    (input ?? root).focus({ preventScroll: true });
  });
  onDestroy(() => clearTimeout(timer));

  function collapse() {
    clearTimeout(timer);
    selected = parent;
    parent = undefined;
  }

  function expand(entry: MenuEntry, enter = true) {
    clearTimeout(timer);
    if (!('children' in entry)) return;
    const button = document.getElementById('action-' + entry.id);
    if (!button) return;
    childTop = button.getBoundingClientRect().top - 6;
    parent = entry.id;
    selected = enter ? (entry.children[0]?.id ?? parent) : parent;
  }

  function activate(entry: MenuEntry) {
    if (entry.disabled || root.closest('[inert]')) return;
    if ('children' in entry) return expand(entry);
    close();
    execute(entry);
  }

  function hover(event: PointerEvent, entry: MenuEntry, sub: boolean) {
    clearTimeout(timer);
    const dx = event.clientX - pointerX;
    pointerX = event.clientX;
    if (sub) {
      selected = entry.id;
      return;
    }
    if (entry.disabled) return;
    if (entry.id === parent) {
      selected = entry.id;
      return;
    }
    function move() {
      parent = undefined;
      selected = entry.id;
      if ('children' in entry) timer = setTimeout(() => expand(entry, false), 140);
    }
    if (parent && (right ? dx > 0 : dx < 0)) timer = setTimeout(move, 140);
    else move();
  }

  function filter() {
    collapse();
    selected = undefined;
    query = input!.value;
    scroller.scrollTop = 0;
  }

  function keydown(event: KeyboardEvent) {
    if (composing || event.isComposing || event.keyCode === 229 || root.closest('[inert]')) return;
    const key = event.key;
    if (key === 'Escape' || (parent && key === 'ArrowLeft')) {
      if (parent) collapse();
      else close();
    } else if (key === 'Tab') close();
    else if (key === 'Enter' || (!input && key === ' ')) {
      if (!event.repeat && current) activate(current);
    } else if (key === 'ArrowRight' && current && 'children' in current) expand(current);
    else if (['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(key)) {
      clearTimeout(timer);
      if (parent && selected === parent) collapse();
      if (!options.length) return;
      let index = current ? options.indexOf(current) : -1;
      if (key === 'Home') index = 0;
      else if (key === 'End') index = options.length - 1;
      else if (index < 0) index = key === 'ArrowUp' ? options.length - 1 : 0;
      else index = (index + (key === 'ArrowUp' ? -1 : 1) + options.length) % options.length;
      selected = options[index].id;
      void tick().then(
        () => activeId && document.getElementById(activeId)?.scrollIntoView({ block: 'nearest' })
      );
    } else return;
    event.preventDefault();
    event.stopPropagation();
  }
</script>

<svelte:window
  onresize={() => {
    viewportWidth = window.innerWidth;
    viewportHeight = window.innerHeight;
    if (parent) collapse();
  }}
/>
{#snippet row(entry: MenuEntry, sub = false)}
  {@const Icon = actionIcons[entry.id]}
  {@const active = current?.id === entry.id}
  {@const nested = 'children' in entry}
  <button
    type="button"
    role="menuitem"
    tabindex="-1"
    id={'action-' + entry.id}
    disabled={entry.disabled}
    aria-haspopup={nested ? 'menu' : undefined}
    aria-expanded={nested ? parent === entry.id : undefined}
    aria-controls={parent === entry.id ? 'submenu' : undefined}
    data-active={active}
    title={entry.label}
    aria-label={entry.label}
    class="flex h-7 w-full items-center gap-2 rounded-md px-2 text-left text-xs disabled:opacity-45"
    class:bg-accent={active}
    class:text-destructive={entry.id === 'delete'}
    onpointermove={(event) => hover(event, entry, sub)}
    onmousedown={(event) => event.preventDefault()}
    onclick={() => activate(entry)}
  >
    {#if Icon}
      <Icon class="h-3.5 w-3.5 shrink-0 opacity-80" strokeWidth={1.7} />
    {:else}
      <span aria-hidden="true" class="w-3.5 shrink-0"></span>
    {/if}
    <span class="min-w-0 flex-1 truncate">{entry.label}</span>
    {#if nested}<ChevronRight class="h-3.5 w-3.5 shrink-0" />
    {:else if entry.checked}<Check class="h-3.5 w-3.5" />
    {:else if entry.shortcut}<span class="shrink-0 text-[11px] opacity-65">
        {shortcutLabel(entry.shortcut)}
      </span>{/if}
  </button>
{/snippet}

<div
  bind:this={root}
  role="menu"
  aria-label={label}
  aria-owns={children ? 'submenu' : undefined}
  tabindex="-1"
  aria-activedescendant={input ? undefined : activeId}
  bind:offsetWidth={width}
  bind:offsetHeight={height}
  class="qb-popover-panel fixed z-50 flex flex-col rounded-xl border bg-card p-1.5 text-card-foreground shadow-lg"
  style:left={left + 'px'}
  style:top={top + 'px'}
  onkeydown={keydown}
  onpointerleave={() => {
    if (!startAtFirst) selected = undefined;
  }}
>
  {#if position.search}
    <label class="mb-1 flex h-8 shrink-0 items-center gap-2 border-b px-2 text-muted-foreground">
      <Search class="h-3.5 w-3.5 shrink-0" strokeWidth={1.7} />
      <input
        bind:this={input}
        class="qb-search h-full min-w-0 flex-1 text-xs text-foreground"
        placeholder={searchLabel}
        aria-label={searchLabel}
        role="combobox"
        aria-haspopup="menu"
        aria-expanded="true"
        aria-controls={children ? 'menu-entries submenu' : 'menu-entries'}
        aria-activedescendant={activeId}
        oninput={() => {
          if (!composing) filter();
        }}
        oncompositionstart={() => (composing = true)}
        oncompositionend={() => {
          composing = false;
          filter();
        }}
      />
    </label>
  {/if}
  <div
    id="menu-entries"
    bind:this={scroller}
    class="min-h-0 overflow-y-auto overscroll-contain"
    onscroll={() => {
      if (parent) collapse();
    }}
  >
    {#each visible as group, index (group[0].id)}
      {#if index}<hr class="my-1" />{/if}
      {#each group as entry (entry.id)}{@render row(entry)}{/each}
    {/each}
    {#if status || !visible.length}<p
        role="status"
        class="p-2 text-center text-xs text-muted-foreground"
      >
        {status || i18n.t.noSearchResults}
      </p>{/if}
  </div>
</div>
{#if branch && children}
  <div
    role="menu"
    id="submenu"
    tabindex="-1"
    aria-label={branch.label}
    style:width={childWidth + 'px'}
    bind:offsetHeight={childHeight}
    class="qb-popover-panel fixed z-50 overflow-y-auto overscroll-contain rounded-xl border bg-card p-1.5 text-card-foreground shadow-lg"
    style:left={childLeft + 'px'}
    style:top={Math.max(6, Math.min(childTop, viewportHeight - childHeight - 6)) + 'px'}
    onpointermove={(event) => {
      pointerX = event.clientX;
      clearTimeout(timer);
    }}
  >
    {#if branch.id === 'shortcuts' && shortcuts}{@render shortcuts()}
    {:else}{#each children as child (child.id)}{@render row(child, true)}{/each}{/if}
  </div>
{/if}

<style>
  .qb-popover-panel {
    width: min(16rem, calc(100vw - 12px));
    max-width: calc(100vw - 12px);
    max-height: calc(100vh - 12px);
    outline: none;
  }
  .qb-popover-panel button[role='menuitem']:focus-visible {
    outline: none;
  }
</style>
