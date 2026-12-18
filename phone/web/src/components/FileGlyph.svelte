<script lang="ts">
  import {
    File,
    FileArchive,
    FileImage,
    FileMusic,
    FileSpreadsheet,
    FileText,
    FileVideoCamera,
  } from 'lucide-svelte';

  let { mime, name, class: className }: { mime: string; name: string; class?: string } = $props();

  const extension = $derived(name.split('.').pop()?.toLowerCase() ?? '');
  const Icon = $derived.by(() => {
    if (mime.startsWith('image/')) return FileImage;
    if (mime.startsWith('video/')) return FileVideoCamera;
    if (mime.startsWith('audio/')) return FileMusic;
    if (['zip', 'rar', '7z', 'gz', 'tar', 'tgz'].includes(extension)) return FileArchive;
    if (['xls', 'xlsx', 'csv', 'numbers', 'tsv'].includes(extension)) return FileSpreadsheet;
    if (
      mime.startsWith('text/') ||
      ['pdf', 'doc', 'docx', 'pages', 'md', 'rtf'].includes(extension)
    ) {
      return FileText;
    }
    return File;
  });
</script>

<Icon class={className} strokeWidth={1.5} aria-hidden="true" />
