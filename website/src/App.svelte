<script lang="ts">
  import {
    ArrowUpRight,
    Copy,
    Download,
    FileText,
    Globe,
    Moon,
    Play,
    Search,
    Star,
    Sun,
  } from 'lucide-svelte';
  import BrandMark from './components/BrandMark.svelte';
  import InstallDialog from './components/InstallDialog.svelte';
  import PlainPasteShowcase from './components/PlainPasteShowcase.svelte';
  import QuickBarSandbox from './components/QuickBarSandbox.svelte';
  import {
    COPY,
    DOWNLOADS,
    RELEASES_URL,
    REPO_URL,
    SITE_URL,
    createInitialClips,
    detectMacArchitecture,
    detectMobile,
    detectOs,
    splitPhrases,
    type Locale,
    type OsKind,
  } from './lib/i18n';
  import { HTML_LANG, PAGE_PATH } from './lib/seo';
  import { themeStore, type ResolvedTheme } from './lib/theme.svelte';

  interface Props {
    locale: Locale;
  }

  let { locale }: Props = $props();
  let otherLocale = $derived<Locale>(locale === 'zh' ? 'en' : 'zh');
  const initialOs = detectOs();
  const isMobile = detectMobile();

  let detectedOs = $state<OsKind | null>(initialOs);
  let dialogOpenSignal = $state(0);
  let dialogAfterDownload = $state(false);
  let swatchToast = $state<string | null>(null);
  let swatchTimer: ReturnType<typeof setTimeout> | null = null;
  let mobileLinkStatus = $state<string | null>(null);
  const brewCommand = 'brew install --cask rustypiano/tap/clipleaf';
  let brewStatus = $state('');
  let sandbox = $state<ReturnType<typeof QuickBarSandbox> | null>(null);
  let fullDemo = $state(false);
  const videoPath = $derived(`/demo/clipleaf-${fullDemo ? 'full-' : ''}${locale}`);

  let copy = $derived(COPY[locale]);
  let primaryDownload = $derived(detectedOs ? DOWNLOADS[detectedOs] : null);
  let otherMac = $derived<OsKind | null>(
    detectedOs === 'mac-arm' ? 'mac-x64' : detectedOs === 'mac-x64' ? 'mac-arm' : null
  );
  let previewRows = $derived(createInitialClips(locale).slice(0, 3));
  let osOrder: OsKind[] = ['mac-arm', 'mac-x64', 'win', 'linux'];

  const themePreview = {
    paper: {
      stage: '#f5f5f7',
      surface: '#ffffff',
      subtle: '#f2f2f5',
      ink: '#181818',
      muted: '#6a6a6a',
      hairline: 'rgba(24, 24, 24, 0.08)',
      accent: '#d97706',
    },
    ink: {
      stage: '#161619',
      surface: '#1c1c20',
      subtle: '#232328',
      ink: '#f2f2f4',
      muted: '#94949c',
      hairline: 'rgba(255, 255, 255, 0.085)',
      accent: '#f59e0b',
    },
    petal: {
      stage: '#f5ebee',
      surface: '#ffffff',
      subtle: '#f4eaed',
      ink: '#24181d',
      muted: '#725d65',
      hairline: 'rgba(110, 50, 72, 0.09)',
      accent: '#9f3c5c',
    },
  };

  if (initialOs === 'mac-arm') {
    void detectMacArchitecture().then((os) => {
      detectedOs = os;
    });
  }

  const swatches = [
    { hex: '#181818', rgb: 'rgb(24, 24, 24)', label: 'Ink' },
    { hex: '#D97706', rgb: 'rgb(217, 119, 6)', label: 'Amber' },
    { hex: '#9F3C5C', rgb: 'rgb(159, 60, 92)', label: 'Petal' },
  ];

  $effect(() => {
    return themeStore.init();
  });

  function selectTheme(next: ResolvedTheme, origin: HTMLElement): void {
    themeStore.set(next, origin);
  }

  function openMacGuide(): void {
    dialogAfterDownload = false;
    dialogOpenSignal += 1;
  }

  function handleDownload(os: OsKind): void {
    if (os !== 'mac-arm' && os !== 'mac-x64') return;
    dialogAfterDownload = true;
    dialogOpenSignal += 1;
  }

  async function copySiteLink(): Promise<void> {
    if (!navigator.clipboard?.writeText) {
      mobileLinkStatus = copy.mobileLinkFailed(SITE_URL);
      return;
    }
    try {
      await navigator.clipboard.writeText(SITE_URL);
      mobileLinkStatus = copy.mobileLinkCopied;
    } catch {
      mobileLinkStatus = copy.mobileLinkFailed(SITE_URL);
    }
  }

  async function copyBrewCommand(): Promise<void> {
    try {
      await navigator.clipboard.writeText(brewCommand);
      brewStatus = copy.commandCopied;
    } catch {
      brewStatus = copy.copyCommandManually;
    }
  }

  async function copySwatch(hex: string, origin: HTMLElement): Promise<void> {
    if (swatchTimer) clearTimeout(swatchTimer);
    if (!navigator.clipboard?.writeText) {
      swatchToast = copy.sandboxCopyFailedToast(hex);
    } else {
      try {
        await navigator.clipboard.writeText(hex);
        swatchToast = copy.sandboxCopiedToast(hex);
        sandbox?.capture(hex, origin.getBoundingClientRect());
      } catch {
        swatchToast = copy.sandboxCopyFailedToast(hex);
      }
    }
    swatchTimer = setTimeout(() => {
      swatchToast = null;
    }, 2400);
  }
</script>

<div class="min-h-screen">
  <header class="site-header sticky top-0 z-30 backdrop-blur-md">
    <div class="mx-auto flex h-16 max-w-6xl items-center justify-between gap-4 px-4 sm:px-6">
      <a href="#top" class="flex items-center gap-2.5 text-[var(--ink)]">
        <BrandMark size={24} />
        <span class="text-[15px] font-semibold tracking-tight">ClipLeaf</span>
      </a>

      <div class="flex items-center gap-2">
        <div
          class="flex items-center gap-0.5 rounded-full bg-[var(--stage-bg)] p-1 text-xs"
          role="group"
          aria-label="Theme"
        >
          <button
            type="button"
            onclick={(event) => selectTheme('paper', event.currentTarget)}
            aria-label={copy.themePaper}
            aria-pressed={themeStore.resolved === 'paper'}
            class={[
              'inline-flex items-center gap-1 rounded-full px-2.5 py-1 transition',
              themeStore.resolved === 'paper'
                ? 'bg-[var(--surface)] font-medium text-[var(--ink)] shadow-2xs'
                : 'text-[var(--ink-muted)] hover:text-[var(--ink)]',
            ]}
          >
            <Sun class="h-3.5 w-3.5" strokeWidth={1.6} aria-hidden="true" />
            <span class="hidden sm:inline" aria-hidden="true">{copy.themePaper}</span>
          </button>
          <button
            type="button"
            onclick={(event) => selectTheme('ink', event.currentTarget)}
            aria-label={copy.themeInk}
            aria-pressed={themeStore.resolved === 'ink'}
            class={[
              'inline-flex items-center gap-1 rounded-full px-2.5 py-1 transition',
              themeStore.resolved === 'ink'
                ? 'bg-[var(--surface)] font-medium text-[var(--ink)] shadow-2xs'
                : 'text-[var(--ink-muted)] hover:text-[var(--ink)]',
            ]}
          >
            <Moon class="h-3.5 w-3.5" strokeWidth={1.6} aria-hidden="true" />
            <span class="hidden sm:inline" aria-hidden="true">{copy.themeInk}</span>
          </button>
          <button
            type="button"
            onclick={(event) => selectTheme('petal', event.currentTarget)}
            aria-label={copy.themePetal}
            aria-pressed={themeStore.resolved === 'petal'}
            class={[
              'inline-flex items-center gap-1 rounded-full px-2.5 py-1 transition',
              themeStore.resolved === 'petal'
                ? 'bg-[var(--surface)] font-medium text-[var(--ink)] shadow-2xs'
                : 'text-[var(--ink-muted)] hover:text-[var(--ink)]',
            ]}
          >
            <span class="h-2.5 w-2.5 rounded-full bg-[#9f3c5c]" aria-hidden="true"></span>
            <span class="hidden sm:inline" aria-hidden="true">{copy.themePetal}</span>
          </button>
        </div>

        <a
          href={PAGE_PATH[otherLocale]}
          hreflang={HTML_LANG[otherLocale]}
          aria-label="Switch language"
          class="inline-flex h-8 items-center gap-1 rounded-full bg-[var(--stage-bg)] px-3 text-xs font-medium text-[var(--ink-muted)] transition hover:text-[var(--ink)]"
        >
          <Globe class="h-3.5 w-3.5" strokeWidth={1.6} aria-hidden="true" />
          <span lang={HTML_LANG[otherLocale]}>{locale === 'zh' ? 'EN' : '中文'}</span>
        </a>

        <a
          href="#download"
          class="hidden h-8 items-center rounded-full bg-[var(--primary)] px-3.5 text-xs font-medium text-[var(--primary-fg)] transition hover:opacity-90 sm:inline-flex"
        >
          {copy.navDownload}
        </a>
      </div>
    </div>
  </header>

  <main id="top">
    <section class="mx-auto max-w-6xl px-4 pt-16 pb-12 text-center sm:px-6 sm:pt-24 sm:pb-16">
      <h1
        class="mx-auto max-w-4xl font-serif text-[40px] leading-[1.15] font-semibold tracking-[-0.02em] text-[var(--ink)] sm:text-7xl sm:leading-[1.08]"
      >
        {#each splitPhrases(copy.heroTitle) as phrase, index (index)}
          <span class="inline-block">{phrase}</span>
        {/each}
      </h1>

      <p
        class="mx-auto mt-6 max-w-2xl text-balance text-base leading-relaxed text-[var(--ink-muted)] sm:text-lg"
      >
        <span data-demo-copy>{copy.heroSub}</span>
      </p>

      <div class="mt-9 flex flex-wrap items-center justify-center gap-x-6 gap-y-4">
        {#if isMobile}
          <button
            type="button"
            onclick={copySiteLink}
            class="inline-flex items-center gap-2 rounded-full bg-[var(--primary)] px-7 py-3.5 text-sm font-medium text-[var(--primary-fg)] transition hover:opacity-90"
          >
            <Copy class="h-4 w-4" strokeWidth={1.7} aria-hidden="true" />
            <span>{copy.mobileCopyLink}</span>
          </button>
          <a
            href="#download"
            class="text-sm font-medium text-[var(--ink-muted)] transition hover:text-[var(--ink)]"
          >
            {copy.allPlatforms}
          </a>
          <p role="status" class="order-last basis-full text-xs text-[var(--ink-faint)]">
            {mobileLinkStatus ?? copy.mobileNote}
          </p>
        {:else if primaryDownload && detectedOs}
          {@const os = detectedOs}
          <a
            href={primaryDownload.url}
            onclick={() => handleDownload(os)}
            class="inline-flex items-center gap-2 rounded-full bg-[var(--primary)] px-7 py-3.5 text-sm font-medium text-[var(--primary-fg)] transition hover:opacity-90"
          >
            <Download class="h-4 w-4" strokeWidth={1.7} aria-hidden="true" />
            <span>
              {copy.downloadFor}
              {locale === 'zh' ? ` ${primaryDownload.labelZh}` : ` ${primaryDownload.labelEn}`}
            </span>
          </a>
          {#if otherMac}
            {@const other = otherMac}
            <a
              href={DOWNLOADS[other].url}
              onclick={() => handleDownload(other)}
              class="text-sm font-medium text-[var(--ink-muted)] transition hover:text-[var(--ink)]"
            >
              {other === 'mac-x64' ? copy.macIntelLink : copy.macArmLink}
            </a>
          {/if}
          <a
            href="#download"
            class="text-sm font-medium text-[var(--ink-muted)] transition hover:text-[var(--ink)]"
          >
            {copy.allPlatforms}
          </a>
        {:else}
          <a
            href="#download"
            class="inline-flex items-center gap-2 rounded-full bg-[var(--primary)] px-7 py-3.5 text-sm font-medium text-[var(--primary-fg)] transition hover:opacity-90"
          >
            <Download class="h-4 w-4" strokeWidth={1.7} aria-hidden="true" />
            <span>{copy.chooseInstaller}</span>
          </a>
        {/if}
        <a
          href="#demo"
          class="inline-flex items-center gap-1.5 text-sm font-medium text-[var(--ink-muted)] transition hover:text-[var(--ink)]"
        >
          <Play class="h-4 w-4" aria-hidden="true" />{copy.watchDemo}
        </a>
      </div>

      <div class="mt-14 sm:mt-18">
        <QuickBarSandbox bind:this={sandbox} {locale} />
      </div>
    </section>

    <PlainPasteShowcase {locale} />

    <section id="features" class="mx-auto max-w-5xl px-4 py-20 sm:px-6 sm:py-28">
      <h2
        class="text-3xl font-semibold font-serif tracking-[-0.01em] text-[var(--ink)] sm:text-5xl"
      >
        {#each splitPhrases(copy.craftHeading) as phrase, index (index)}
          <span class="inline-block">{phrase}</span>
        {/each}
      </h2>

      <div class="mt-16 space-y-20 sm:mt-20 sm:space-y-28">
        <div class="grid grid-cols-1 items-center gap-8 lg:grid-cols-12">
          <div class="lg:col-span-5">
            <h3 class="text-xl font-semibold tracking-tight text-[var(--ink)]">
              {copy.craftItems[0].title}
            </h3>
            <p class="mt-3 text-sm leading-relaxed text-[var(--ink-muted)] sm:text-base">
              {copy.craftItems[0].body}
            </p>
          </div>
          <div class="rounded-[28px] bg-[var(--stage-bg)] p-7 sm:p-10 lg:col-span-7">
            <div class="flex items-center justify-between font-mono text-sm">
              <div class="flex items-center gap-2 text-[var(--ink)]">
                <span class="text-[var(--ink-faint)]">/</span>
                <span>{locale === 'zh' ? '接口 密钥' : 'release notes'}</span>
                <span class="inline-block h-4 w-[2px] bg-[var(--accent)]"></span>
              </div>
            </div>
            <div class="mt-6 space-y-3 text-sm text-[var(--ink-muted)]">
              <p>
                {locale === 'zh' ? '测试环境' : 'Summarize the git diff into crisp '}
                <mark class="qb-mark">{locale === 'zh' ? '接口' : 'release'}</mark>
                {locale === 'zh' ? '地址与调试' : ' '}
                <mark class="qb-mark">{locale === 'zh' ? '密钥' : 'notes'}</mark>
                {locale === 'zh' ? '说明（仅内网访问）' : ' for users'}
              </p>
              <p class="font-mono text-xs text-[var(--ink-faint)]">
                {locale === 'zh'
                  ? '回车确认拼音候选词，再选择要粘贴的记录'
                  : 'Press Enter to confirm an IME candidate, then choose a clip to paste'}
              </p>
            </div>
          </div>
        </div>

        <div class="grid grid-cols-1 items-center gap-8 lg:grid-cols-12">
          <div class="lg:order-2 lg:col-span-5">
            <h3 class="text-xl font-semibold tracking-tight text-[var(--ink)]">
              {copy.craftItems[1].title}
            </h3>
            <p class="mt-3 text-sm leading-relaxed text-[var(--ink-muted)] sm:text-base">
              {copy.craftItems[1].body}
            </p>
          </div>
          <div class="lg:order-1 lg:col-span-7">
            <div class="grid grid-cols-3 gap-4">
              {#each swatches as sw (sw.hex)}
                <button
                  type="button"
                  onclick={(event) => copySwatch(sw.hex, event.currentTarget)}
                  class="group text-left transition"
                >
                  <div
                    class="flex h-32 items-end justify-between rounded-[22px] p-4 text-white transition group-hover:-translate-y-0.5 sm:h-40"
                    style:background={sw.hex}
                  >
                    <span class="font-mono text-xs font-medium">{sw.hex}</span>
                    <Copy
                      class="h-3.5 w-3.5 opacity-0 transition group-focus-visible:opacity-100 group-hover:opacity-90"
                      strokeWidth={1.6}
                      aria-hidden="true"
                    />
                  </div>
                  <div class="mt-2.5 flex items-center justify-between px-1 text-xs">
                    <span class="font-medium text-[var(--ink)]">{sw.label}</span>
                    <span class="hidden font-mono text-[11px] text-[var(--ink-faint)] sm:inline">
                      {sw.rgb}
                    </span>
                  </div>
                </button>
              {/each}
            </div>
            {#if swatchToast}
              <p
                role="status"
                aria-live="polite"
                class="mt-3 font-mono text-xs text-[var(--accent)]"
              >
                {swatchToast}
              </p>
            {/if}
          </div>
        </div>

        <div class="grid grid-cols-1 items-center gap-8 lg:grid-cols-12">
          <div class="lg:col-span-5">
            <h3 class="text-xl font-semibold tracking-tight text-[var(--ink)]">
              {copy.craftItems[2].title}
            </h3>
            <p class="mt-3 text-sm leading-relaxed text-[var(--ink-muted)] sm:text-base">
              {copy.craftItems[2].body}
            </p>
          </div>
          <div class="rounded-[28px] bg-[var(--stage-bg)] p-7 sm:p-10 lg:col-span-7">
            <div class="divide-y divide-[var(--hairline)] text-sm">
              <div class="flex items-center justify-between py-3">
                <span class="font-medium text-[var(--ink)]">
                  {locale === 'zh' ? '★ 发版日志整理 Prompt' : '★ Release notes prompt'}
                </span>
                <span class="kbd-cap">↵</span>
              </div>
              <div class="flex items-center justify-between py-3">
                <span class="font-mono text-xs text-[var(--ink-muted)]">
                  git rebase -i origin/main
                </span>
                <span class="kbd-cap">⇧↓</span>
              </div>
              <div class="flex items-center justify-between py-3">
                <span class="text-[var(--ink-muted)]">
                  {locale === 'zh'
                    ? '多选连续条目，回车一次合并粘贴'
                    : 'Merge selected clips in one stroke'}
                </span>
                <span class="kbd-cap">⌘</span>
              </div>
            </div>
          </div>
        </div>
      </div>

      <dl class="mt-16 grid grid-cols-1 gap-x-12 sm:grid-cols-2">
        {#each copy.detailGridItems as item (item.title)}
          <div class="border-t border-[var(--hairline)] py-5">
            <dt class="text-base font-semibold tracking-tight text-[var(--ink)]">{item.title}</dt>
            <dd class="mt-2 text-sm leading-relaxed text-[var(--ink-muted)]">{item.body}</dd>
          </div>
        {/each}
      </dl>
    </section>

    <section id="privacy" class="mx-auto max-w-5xl px-4 py-20 sm:px-6 sm:py-28">
      <h2
        class="max-w-3xl text-3xl font-semibold font-serif tracking-[-0.01em] text-[var(--ink)] sm:text-5xl"
      >
        {#each splitPhrases(copy.privacyHeading) as phrase, index (index)}
          <span class="inline-block">{phrase}</span>
        {/each}
      </h2>
      <p class="mt-5 max-w-2xl text-base leading-relaxed text-[var(--ink-muted)] sm:text-lg">
        {copy.privacyLead}
      </p>

      <div
        class="mt-14 grid grid-cols-1 gap-10 border-t border-[var(--hairline)] pt-10 sm:grid-cols-2"
      >
        {#each copy.privacyFacts as fact (fact.title)}
          <div>
            <h3 class="text-base font-semibold text-[var(--ink)]">{fact.title}</h3>
            <p class="mt-2.5 text-sm leading-relaxed text-[var(--ink-muted)]">{fact.body}</p>
          </div>
        {/each}
      </div>
    </section>

    <section id="themes" class="mx-auto max-w-5xl px-4 py-20 sm:px-6 sm:py-28">
      <h2
        class="text-3xl font-semibold font-serif tracking-[-0.01em] text-[var(--ink)] sm:text-5xl"
      >
        {#each splitPhrases(copy.themesHeading) as phrase, index (index)}
          <span class="inline-block">{phrase}</span>
        {/each}
      </h2>

      <div class="mt-12 grid grid-cols-1 gap-5 sm:grid-cols-3">
        {#each copy.themeCards as card (card.id)}
          {@const isActive = themeStore.resolved === card.id}
          {@const palette = themePreview[card.id]}
          <button
            type="button"
            onclick={(event) => selectTheme(card.id, event.currentTarget)}
            aria-pressed={isActive}
            class="group flex flex-col gap-5 overflow-hidden rounded-[24px] p-5 text-left transition hover:-translate-y-1 sm:p-6"
            style:background={palette.stage}
            style:color={palette.ink}
            style:box-shadow={isActive ? `inset 0 0 0 2px ${palette.accent}` : 'none'}
          >
            <div class="flex items-baseline justify-between">
              <span class="font-serif text-2xl font-semibold">{card.name}</span>
            </div>

            <div
              aria-hidden="true"
              class="overflow-hidden rounded-xl text-[11px]"
              style:background={palette.surface}
              style:box-shadow={`0 0 0 1px ${palette.hairline}`}
            >
              <div
                class="flex items-center gap-2 px-3 py-2"
                style:color={palette.muted}
                style:border-bottom={`1px solid ${palette.hairline}`}
              >
                <Search class="h-3 w-3" strokeWidth={1.6} />
                <span class="truncate">{copy.sandboxSearchPlaceholder}</span>
              </div>
              <div class="space-y-0.5 p-1.5">
                {#each previewRows as row, index (row.id)}
                  <div
                    class="flex items-center gap-2 rounded-md px-2 py-1.5"
                    style:background={index === 0 ? palette.subtle : 'transparent'}
                  >
                    {#if row.colorHex}
                      <span
                        class="h-2.5 w-2.5 shrink-0 rounded-full"
                        style:background={row.colorHex}
                      ></span>
                    {:else}
                      <FileText
                        class="h-3 w-3 shrink-0"
                        strokeWidth={1.6}
                        style={`color: ${palette.muted}`}
                      />
                    {/if}
                    <span class="min-w-0 flex-1 truncate">{row.title}</span>
                    {#if row.favorite}
                      <Star
                        class="h-3 w-3 shrink-0"
                        strokeWidth={1.6}
                        fill="currentColor"
                        style={`color: ${palette.accent}`}
                      />
                    {/if}
                  </div>
                {/each}
              </div>
            </div>
          </button>
        {/each}
      </div>
    </section>

    <section
      id="demo"
      aria-labelledby="demo-title"
      class="mx-auto max-w-5xl scroll-mt-20 px-4 sm:px-6"
    >
      <div class="mb-5 flex flex-wrap items-center justify-between gap-3">
        <h2 id="demo-title" class="text-2xl font-semibold text-[var(--ink)]">{copy.demoTitle}</h2>
        <div class="flex gap-1 rounded-full bg-[var(--stage-bg)] p-1 text-sm">
          {#each [false, true] as full (full)}
            <button
              type="button"
              aria-pressed={fullDemo === full}
              onclick={() => (fullDemo = full)}
              class={[
                'rounded-full px-3 py-1.5 transition',
                fullDemo === full
                  ? 'bg-[var(--surface)] font-medium text-[var(--ink)] shadow-2xs'
                  : 'text-[var(--ink-muted)] hover:text-[var(--ink)]',
              ]}
            >
              {full ? copy.fullDemo : copy.film}
            </button>
          {/each}
        </div>
      </div>
      {#key videoPath}
        <video
          aria-label={fullDemo ? copy.fullDemo : copy.film}
          src="{videoPath}.mp4"
          poster="{videoPath}.webp"
          width="1920"
          height="1080"
          class="aspect-video w-full rounded-2xl bg-[var(--stage-bg)]"
          preload="none"
          controls
          playsinline
        >
          <track kind="captions" srclang={locale} src="{videoPath}.vtt" />
        </video>
      {/key}
    </section>

    <section id="download" class="mx-auto max-w-5xl px-4 pt-20 pb-28 sm:px-6 sm:pt-28 sm:pb-32">
      <div class="flex flex-col justify-between gap-4 sm:flex-row sm:items-end">
        <div>
          <h2
            class="text-3xl font-semibold font-serif tracking-[-0.01em] text-[var(--ink)] sm:text-5xl"
          >
            {#each splitPhrases(copy.downloadHeading) as phrase, index (index)}
              <span class="inline-block">{phrase}</span>
            {/each}
          </h2>
          <p class="mt-3 text-sm text-[var(--ink-muted)]">{copy.downloadNote}</p>
        </div>
        <button
          type="button"
          onclick={openMacGuide}
          class="self-start text-sm text-[var(--ink-muted)] underline decoration-[var(--hairline-strong)] underline-offset-4 transition hover:text-[var(--ink)] sm:self-auto"
        >
          {copy.downloadGuideBtn}
        </button>
      </div>

      <div class="mt-12 divide-y divide-[var(--hairline)] border-y border-[var(--hairline)]">
        {#each osOrder as osId (osId)}
          {@const item = DOWNLOADS[osId]}
          {@const isCurrent = detectedOs !== null && osId === detectedOs}
          <div>
            <a
              href={item.url}
              onclick={() => handleDownload(osId)}
              class="group flex flex-col justify-between gap-2 py-5 transition sm:flex-row sm:items-center"
            >
              <div class="flex items-center gap-3">
                <span
                  class={[
                    'text-base font-semibold transition-colors group-hover:text-[var(--accent)]',
                    isCurrent ? 'text-[var(--accent)]' : 'text-[var(--ink)]',
                  ]}
                >
                  {locale === 'zh' ? item.labelZh : item.labelEn}
                </span>
                <span class="text-xs text-[var(--ink-muted)]">
                  {locale === 'zh' ? item.metaZh : item.metaEn}
                </span>
              </div>

              <div class="flex items-center gap-3">
                <span class="font-mono text-xs text-[var(--ink-faint)]">{item.file}</span>
                <Download
                  class="h-4 w-4 text-[var(--ink-muted)] transition group-hover:translate-y-0.5 group-hover:text-[var(--ink)]"
                  strokeWidth={1.6}
                  aria-hidden="true"
                />
              </div>
            </a>
            {#if osId === 'mac-x64'}
              <div
                class="flex flex-wrap items-center gap-x-3 gap-y-1 pb-4 text-xs text-[var(--ink-muted)]"
              >
                <code class="select-all break-all font-mono">{brewCommand}</code>
                <button
                  type="button"
                  onclick={copyBrewCommand}
                  aria-label={copy.copyBrewCommand}
                  title={copy.copyBrewCommand}
                  class="inline-flex min-h-8 items-center gap-1.5 text-[var(--accent)]"
                >
                  <Copy class="h-3.5 w-3.5" aria-hidden="true" />
                  {copy.copyCommand}
                </button>
                <span role="status">{brewStatus}</span>
              </div>
            {:else if osId === 'win'}
              <a
                href="https://github.com/microsoft/winget-pkgs/pull/495870"
                class="mb-4 inline-block text-xs text-[var(--ink-muted)] underline underline-offset-4"
              >
                {copy.wingetStatus}
              </a>
            {/if}
          </div>
        {/each}
      </div>
    </section>
  </main>

  <footer class="mx-auto max-w-5xl border-t border-[var(--hairline)] px-4 py-10 sm:px-6">
    <div
      class="flex flex-col items-start justify-between gap-4 text-xs text-[var(--ink-faint)] sm:flex-row sm:items-center"
    >
      <div class="flex items-center gap-2.5">
        <BrandMark size={20} />
        <span class="font-medium text-[var(--ink)]">ClipLeaf</span>
      </div>
      <div class="flex items-center gap-5">
        <a
          href={REPO_URL}
          target="_blank"
          rel="noopener noreferrer"
          class="inline-flex items-center gap-1 transition hover:text-[var(--ink)]"
        >
          <span>GitHub</span>
          <ArrowUpRight class="h-3 w-3" aria-hidden="true" />
        </a>
        <a
          href={RELEASES_URL}
          target="_blank"
          rel="noopener noreferrer"
          class="transition hover:text-[var(--ink)]"
        >
          {copy.footerReleases}
        </a>
        <a
          href={`${REPO_URL}/issues`}
          target="_blank"
          rel="noopener noreferrer"
          class="transition hover:text-[var(--ink)]"
        >
          {copy.footerIssues}
        </a>
        <span class="font-mono">clipleaf.app</span>
      </div>
    </div>
  </footer>

  <InstallDialog {locale} openSignal={dialogOpenSignal} downloadStarted={dialogAfterDownload} />
</div>
