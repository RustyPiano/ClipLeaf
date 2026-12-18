<script lang="ts">
  let { size = 24 }: { size?: number | string } = $props();
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="2"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  <rect x="2" y="5" width="20" height="14" rx="3" />
  <path d="M2 15 9 5M7 19 17 5M15 19 22 9" />
</svg>
