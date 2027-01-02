import { invoke } from '@tauri-apps/api/core';
import { i18n } from '$lib/i18n';
import { toastStore } from '$lib/stores/toast.svelte';
import { userError } from './user-error';

export function websiteUrl(path = '') {
  return (i18n.locale === 'zh-CN' ? 'https://clipleaf.app/' : 'https://clipleaf.app/en/') + path;
}

export function openUrl(url: string) {
  invoke('open_url', { url }).catch((error) => toastStore.add(userError(error), 'error'));
}
