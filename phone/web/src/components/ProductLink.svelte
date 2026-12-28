<script lang="ts">
  import { t } from '../lib/i18n';
</script>

<a
  href={t.website}
  target="_blank"
  rel="noopener"
  class="press inline-flex min-h-11 max-w-full items-center justify-center gap-2 rounded-full px-2 text-[13px] leading-[18px] text-balance text-muted-foreground active:bg-secondary"
>
  <img src="./apple-touch-icon.png" alt="" class="size-5 shrink-0" />
  {t.product}
</a>
<a
  href="./license.txt"
  target="_blank"
  rel="license noopener"
  class="press inline-flex min-h-11 items-center rounded-full px-2 text-[13px] text-muted-foreground active:bg-secondary"
>
  {t.license}
</a>
