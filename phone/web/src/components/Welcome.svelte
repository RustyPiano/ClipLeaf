<script lang="ts">
  import { fade } from '$lib/motion';
  import { t } from '../lib/i18n';

  let { onchoose }: { onchoose: () => void } = $props();
</script>

<div
  out:fade
  data-welcome
  class="welcome absolute inset-0 flex flex-col items-center justify-center px-8 text-center"
>
  <img src="./apple-touch-icon.png" alt="" class="mb-4 size-16" />
  <p class="max-w-[17rem] text-[15px] leading-[22px] text-balance text-muted-foreground">
    {#each t.empty.split(/(?<=，)/) as part (part)}
      <span class="inline-block">{part}</span>
    {/each}
  </p>
  <button
    type="button"
    class="press mt-5 h-11 rounded-full bg-primary px-6 text-[15px] font-medium text-primary-foreground"
    onclick={onchoose}
  >
    {t.choose}
  </button>
</div>

<style>
  .welcome {
    container-type: size;
  }

  @container (height < 220px) {
    img {
      display: none;
    }
  }

  @container (height < 130px) {
    p {
      display: none;
    }

    button {
      margin-top: 0;
    }
  }
</style>
