<script lang="ts">
  import icon from '../../website/public/icon-1024.png';
  import Cursor from './Cursor.svelte';
  import { FAVORITE, JOIN, LOGO, PASTE, PICKS, PLAIN, QR, THEMES } from './film';
  import { copy, FILM_STORY as story } from './film-story';
  import { format, lang } from './variant';
  import { QUICKBAR } from './layout';
  import { iconUrl } from './system';
  import { easeOut, minJerk, progress } from './timeline';
  import './film.css';

  const portrait = format.width < format.height;
  const center = format.width / 2;
  const mid = format.height / 2;
  const english = lang === 'en';
  const detailWidth = portrait && !english ? 382 : 483;
  const detail = portrait ? 802 / detailWidth : 2.21;
  const contact = story.messages.contacts[0].name;
  const route = copy.route.slice(0, 3).join('');
  let time = $state(0);
  export function setTime(value: number) {
    time = value;
  }

  const ramp = (from: number, length: number) => minJerk((time - from) / length);
  const rise = (from: number, length = 0.5) => easeOut(progress(time, from, length));
  const during = (from: number, to: number, fade = 0.32) =>
    rise(from, fade) * (1 - ramp(to - fade, fade));
  const lift = (amount: number, distance = 48) =>
    `opacity:${amount}; transform: translateY(${distance * (1 - amount)}px)`;

  const zoom = $derived(ramp(3.82, 0.73));
  const sent = $derived(ramp(9.52, 0.45));
  const reply = $derived(rise(PASTE + 0.15, 0.42));
  const chat = $derived(1 - ramp(2.92, 0.41) + reply);
  const slide = $derived(ramp(10.83, 0.71));
  const turn = $derived(ramp(16.62, 0.78));
  const enter = $derived(ramp(7.62, 0.26));
  const plain = $derived(ramp(PLAIN, 0.82));
  const marks = $derived(during(17.64, 20.74, 0.46));
  const slot = $derived.by(() => {
    if (time < 11) {
      const full = portrait ? 0.96 : 1.14;
      const scale = full * (1 - zoom) + detail * zoom;
      const show = rise(3.03, 0.23) * (1 - ramp(PASTE, 0.12));
      return {
        x: 0,
        y: 0,
        width: (QUICKBAR.width * full * (1 - zoom) + detailWidth * detail * zoom) / scale,
        height: (QUICKBAR.height * full * (1 - zoom) + 280 * detail * zoom) / scale,
        scale,
        cx: center,
        cy: portrait ? mid : 479 - 55 * zoom,
        show,
      };
    }
    if (time < 17)
      return {
        x: 486,
        y: 511,
        width: 332,
        height: 42,
        scale: 2,
        cx: portrait ? center : 1026,
        cy: portrait ? mid + 213 : 641,
        show: during(13.1, 15.21),
      };
    if (time < 22.45)
      return {
        x: 495,
        y: 465,
        width: english ? 178 : 134,
        height: 40,
        scale: 2.45,
        cx: portrait ? center : 307,
        cy: portrait ? mid + 414 : 589,
        show: during(18.43, 20.46),
      };
    if (time < 25.45) {
      const open = ramp(QR - 0.08, 0.43);
      return {
        x: 486,
        y: 89,
        width: 332,
        height: 125 + 158 * open,
        scale: portrait ? 2.12 : 2.34,
        cx: portrait ? center : 1070,
        cy: portrait ? mid + 90 : mid,
        show: during(22.61, 25.37, 0.24),
      };
    }
    return {
      x: 0,
      y: 88,
      width: 483,
      height: 131,
      scale: portrait ? 1.65 : 2.12,
      cx: center,
      cy: portrait ? mid : 444,
      show: during(25.56, FAVORITE + 0.27, 0.24),
    };
  });

  const pointer = $derived.by(() => {
    if (time < 10) {
      const down = ramp(6.42, 0.37) + ramp(7.01, 0.35);
      const arrive = rise(5.71, 0.54);
      return {
        x: 31 + 87 * (1 - arrive) + 4 * Math.sin(down * Math.PI),
        y: 123 + down * 60 + 36 * (1 - arrive),
        at: PICKS[Math.floor(down)],
        show: during(5.72, 7.91, 0.22),
      };
    }
    const [at, x, y] =
      time < 17
        ? [PLAIN, english ? 617 : 582, 535]
        : time < 22
          ? [JOIN, english ? 585 : 567, 489]
          : [QR, 678, 111];
    const approach = 1 - rise(at - 0.79, 0.72);
    return {
      x: x + 69 * approach,
      y: y + 60 * approach,
      at,
      show: during(at - 0.8, at + 0.31, 0.19),
    };
  });

  const themes = ['light', 'dark', 'light-pink'];
  const changes = [THEMES - 0.45, THEMES + 0.66, THEMES + 1.56];
  const curtain = $derived(ramp(LOGO - 0.47, 0.72));
</script>

<div class="film" class:portrait class:english {lang}>
  <div class="sun" style:transform="translateX({Math.sin(time * 0.38) * 44}px)"></div>
  <div
    class="leaves"
    style:transform="translate({Math.sin(time / 3) * 34}px, {Math.cos(time / 3) * 22}px)"
  ></div>

  {#if slide < 1}
    <div
      class="thread"
      style:opacity={chat}
      style:transform="translate({-format.width * slide}px,{(portrait ? -65 : -103) * reply}px)
      scale({1 + 0.04 * rise(0, 3) - 0.04 * reply})"
    >
      <div style:opacity={time < PASTE ? 1 : ramp(PASTE + 0.21, 0.29)}>
        <div class="person"><b>{contact[0]}</b>{contact}</div>
        <div class="question" style={lift(rise(0.13, 0.52))}>{copy.request}</div>
      </div>
      <div
        class="write"
        style:opacity={rise(0.55, 0.68)}
        style:height="{102 + reply * 134 + 12 * sent}px"
        style:width="{portrait ? 764 - 52 * sent : 1010 - 173 * sent}px"
        style:border-bottom-right-radius="{51 - 39 * sent}px"
        style:transform="translate({(portrait ? 52 : 188) * sent}px, {-15 * sent}px)"
      >
        <div class="blue" style:opacity={ramp(9.61, 0.17)}></div>
        {#if time < PASTE}<span class="blink" style:opacity={Math.floor(time * 2) % 2}></span>{story
            .messages.placeholder}{/if}
        <b
          class="send"
          style:opacity={(time < PASTE ? 0.26 : rise(PASTE + 0.54, 0.18)) * (1 - rise(9.5, 0.16))}
        >
          ↑
        </b>
      </div>
    </div>
    <div class="chord" style={lift(during(2.25, 3.22, 0.22))}>
      {#each ['⇧', '⌘', 'V'] as key, i (key)}
        {@const press = during(2.39 + i * 0.15, 2.97, 0.11)}
        <kbd style:transform="translateY({press * 7}px)" style:--press={press}>{key}</kbd>
      {/each}
    </div>
    <div class="signature" style={lift(during(3.08, 8.13), 24)}>
      <img src={icon} alt="" />ClipLeaf
    </div>
    {#if time >= PASTE}
      <div class="response" style:transform="translate({-format.width * slide}px, {-5 * sent}px)">
        {#each story.invoiceLines as line, i (line)}
          {@const move = ramp(PASTE + 0.055 * i, 0.54)}
          {@const arc = (i + 1) * (portrait ? -9 : 18) * Math.sin(move * Math.PI)}
          {@const startY = portrait ? mid + (60 * i - 27) * detail - 26 : 350 + 132 * i}
          {@const endY = (portrait ? mid - 7 : 471) + 60 * i}
          {@const x = portrait
            ? 100 + (52 * detail - 51) * (1 - move) + 52 * sent
            : 380 + 10 * move + 155 * sent}
          <div
            class="invoice"
            style:color={time > 9.72 ? '#fff' : '#1f2024'}
            style:transform="translate({x + arc}px, {startY + (endY - startY) * move}px)"
          >
            {line}
          </div>
        {/each}
      </div>
    {/if}
  {/if}

  {#if slide > 0 && time < 22.92}
    <div style:transform="translateX({format.width * (1 - slide)}px)">
      {#each [true, false] as pdf (pdf)}
        {@const leave = ramp(22.27, 0.38)}
        {@const show = pdf ? rise(17, 0.38) * (1 - leave) : 1 - ramp(16.65, 0.35)}
        {#if pdf ? time >= 16.62 : turn < 1}
          <div class="film-title" style={lift(show, pdf ? 57 : -57)}>
            {#if pdf}{copy.pdf[0]}<br /><em>{copy.pdf[1]}</em>
            {:else}{copy.web[0]}<br /><em>{copy.web[1]}</em>{/if}
          </div>
          <div
            class="paper"
            style:opacity={pdf ? rise(16.62, 0.31) * (1 - leave) : 1}
            style:transform={pdf
              ? `translateY(${-130 * leave}px) rotate(${(1 - turn) * 3.7}deg)`
              : `perspective(1600px) translate3d(${290 * turn}px, ${-1080 * turn}px, ${120 * turn}px) rotateX(${-20 * turn}deg) rotate(${14 * turn}deg)`}
          >
            <div class="doc-header">
              <img src={iconUrl(pdf ? 'Preview' : 'TextEdit')} alt="" />
              {pdf ? copy.pdfFile : copy.docFile}
            </div>
            {#if pdf}
              <h2>{copy.pdfTitle}</h2>
              <div class="paragraph">
                {#each [0, 2] as i (i)}
                  {@const start = JOIN + 0.49 + i * 0.065}
                  {@const lineY = (i - (i / 2) * ramp(start, 0.68)) * 68}
                  {@const move = ramp(start + 0.065, 0.68)}
                  {@const nextY = (i + 1 - (1 + i / 2) * move) * 68}
                  <span style:top="{lineY}px">
                    {copy.lines[i]}<i style:opacity={marks}>↵</i>
                    <span
                      style:left="{easeOut(move) * 100}%"
                      style:top="{nextY - lineY}px"
                      style:padding-left="{english ? easeOut(move) * 0.25 : 0}em"
                    >
                      {copy.lines[i + 1]}{#if i === 0}<i style:opacity={marks}>↵</i>{/if}
                    </span>
                  </span>
                {/each}
              </div>
            {:else}
              <h2>{copy.docTitle}</h2>
              <div class="copy" style={lift(rise(11.79, 0.24), 15)}>
                <div class="formatted" style:clip-path="inset(0 0 0 {plain * 100}%)">
                  <span>{copy.route[0]}<u>{copy.route[1]}</u>{copy.route[2]}</span><br />
                  <span>{copy.route[3]}</span>
                </div>
                <div class="clean" style:clip-path="inset(0 {(1 - plain) * 100}% 0 0)">
                  {route}<br />{copy.route[3]}
                </div>
                <div
                  class="sweep"
                  style:left="{plain * 100}%"
                  style:opacity={Math.sin(plain * Math.PI)}
                ></div>
              </div>
            {/if}
          </div>
        {/if}
      {/each}
    </div>
  {/if}

  {#if time >= 22.45 && time < 25.6}
    <div class="film-title middle" style={lift(during(22.61, 25.57, 0.26))}>
      {copy.link[0]}<br /><em>{copy.link[1]}</em>
    </div>
  {/if}

  <div
    class="lens"
    style:opacity={slot.show}
    style:left="{slot.cx - (slot.width * slot.scale) / 2}px"
    style:top="{slot.cy - (slot.height * slot.scale) / 2}px"
    style:width="{slot.width * slot.scale}px"
    style:height="{slot.height * slot.scale}px"
    style:transform="translateY({(1 - slot.show) * 40}px) scale({0.93 + slot.show * 0.07})"
  >
    <div class="magnify" style:transform="scale({slot.scale}) translate({-slot.x}px, {-slot.y}px)">
      <iframe id="quickbar" title="ClipLeaf" src="/promo/quickbar.html?lang={lang}&film"></iframe>
      {#if pointer.show > 0}
        {@const delta = time - pointer.at}
        <div style:opacity={pointer.show}>
          <Cursor
            x={pointer.x}
            y={pointer.y}
            kind="arrow"
            ripple={delta < 0 || delta > 0.28 ? -1 : delta / 0.28}
          />
        </div>
      {/if}
    </div>
  </div>

  {#if time < 8.24}
    <div class="film-caption" style={lift(during(4.24, 6.34, 0.23))}>{copy.search}</div>
    <div class="film-caption" style={lift(during(6.22, 8.25, 0.22))}>
      {copy.paste}<kbd
        style:opacity={enter}
        style:transform="translateY({during(7.95, 8.2, 0.1) * 6}px)"
      >
        ↵
      </kbd>
    </div>
  {/if}
  {#if time >= 25.4 && time < THEMES}
    <div class="saved" style={lift(during(25.41, THEMES - 0.08))}>
      {copy.saved[0]}{#if portrait && english}<br />{/if}<em>{copy.saved[1]}</em>
    </div>
    <div class="address" style={lift(during(FAVORITE, THEMES - 0.06))}>
      {story.favorites[0].text}
    </div>
    <kbd class="return" style={lift(during(26.32, 27.12, 0.19))}>↵</kbd>
  {/if}

  <div class="palettes" style:opacity={1 - curtain}>
    {#each themes as theme, i (theme)}
      {@const wave = ramp(changes[i], 0.56)}
      <div class="palette {theme}" style:clip-path="circle({wave * 142}% at 95% 103%)">
        <h2>{story.themeNames[i]}</h2>
        <iframe title={story.themeNames[i]} src="/promo/quickbar.html?lang={lang}&theme={theme}"
        ></iframe>
      </div>
    {/each}
  </div>
  {#if time > LOGO - 0.47}
    <div class="finish">
      <img
        src={icon}
        alt=""
        style:opacity={curtain}
        style:transform="scale({0.7 + curtain * 0.3}) rotate({(curtain - 1) * 13}deg)"
      />
      <strong style={lift(rise(LOGO - 0.05))}>ClipLeaf</strong>
      <div class="promise" style={lift(rise(LOGO + 0.16, 0.68))}>{copy.promise}</div>
      <div class="privacy" style={lift(rise(LOGO + 0.42))}>
        {copy.privacy}
      </div>
      <div class="link" style={lift(rise(LOGO + 0.64))}>clipleaf.app</div>
    </div>
  {/if}
</div>
