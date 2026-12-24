const types = {
  pdf: 'pdf',
  video: 'mp4 mov m4v mkv avi webm wmv flv mpg mpeg',
  audio: 'mp3 m4a wav flac aac ogg opus aiff caf',
  image: 'png jpg jpeg gif webp heic heif avif bmp tif tiff svg ico raw dng',
  archive: 'zip rar 7z tar gz tgz bz2 xz zst',
  document: 'doc docx pages odt rtf epub',
  text: 'txt md markdown log',
  sheet: 'xls xlsx csv tsv numbers ods',
  slides: 'ppt pptx key odp',
  design: 'psd ai sketch fig xd afdesign afphoto indd blend',
  package: 'app dmg pkg exe msi deb rpm appimage apk ipa iso',
  code: 'js mjs cjs jsx ts tsx svelte vue html htm css scss json jsonc yaml yml toml xml py rb rs go java kt swift c h cc cpp hpp cs php lua r sql sh bash zsh ps1 bat ipynb ini conf env lock',
};

export type FileType = keyof typeof types | 'other';

const byExtension = new Map(
  Object.entries(types).flatMap(([type, list]) =>
    list.split(' ').map((extension) => [extension, type as FileType] as const)
  )
);

export function fileType(extension: string): FileType {
  return byExtension.get(extension.toLowerCase()) ?? 'other';
}
