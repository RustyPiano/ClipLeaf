<script lang="ts">
  import { Folder, MousePointer2 } from 'lucide-svelte';
</script>

<div class="scene" aria-hidden="true">
  <div class="folder"><Folder class="size-full" strokeWidth={1.25} /></div>
  <div class="pocket"></div>
  <div class="paper first"><i></i><i></i><i></i></div>
  <div class="paper second"><i></i><i></i><i></i></div>
  <div class="pointer"><MousePointer2 class="size-full" strokeWidth={1.5} /></div>
</div>

<style>
  .scene {
    position: relative;
    overflow: hidden;
    aspect-ratio: 560 / 350;
    container-type: inline-size;
    background: var(--quickbar-bg);
  }
  .scene > * {
    position: absolute;
  }
  .pocket {
    left: 36cqw;
    top: 16.25cqw;
    width: 30cqw;
    height: 30cqw;
    border: 1px solid var(--quickbar-border);
    border-radius: 4cqw;
    background: var(--card);
    box-shadow: 0 1cqw 3cqw rgb(0 0 0 / 14%);
  }
  .folder {
    right: 5cqw;
    top: 21.25cqw;
    width: 20cqw;
    height: 20cqw;
    color: var(--muted-foreground);
  }
  .paper {
    display: flex;
    left: 6cqw;
    width: 14cqw;
    height: 18cqw;
    flex-direction: column;
    gap: 1.6cqw;
    padding: 2.4cqw 2cqw;
    border-radius: 0.8cqw;
    background: var(--card);
    box-shadow:
      0 0 0 1px var(--quickbar-border),
      0 0.6cqw 1.6cqw rgb(0 0 0 / 16%);
    transform: var(--packed);
  }
  .paper i {
    height: 1.2cqw;
    border-radius: 1cqw;
    background: color-mix(in srgb, var(--foreground) 22%, transparent);
  }
  .paper i:first-child {
    height: 4cqw;
    border-radius: 0.5cqw;
    background: var(--tint);
  }
  .paper i:last-child {
    width: 60%;
  }
  .first {
    --tint: #7fa5d8;
    --packed: translate(37cqw, 14.5cqw) rotate(-6deg);
    top: 7.75cqw;
  }
  .second {
    --tint: #e2a56c;
    --packed: translate(38.5cqw, -13cqw) rotate(4deg);
    top: 35.25cqw;
  }
  .pointer {
    left: 0;
    top: 0;
    width: 7cqw;
    height: 7cqw;
    color: var(--foreground);
    opacity: 0;
  }
  .pointer :global(svg) {
    fill: var(--card);
  }
  @media (prefers-reduced-motion: no-preference) {
    .scene > * {
      animation: 7s ease-in-out infinite;
    }
    .pointer {
      animation-name: point;
    }
    .first {
      animation-name: first;
    }
    .second {
      animation-name: second;
    }
    .pocket {
      animation-name: pocket;
    }
    .folder {
      animation-name: folder;
    }
  }
  @keyframes point {
    0% {
      opacity: 0;
      transform: translate(24cqw, 32cqw);
    }
    4% {
      opacity: 1;
    }
    9%,
    11% {
      transform: translate(13cqw, 17cqw);
    }
    14%,
    20% {
      transform: translate(24cqw, 19cqw);
    }
    17%,
    23% {
      transform: translate(14cqw, 19cqw);
    }
    27% {
      transform: translate(24cqw, 19cqw);
    }
    36%,
    39% {
      transform: translate(50cqw, 31.5cqw);
    }
    46%,
    48% {
      transform: translate(13cqw, 44.5cqw);
    }
    57%,
    63% {
      transform: translate(51.5cqw, 31.5cqw);
    }
    76%,
    82% {
      opacity: 1;
      transform: translate(86cqw, 32cqw);
    }
    90%,
    100% {
      opacity: 0;
      transform: translate(80cqw, 48cqw);
    }
  }
  @keyframes first {
    0% {
      opacity: 0;
      transform: none;
    }
    4% {
      opacity: 1;
    }
    11% {
      transform: none;
    }
    14%,
    20%,
    27% {
      transform: translate(11cqw, 2cqw);
    }
    17%,
    23% {
      transform: translate(1cqw, 2cqw);
    }
    36% {
      transform: translate(37cqw, 14.5cqw);
    }
    39%,
    63% {
      transform: var(--packed);
    }
    76%,
    79% {
      opacity: 1;
      transform: translate(71.5cqw, 15cqw) rotate(-6deg);
    }
    84%,
    100% {
      opacity: 0;
      transform: translate(71.5cqw, 15cqw) rotate(-6deg) scale(0.5);
    }
  }
  @keyframes second {
    0% {
      opacity: 0;
      transform: none;
    }
    4% {
      opacity: 1;
    }
    48% {
      transform: none;
    }
    57% {
      transform: translate(38.5cqw, -13cqw);
    }
    60%,
    63% {
      transform: var(--packed);
    }
    76%,
    79% {
      opacity: 1;
      transform: translate(73cqw, -12.5cqw) rotate(4deg);
    }
    84%,
    100% {
      opacity: 0;
      transform: translate(73cqw, -12.5cqw) rotate(4deg) scale(0.5);
    }
  }
  @keyframes pocket {
    0%,
    22% {
      opacity: 0;
      transform: translateX(-3cqw);
    }
    26%,
    31% {
      opacity: 1;
      transform: none;
      background: var(--card);
      border-color: var(--quickbar-border);
    }
    33%,
    36% {
      background: var(--qb-pick);
      border-color: var(--pin-accent);
    }
    39%,
    52% {
      background: var(--card);
      border-color: var(--quickbar-border);
    }
    54%,
    57% {
      background: var(--qb-pick);
      border-color: var(--pin-accent);
    }
    60%,
    79% {
      opacity: 1;
      background: var(--card);
      border-color: var(--quickbar-border);
    }
    83%,
    100% {
      opacity: 0;
    }
  }
  @keyframes folder {
    0%,
    72% {
      color: var(--muted-foreground);
      transform: none;
    }
    76%,
    79% {
      color: var(--pin-accent);
      transform: scale(1.08);
    }
    86%,
    100% {
      color: var(--muted-foreground);
      transform: none;
    }
  }
</style>
