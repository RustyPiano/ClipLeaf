<script lang="ts">
  import { i18n } from '$lib/i18n';
  import { encode as encodeQrCode } from 'uqr';

  let { text }: { text: string } = $props();
  const t = $derived(i18n.t);
  const qrCode = $derived.by(() => {
    const { data, size } = encodeQrCode(text.trim(), { ecc: 'M', border: 3 });
    let path = '';
    data.forEach((row, y) =>
      row.forEach((dark, x) => {
        if (dark) path += `M${x} ${y}h1v1h-1z`;
      })
    );
    return { size, path };
  });
</script>

<div class="flex h-full items-center justify-center">
  <svg
    viewBox="0 0 {qrCode.size} {qrCode.size}"
    class="h-44 w-44 flex-none rounded-lg border border-border"
    shape-rendering="crispEdges"
    role="img"
    aria-label={t.qrCode}
  >
    <rect width={qrCode.size} height={qrCode.size} fill="#fff" />
    <path d={qrCode.path} fill="#000" />
  </svg>
</div>
