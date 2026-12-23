<script lang="ts">
  import type { Content, Span } from '$lib/split/model';
  import type { Template } from '$lib/utils/template';
  import { highlightSegments } from '$lib/utils/clip-items';
  import { textSize } from './parts';

  let {
    text,
    parts,
    selected,
    matches,
    template,
    code,
    blocks,
    rich,
    link,
    onFill,
  }: {
    text: string;
    parts: Span[];
    selected: ReadonlySet<number>;
    matches: [number, number][];
    template?: Template | null;
    code: boolean;
    blocks?: Content['blocks'];
    rich: boolean;
    link: boolean;
    onFill: (start: number) => void;
  } = $props();

  const hostname = $derived(
    link && URL.canParse(text) ? new URL(text).host.replace(/^www\./, '') : ''
  );
  const size = $derived(code || rich || link ? '' : textSize(text));

  const syntax =
    /(\/\/[^\n]*|'[^'\n]*'|"[^"\n]*"|\b(?:export|async|function|const|await|if|else|return|let|import|class|def|fn|pub|from|var|new|true|false|null)\b|\b\d+\b)/g;
  function tokenize(value: string, limit: number) {
    return value.split(syntax, limit + 1).map((token, index) => {
      let kind = '';
      if (index % 2) {
        if (token.startsWith('//')) kind = 'comment';
        else if (/^['"]/.test(token)) kind = 'string';
        else if (/^\d/.test(token)) kind = 'number';
        else kind = 'keyword';
      }
      return { token, kind };
    });
  }

  const runs = $derived.by(() => {
    const pieces =
      template?.parts ??
      (parts.length
        ? parts.map(({ start, end }) => ({ text: text.slice(start, end), start, field: undefined }))
        : [{ text, start: 0, field: undefined }]);
    let offset = 0;
    return pieces.map((part) => {
      while (offset < matches.length && matches[offset][1] <= part.start) offset++;
      let end = offset;
      while (end < matches.length && matches[end][0] < part.start + part.text.length) end++;
      const segments = highlightSegments(part.text, matches.slice(offset, end), {
        offset: part.start,
      });
      return { ...part, segments, style: rich && blocks?.get(part.text.trim()) };
    });
  });
  const colors = $derived.by(() => {
    if (!code || text.length >= 100000) return;
    let remaining = 3000;
    const tokens = [];
    for (const part of runs) {
      const line = [];
      for (const segment of part.segments) {
        const pieces = segment.match ? [] : tokenize(segment.text, remaining);
        remaining -= pieces.length;
        if (remaining < 0) return;
        line.push(pieces);
      }
      tokens.push(line);
    }
    return tokens;
  });
</script>

{#if hostname}<strong>{hostname}</strong>{/if}
<pre
  class={size}
  class:code
  class:rich
  class:link
  class:template={!!template}
  data-select-text>{#each runs as part, index (part.start)}{#if part.field !== undefined && template}{@const field =
        template.fields[part.field]}{#if field.automatic}<span class="automatic">{field.name}</span
        >{:else}<button
          type="button"
          class="slot"
          onmousedown={(e) => e.preventDefault()}
          onclick={() => onFill(part.start)}>{field.name}</button
        >{/if}{:else}<span
        data-part={parts.length ? index : undefined}
        class:picked={selected.has(index)}
        class:heading={part.style === 'heading'}
        class:bullet={part.style === 'bullet'}
        >{#each part.segments as segment, j (segment)}{#if segment.match}<mark class="qb-mark"
              >{segment.text}</mark
            >{:else if colors}{#each colors[index][j] as token (token)}<span class={token.kind}
                >{token.token}</span
              >{/each}{:else}{segment.text}{/if}{/each}</span
      >{/if}{/each}</pre>

<style>
  pre {
    margin: 0;
    font: 16px/1.8 var(--font-sans);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    user-select: text;
    -webkit-user-select: text;
    cursor: text;
  }
  pre ::selection,
  pre::selection {
    background: var(--qb-pick);
  }
  .short {
    font-size: 30px;
    line-height: 1.4;
    letter-spacing: -0.012em;
    font-weight: 600;
    padding-top: 10px;
  }
  .medium {
    font-size: 23px;
    line-height: 1.5;
    letter-spacing: -0.006em;
    font-weight: 500;
    padding-top: 6px;
  }
  .excerpt {
    font-size: 18.5px;
    line-height: 1.75;
  }
  .template {
    line-height: 2.1;
  }
  .slot {
    padding: 0 6px;
    margin: 0 2px;
    height: 28px;
    line-height: 28px;
    font-size: 15px;
    border-radius: 6px;
    color: var(--muted-foreground);
    background: var(--qb-pick);
    cursor: text;
    vertical-align: middle;
  }
  .slot:hover {
    box-shadow: inset 0 0 0 1.5px var(--pin-accent);
  }
  .automatic {
    background: var(--qb-hover);
    padding: 2px 5px;
    border-radius: 5px;
  }
  .code {
    font: 12.5px/1.75 var(--font-mono);
  }
  .rich {
    font-size: 15px;
    line-height: 1.7;
  }
  .heading {
    font-size: 21px;
    font-weight: 600;
    line-height: 1.4;
  }
  .bullet::before {
    content: '•';
    display: inline-block;
    width: 20px;
    text-align: center;
  }
  .keyword {
    color: light-dark(#8a3ea8, #d59bf0);
  }
  .number {
    color: light-dark(#1b6ec2, #86b9f5);
  }
  .string {
    color: light-dark(#2f7a3d, #93d0a0);
  }
  .comment {
    color: var(--muted-foreground);
  }
  strong {
    display: block;
    margin: 12px 0 10px;
    font-size: 24px;
    line-height: 1.35;
    letter-spacing: -0.01em;
    overflow-wrap: anywhere;
  }
  .link {
    font-size: 14px;
    line-height: 1.7;
    color: var(--muted-foreground);
  }
  [data-part] {
    border-radius: 4px;
    padding: 2px 0;
    box-decoration-break: clone;
    -webkit-box-decoration-break: clone;
  }
  @media (prefers-reduced-motion: no-preference) {
    [data-part] {
      transition: background-color 100ms;
    }
  }
  [data-part]:hover {
    background: var(--qb-hover);
  }
  [data-part].picked {
    background: var(--qb-pick);
  }
</style>
