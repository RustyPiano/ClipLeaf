import { invoke } from '@tauri-apps/api/core';
import { getAbortSignal, tick, untrack } from 'svelte';
import { i18n } from '$lib/i18n';
import type { ClipItem } from '$lib/types';
import { userError } from '$lib/utils/user-error';
import {
  canBeTemplate,
  fillTemplate,
  parseTemplate,
  templateValues,
  type Template,
} from '$lib/utils/template';
import { toastStore } from './toast.svelte';

export function selectionKind(items: ClipItem[]) {
  if (items.length < 2) return 'single';
  if (items.every((item) => item.contentType === 'image')) return 'stitch';
  if (items.every((item) => item.contentType === 'files')) return 'bundle';
  if (items.filter((item) => item.contentType === 'text').length > 1) return 'merge';
  return 'sequence';
}

type Entry = { id: string; text: string; template: Template | null };

class SelectionOutput {
  private entries = $state.raw<Entry[]>([]);
  private fields = $state.raw<Template['fields']>([]);
  values = $state<string[]>([]);
  option = $state(0);
  private direction = $state<boolean>();
  get horizontal() {
    return this.direction ?? localStorage.getItem('action-option-stitch') === '1';
  }
  set horizontal(value: boolean) {
    this.direction = value;
    localStorage.setItem('action-option-stitch', value ? '1' : '0');
  }
  needsInput = $state(false);
  beforeWarning?: () => void;
  warnEmpty?: () => boolean;
  pending = $state(false);
  error = $state('');
  ready: Promise<void> = Promise.resolve();

  get separator() {
    return ['\n', '\n\n', i18n.locale === 'zh-CN' ? '，' : ', ', ''][this.option];
  }

  get template(): Template | null {
    if (!this.fields.length) return null;
    const parts: Template['parts'] = [];
    let start = 0;
    for (const entry of this.entries) {
      if (parts.length) {
        parts.push({ text: this.separator, start });
        start += this.separator.length;
      }
      if (entry.template) {
        for (const part of entry.template.parts) parts.push({ ...part, start: start + part.start });
      } else parts.push({ text: entry.text, start });
      start += entry.text.length;
    }
    return { fields: this.fields, parts };
  }

  get replacements() {
    const templates = this.entries.filter((entry) => entry.template);
    if (!templates.length) return undefined;
    return Object.fromEntries(
      templates.map((entry) => [entry.id, fillTemplate(entry.template!, this.values)])
    );
  }

  get lines() {
    return this.entries.map(({ text, template }) =>
      template ? fillTemplate(template, this.values) : text
    );
  }

  get text() {
    return this.lines.join(this.separator);
  }

  async check() {
    await this.ready;
    if (this.error) {
      toastStore.add(this.error, 'error');
      return false;
    }
    if (!this.fields.length || this.values.every((value) => value.trim())) return true;
    this.beforeWarning?.();
    if (!this.warnEmpty) this.needsInput = true;
    await tick();
    return !!this.warnEmpty && !this.warnEmpty();
  }

  refresh(items: ClipItem[], signal: AbortSignal) {
    const previous = new Map(this.fields.map(({ name }, index) => [name, this.values[index]]));
    this.entries = [];
    this.fields = [];
    this.values = [];
    this.error = '';
    if (!items.length) {
      this.option = 0;
      this.needsInput = false;
    }
    const words = items.filter((item) => item.contentType === 'text');
    this.pending = !!words.length;
    this.ready = words.length
      ? this.load(words, previous, signal)
          .catch((error) => {
            if (!signal.aborted) this.error = userError(error);
          })
          .finally(() => {
            if (!signal.aborted) this.pending = false;
          })
      : Promise.resolve();
  }

  private async load(items: ClipItem[], previous: Map<string, string>, signal: AbortSignal) {
    const texts = await invoke<string[]>('preview_table_cells', {
      ids: items.map((item) => item.id),
    });
    if (signal.aborted) return;
    const fields: Template['fields'] = [];
    const indices = new Map<string, number>();
    const entries = items.map((item, i) => {
      const text = texts[i];
      const template = canBeTemplate(item) ? parseTemplate(text) : null;
      if (template) {
        const map = template.fields.map((field) => {
          let index = indices.get(field.name);
          if (index === undefined) {
            index = fields.length;
            fields.push(field);
            indices.set(field.name, index);
          }
          return index;
        });
        for (const part of template.parts)
          if (part.field !== undefined) part.field = map[part.field];
      }
      return { id: item.id, text, template };
    });
    const clipboard = fields.some((field) => field.automatic === 'clipboard')
      ? await invoke<string>('read_clipboard_text')
      : '';
    if (signal.aborted) return;
    this.entries = entries;
    this.fields = fields;
    this.values = templateValues({ fields, parts: [] }, clipboard, new Date()).map((value, i) =>
      fields[i].automatic ? value : (previous.get(fields[i].name) ?? value)
    );
  }
}

export const selectionOutput = new SelectionOutput();

export function trackSelectionOutput(selected: () => ClipItem[]) {
  const key = $derived(
    JSON.stringify(selected().map((item) => [item.id, item.timestamp, item.isPinned]))
  );
  $effect.pre(() => {
    void key;
    const signal = getAbortSignal();
    untrack(() => selectionOutput.refresh(selected(), signal));
  });
}
