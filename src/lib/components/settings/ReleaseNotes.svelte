<script lang="ts">
  import { lexer, type Token } from 'marked';
  import { i18n } from '$lib/i18n';

  let { body, openUrl }: { body: string; openUrl: (url: string) => void } = $props();

  const notes = $derived.by(() => {
    const [zh, en] = body.split(/^---[ \t]*\r?$/m);
    const tokens = lexer((i18n.locale === 'en' ? (en ?? zh) : zh).trim());
    const first = tokens[0];
    if (first?.type === 'heading' && first.depth <= 2 && /^ClipLeaf v\d/.test(first.text)) {
      return tokens.slice(1);
    }
    return tokens;
  });
</script>

{#snippet content(tokens: Token[] = [])}
  {#each tokens as token (token)}
    {#if token.type === 'heading'}
      <h4 class="font-medium">{@render content(token.tokens)}</h4>
    {:else if token.type === 'list'}
      <svelte:element
        this={token.ordered ? 'ol' : 'ul'}
        start={token.ordered ? token.start : undefined}
        class={['space-y-1 pl-4', token.ordered ? 'list-decimal' : 'list-disc']}
      >
        {#each token.items as item (item)}
          <li>{@render content(item.tokens)}</li>
        {/each}
      </svelte:element>
    {:else if token.type === 'paragraph'}
      <p>{@render content(token.tokens)}</p>
    {:else if token.type === 'strong'}
      <strong class="font-semibold">{@render content(token.tokens)}</strong>
    {:else if token.type === 'codespan'}
      <code class="rounded bg-muted px-1">{token.text}</code>
    {:else if token.type === 'link'}
      <button
        type="button"
        class="text-primary underline underline-offset-2"
        onclick={() => openUrl(token.href)}
      >
        {@render content(token.tokens)}
      </button>
    {:else if token.type === 'br'}
      <br />
    {:else if 'tokens' in token && token.tokens}
      {@render content(token.tokens)}
    {:else if 'text' in token}
      {token.text}
    {/if}
  {/each}
{/snippet}

<div class="space-y-1.5 text-xs leading-relaxed text-foreground [overflow-wrap:anywhere]">
  {@render content(notes)}
</div>
