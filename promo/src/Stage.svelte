<script lang="ts">
  import Cursor from './Cursor.svelte';
  import Dock from './Dock.svelte';
  import Keycaps from './Keycaps.svelte';
  import MenuBar from './MenuBar.svelte';
  import MessagesWindow from './MessagesWindow.svelte';
  import PreviewWindow from './PreviewWindow.svelte';
  import SafariWindow from './SafariWindow.svelte';
  import TextEditWindow from './TextEditWindow.svelte';
  import TrayMenu from './TrayMenu.svelte';
  import {
    DOCK_RECT,
    IME_ANCHOR,
    MENU_HEIGHT,
    MESSAGES,
    PREVIEW,
    QUICKBAR,
    SAFARI,
    TEXTEDIT,
    WORLD,
    type Rect,
  } from './layout';
  import type { WindowId } from './story';
  import { SYSTEM_BASE } from './system';
  import {
    CAPTIONS,
    CARETS,
    CLICKS,
    DOC_EVENTS,
    DRAGS,
    DOCK_PRESSES,
    END_CARD,
    MESSAGE_EVENTS,
    QUICKBAR_SHOWN,
    THEME_SHOWCASE,
    TRAY_OPEN,
    WORLD_TO_SCREEN,
    cameraAt,
    composingAt,
    cursorAt,
    dragCount,
    easeOut,
    progress,
    windowOrder,
    type Point,
  } from './timeline';
  import { BEAT } from './schedule';
  import { format, lang, story } from './variant';
  import iconUrl from '../../website/public/icon-1024.png';

  let time = $state(0);

  export function setTime(value: number): void {
    time = value;
  }

  const WINDOW_RECTS: Record<WindowId, Rect> = {
    safari: SAFARI,
    preview: PREVIEW,
    textedit: TEXTEDIT,
    messages: MESSAGES,
  };

  const order = $derived(windowOrder(time));
  const front = $derived(order[order.length - 1]);
  const zOf = (id: WindowId) => order.indexOf(id) + 1;
  const camera = $derived(cameraAt(time));
  const cursor = $derived(cursorAt(time));

  const quickbarState = $derived.by(() => {
    const shown = QUICKBAR_SHOWN.find(([start, end]) => time >= start && time <= end + 0.12);
    if (!shown) return { opacity: 0, scale: 0.97 };
    const [start, end] = shown;
    const appear = easeOut(progress(time, start, 0.22));
    const leave = progress(time, end, 0.12);
    return { opacity: Math.min(appear, 1 - leave), scale: 0.97 + 0.03 * appear };
  });
  const quickbarOpacity = $derived(quickbarState.opacity);
  const dockPressed = $derived(
    DOCK_PRESSES.find((press) => time >= press.t - 0.05 && time < press.t + 0.12)?.app ?? null
  );
  const trayOpacity = $derived(
    time < TRAY_OPEN.start || time > TRAY_OPEN.end + 0.2
      ? 0
      : Math.min(progress(time, TRAY_OPEN.start, 0.08), 1 - progress(time, TRAY_OPEN.end, 0.2))
  );

  const inside = (point: Point, rect: Rect) =>
    point.x >= rect.x &&
    point.x <= rect.x + rect.width &&
    point.y >= rect.y &&
    point.y <= rect.y + rect.height;

  const dragging = $derived(DRAGS.some((drag) => time >= drag.down && time <= drag.up));
  const cursorKind = $derived.by((): 'arrow' | 'ibeam' => {
    if (dragging) return 'ibeam';
    if (trayOpacity > 0.5 || cursor.y < MENU_HEIGHT || inside(cursor, DOCK_RECT)) return 'arrow';
    if (quickbarOpacity > 0.5 && inside(cursor, QUICKBAR)) return 'arrow';
    const hit = [...order].reverse().find((id) => inside(cursor, WINDOW_RECTS[id]));
    if (!hit) return 'arrow';
    const rect = WINDOW_RECTS[hit];
    if (hit === 'safari')
      return inside(cursor, { x: rect.x + 90, y: rect.y + 90, width: 600, height: rect.height })
        ? 'ibeam'
        : 'arrow';
    if (hit === 'preview')
      return inside(cursor, { x: rect.x + 90, y: rect.y + 80, width: 600, height: rect.height })
        ? 'ibeam'
        : 'arrow';
    return cursor.y > rect.y + 70 ? 'ibeam' : 'arrow';
  });

  const ripple = $derived.by(() => {
    const presses = [...CLICKS, ...DRAGS.map((drag) => drag.down)];
    const recent = presses.filter((press) => time >= press && time < press + 0.4);
    return recent.length ? (time - Math.max(...recent)) / 0.4 : -1;
  });

  const routeState = $derived(
    time >= DOC_EVENTS.routeIn
      ? 'clean'
      : time >= DOC_EVENTS.messyIn && time < DOC_EVENTS.messyOut
        ? 'messy'
        : 'empty'
  );
  const policyState = $derived(
    time >= DOC_EVENTS.policyIn
      ? 'merged'
      : time >= DOC_EVENTS.brokenIn && time < DOC_EVENTS.brokenOut
        ? 'broken'
        : 'empty'
  );
  const caret = $derived(CARETS.find((entry) => time >= entry.start && time < entry.end));
  const caretOn = $derived(Math.floor(time * 1.9) % 2 === 0);

  const composing = $derived(composingAt(time));
  const candidates = $derived.by(() => {
    const typing = story.typing;
    if (!('compose' in typing)) return [];
    const step = typing.compose.indexOf(composing);
    return typing.candidates[Math.min(step, typing.candidates.length - 1)];
  });
  const screen = format.screen;

  const caption = $derived.by(() => {
    const entry = CAPTIONS.find((item) => time >= item.start && time < item.end);
    if (!entry) return null;
    const appear = easeOut(progress(time, entry.start, 0.4));
    const fade = 1 - progress(time, entry.end - 0.3, 0.3);
    return { text: entry.text, opacity: Math.min(appear, fade), lift: 10 * (1 - appear) };
  });

  const reply = story.favorites[0].text;
  const themes = ['light', 'dark', 'light-pink'] as const;
  const showcase = format.themes;
  const showcaseOut = $derived(1 - progress(time, THEME_SHOWCASE.end - 0.4, 0.4));
  const themeFrom = (index: number) => THEME_SHOWCASE.start + BEAT * (2 * index + 1);
  function themeLayer(index: number) {
    const appear =
      index === 0
        ? easeOut(progress(time, themeFrom(0), 0.5))
        : easeOut(progress(time, themeFrom(index), 0.35));
    const covered = index < themes.length - 1 && time >= themeFrom(index + 1) + 0.35;
    return covered ? 0 : appear * showcaseOut;
  }
  function themeLabel(index: number) {
    const leave = index < themes.length - 1 ? progress(time, themeFrom(index + 1), 0.25) : 0;
    return themeLayer(index) * (1 - leave);
  }
  const captionParts = (text: string) => text.split('ClipLeaf');
  const panelLift = $derived(14 * (1 - easeOut(progress(time, themeFrom(0), 0.5))));

  const screenOut = $derived(easeOut(progress(time, THEME_SHOWCASE.start, 0.6)));
  const screenIn = $derived(easeOut(progress(time, -1.7, 0.7)));
  const screenOpacity = $derived(screenIn * (1 - screenOut));
  const screenScale = $derived(0.96 + 0.04 * screenIn - 0.04 * screenOut);

  function introItem(delay: number) {
    const value = easeOut(progress(time, -3.0 + delay, 0.6)) * (1 - progress(time, -1.95, 0.35));
    return `opacity: ${value}; transform: translateY(${(1 - value) * 14}px);`;
  }

  function cardItem(delay: number) {
    const value = easeOut(progress(time, END_CARD.start + 0.5 + delay, 0.7));
    return `opacity: ${value}; transform: translateY(${(1 - value) * 14}px);`;
  }
</script>

<div class="frame" style:width="{format.width}px" style:height="{format.height}px">
  <div
    class="screen"
    style:left="{screen.x}px"
    style:top="{screen.y}px"
    style:width="{screen.width}px"
    style:height="{screen.height}px"
    style:opacity={screenOpacity}
    style:transform="scale({screenScale})"
  >
    <div
      class="world"
      style:width="{WORLD.width}px"
      style:height="{WORLD.height}px"
      style:transform="translate({screen.width / 2}px, {screen.height / 2}px) scale({WORLD_TO_SCREEN *
        camera.scale}) translate({-camera.x}px, {-camera.y}px)"
    >
      <img class="wallpaper" src="{SYSTEM_BASE}/wallpaper.jpg" alt="" />
      <MenuBar app={story.appNames[front]} menus={story.menus[front]} trayOpen={trayOpacity > 0} />

      <SafariWindow
        active={front === 'safari'}
        z={zOf('safari')}
        selected={time < DOC_EVENTS.routeIn ? dragCount('route', time) : 0}
      />
      <PreviewWindow
        active={front === 'preview'}
        z={zOf('preview')}
        selected={time < DOC_EVENTS.policyIn ? dragCount('policy', time) : 0}
      />
      <MessagesWindow
        active={front === 'messages'}
        z={zOf('messages')}
        {time}
        incomingAt={-1}
        draft={time >= MESSAGE_EVENTS.draftIn ? reply : ''}
        sentAt={MESSAGE_EVENTS.sentAt}
        caret={time >= MESSAGE_EVENTS.caretFrom && caretOn}
      />
      <TextEditWindow
        active={front === 'textedit'}
        z={zOf('textedit')}
        edited={time >= DOC_EVENTS.messyIn}
        route={routeState}
        policy={policyState}
        invoice={time >= DOC_EVENTS.invoiceIn}
        caret={caret && caretOn ? caret.slot : null}
      />

      <Dock pressed={dockPressed} />

      <div class="focus-dim" style:opacity={quickbarOpacity}></div>

      <div
        class="quickbar"
        style:left="{QUICKBAR.x}px"
        style:top="{QUICKBAR.y}px"
        style:width="{QUICKBAR.width}px"
        style:height="{QUICKBAR.height}px"
        style:opacity={quickbarOpacity}
        style:transform="scale({quickbarState.scale})"
      >
        <iframe id="quickbar" title="QuickBar" src="/promo/quickbar.html?lang={lang}"></iframe>
      </div>

      {#if composing}
        <div class="ime" style:left="{IME_ANCHOR.x}px" style:top="{IME_ANCHOR.y}px">
          {#each candidates as candidate, index (candidate)}
            <span class="ime-item" class:first={index === 0}>
              <span class="ime-index">{index + 1}</span>{candidate}
            </span>
          {/each}
        </div>
      {/if}

      {#if trayOpacity > 0}
        <TrayMenu opacity={trayOpacity} {cursor} />
      {/if}

      {#if time < THEME_SHOWCASE.start}
        <Cursor x={cursor.x} y={cursor.y} kind={cursorKind} {ripple} />
      {/if}
    </div>

    <Keycaps {time} />
  </div>

  {#if caption}
    <p
      class="caption"
      style:top="{format.caption.top}px"
      style:font-size="{format.caption.size}px"
      style:opacity={caption.opacity}
      style:transform="translateY({caption.lift}px)"
    >
      {#each captionParts(caption.text) as part, index (index)}
        {#if index > 0}<img class="caption-icon" src={iconUrl} alt="" />ClipLeaf{/if}{part}
      {/each}
    </p>
  {/if}

  <div
    class="themes"
    class:hidden={time < THEME_SHOWCASE.start || time >= THEME_SHOWCASE.end}
    style:left="{showcase.x}px"
    style:top="{showcase.y}px"
    style:transform="translateY({panelLift}px)"
  >
    <div
      class="theme-panel"
      style:width="{QUICKBAR.width * showcase.scale}px"
      style:height="{QUICKBAR.height * showcase.scale}px"
    >
      {#each themes as theme, index (theme)}
        <iframe
          title={story.themeNames[index]}
          src="/promo/quickbar.html?lang={lang}&theme={theme}"
          style:width="{QUICKBAR.width}px"
          style:height="{QUICKBAR.height}px"
          style:transform="scale({showcase.scale})"
          style:border-radius="{12 / showcase.scale}px"
          style:opacity={themeLayer(index)}
        ></iframe>
      {/each}
    </div>
    <div class="theme-labels">
      {#each themes as theme, index (theme)}
        <span style:opacity={themeLabel(index)}>{story.themeNames[index]}</span>
      {/each}
    </div>
  </div>

  {#if time < -1.6}
    <div class="end-card">
      <img class="end-icon" src={iconUrl} alt="" style={introItem(0)} />
      <p class="end-name" style={introItem(0.12)}>{END_CARD.name}</p>
      <p class="end-title" style={introItem(0.24)}>{END_CARD.title}</p>
    </div>
  {/if}

  {#if time >= END_CARD.start}
    <div class="end-card">
      <img class="end-icon" src={iconUrl} alt="" style={cardItem(0)} />
      <p class="end-name" style={cardItem(0.12)}>{END_CARD.name}</p>
      <p class="end-title" style={cardItem(0.24)}>{END_CARD.title}</p>
      <p class="end-subtitle" style={cardItem(0.36)}>{END_CARD.subtitle}</p>
      <p class="end-platforms" style={cardItem(0.44)}>{END_CARD.platforms}</p>
      <div class="end-links" style={cardItem(0.56)}>
        <span class="end-url">{END_CARD.url}</span>
        <span class="end-command">{END_CARD.command}</span>
      </div>
    </div>
  {/if}
</div>

<style>
  .frame {
    position: relative;
    overflow: hidden;
    background-color: #f5f5f7;
    background-image: var(--grain);
    font-family: -apple-system, 'PingFang SC', sans-serif;
    color: #181818;
  }

  .screen {
    position: absolute;
    overflow: hidden;
    border-radius: 18px;
    transform-origin: 50% 50%;
    background: #000000;
    box-shadow:
      0 0 0 1px rgba(24, 24, 24, 0.1),
      0 30px 80px -30px rgba(40, 32, 24, 0.4);
  }

  .world {
    position: absolute;
    left: 0;
    top: 0;
    transform-origin: 0 0;
  }

  .wallpaper {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .focus-dim {
    position: absolute;
    inset: 0;
    z-index: 46;
    background: rgba(18, 18, 24, 0.14);
  }

  .quickbar {
    position: absolute;
    z-index: 50;
    transform-origin: 50% 40%;
    border-radius: 12px;
    box-shadow:
      0 0 0 0.5px rgba(0, 0, 0, 0.2),
      0 30px 80px rgba(0, 0, 0, 0.35),
      0 8px 20px rgba(0, 0, 0, 0.12);
  }

  .quickbar iframe {
    display: block;
    width: 100%;
    height: 100%;
    border: 0;
    border-radius: 12px;
    background: transparent;
  }

  .ime {
    position: absolute;
    z-index: 60;
    display: flex;
    gap: 2px;
    padding: 4px;
    border-radius: 10px;
    background: rgba(250, 250, 250, 0.96);
    box-shadow:
      0 0 0 0.5px rgba(0, 0, 0, 0.16),
      0 10px 30px rgba(0, 0, 0, 0.2);
    font-size: 16px;
  }

  .ime-item {
    display: flex;
    align-items: baseline;
    gap: 5px;
    padding: 4px 10px;
    border-radius: 7px;
    color: #1d1d1f;
  }

  .ime-item.first {
    background: #007aff;
    color: #ffffff;
  }

  .ime-index {
    font-size: 11px;
    opacity: 0.6;
  }

  .caption {
    position: absolute;
    left: 0;
    right: 0;
    margin: 0;
    text-align: center;
    font-family: 'Noto Serif SC Promo', 'Songti SC', serif;
    font-weight: 600;
    line-height: 1.3;
    letter-spacing: 0.04em;
    padding: 0 48px;
    color: #181818;
  }

  .caption-icon {
    width: 1.15em;
    height: 1.15em;
    margin: 0 0.18em 0 0.1em;
    vertical-align: -0.2em;
  }

  .themes {
    position: absolute;
  }

  .themes.hidden {
    visibility: hidden;
  }

  .theme-panel {
    position: relative;
    overflow: hidden;
    border-radius: 12px;
    box-shadow:
      0 0 0 0.5px rgba(0, 0, 0, 0.16),
      0 24px 60px -20px rgba(40, 32, 24, 0.38);
  }

  .theme-panel iframe {
    position: absolute;
    left: 0;
    top: 0;
    display: block;
    border: 0;
    transform-origin: 0 0;
  }

  .theme-labels {
    position: relative;
    height: 30px;
    margin-top: 16px;
  }

  .theme-labels span {
    position: absolute;
    inset: 0;
    text-align: center;
    font-family: 'Noto Serif SC Promo', 'Songti SC', serif;
    font-weight: 600;
    font-size: 22px;
    letter-spacing: 0.04em;
    color: #3a3a3c;
  }

  .end-card {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    text-align: center;
  }

  .end-card p {
    margin: 0;
  }

  .end-icon {
    width: 132px;
    height: 132px;
  }

  .end-name {
    margin-top: 18px !important;
    font-family: 'Geist', sans-serif;
    font-size: 52px;
    font-weight: 600;
    letter-spacing: -0.02em;
  }

  .end-title {
    margin-top: 14px !important;
    font-family: 'Noto Serif SC Promo', 'Songti SC', serif;
    font-weight: 600;
    font-size: 32px;
    letter-spacing: 0.04em;
  }

  .end-subtitle {
    margin-top: 16px !important;
    font-size: 19px;
    color: #3a3a3c;
  }

  .end-platforms {
    margin-top: 8px !important;
    font-size: 16px;
    color: #6a6a6a;
  }

  .end-links {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    align-items: center;
    gap: 14px;
    margin-top: 34px;
  }

  .end-url {
    padding: 10px 20px;
    border-radius: 999px;
    background: #181818;
    color: #ffffff;
    font-family: 'Geist', sans-serif;
    font-size: 18px;
    font-weight: 500;
  }

  .end-command {
    padding: 10px 18px;
    border-radius: 999px;
    background: #ffffff;
    box-shadow: 0 0 0 1px rgba(24, 24, 24, 0.1);
    font-family: 'Geist Mono', monospace;
    font-size: 15px;
    color: #444444;
  }
</style>
