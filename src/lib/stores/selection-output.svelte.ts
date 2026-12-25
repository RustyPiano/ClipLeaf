import { invoke } from '@tauri-apps/api/core';
import { untrack } from 'svelte';
import { i18n } from '$lib/i18n';
import type { ClipItem } from '$lib/types';
import { MERGE_LIMIT_ERROR } from '$lib/utils/user-error';
import {
  canBeTemplate,
  fillTemplate,
  parseTemplate,
  templateValues,
  templateFits,
  MAX_MERGE_BYTES,
  type Template,
} from '$lib/utils/template';
import { selectionStore } from './selection.svelte';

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
  initialValues = $state.raw<string[]>([]);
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
  private sameSize = $state<boolean>();
  get align() {
    return this.sameSize ?? localStorage.getItem('stitch-align') !== '0';
  }
  set align(value: boolean) {
    this.sameSize = value;
    localStorage.setItem('stitch-align', value ? '1' : '0');
  }
  pending = $state(false);
  private loadError = $state.raw<unknown>();
  get error() {
    const template = this.template;
    return (
      this.loadError ??
      (template && !templateFits(template, this.values) ? MERGE_LIMIT_ERROR : undefined)
    );
  }

  preview = async () => {
    await this.read();
    if (this.error) throw this.error;
    return this.text;
  };

  private texts = new Map<string, { timestamp: number; text: Promise<string> }>();
  private words: ClipItem[] = [];
  private request?: Promise<void>;
  revision = $state(0);

  invalidate(id: string) {
    if (this.texts.delete(id)) this.revision++;
  }

  read() {
    if (!this.request) {
      const words = this.words;
      this.loadError = undefined;
      this.pending = true;
      this.request = this.load(words)
        .catch((error) => {
          if (this.words === words) this.loadError = error;
        })
        .finally(() => {
          if (this.words !== words) return;
          this.pending = false;
          if (this.loadError) this.request = undefined;
        });
    }
    return this.request;
  }

  async check(revision: number) {
    while (selectionStore.isCurrentUse(revision)) {
      const request = this.read();
      await request;
      if (!selectionStore.isCurrentUse(revision)) return false;
      if (this.error) throw this.error;
      if (this.request === request) return true;
    }
    return false;
  }

  get separator() {
    return ['\n', '\n\n', i18n.locale === 'zh-CN' ? '，' : ', ', ''][this.option];
  }

  get template(): Template | null {
    if (!this.fields.length) return null;
    const parts: Template['parts'] = [];
    let start = 0;
    for (const [index, entry] of this.entries.entries()) {
      if (index && this.separator) {
        parts.push({ text: this.separator, start });
        start += this.separator.length;
      }
      if (entry.template) {
        for (const part of entry.template.parts) parts.push({ ...part, start: start + part.start });
      } else if (entry.text) parts.push({ text: entry.text, start });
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

  get canRetry() {
    return !!this.loadError;
  }

  get hasPreview() {
    return this.entries.length > 0;
  }

  text = $derived(this.lines.join(this.separator));

  refresh(items: ClipItem[]) {
    const words = items.filter((item) => item.contentType === 'text');
    const selected = new Map(words.map((item) => [item.id, item.timestamp]));
    for (const [id, entry] of this.texts) {
      if (selected.get(id) !== entry.timestamp) this.texts.delete(id);
    }
    this.words = words;
    this.request = words.length ? undefined : Promise.resolve();
    this.pending = false;
    this.loadError = undefined;
    if (!words.length) {
      this.entries = [];
      this.fields = [];
      this.initialValues = [];
      this.values = [];
    }
    if (!items.length) this.option = 0;
  }

  private async load(items: ClipItem[]) {
    if (items.reduce((size, item) => size + item.contentBytes, 0) > MAX_MERGE_BYTES) {
      throw new Error(MERGE_LIMIT_ERROR);
    }
    const missing = items.filter(({ id }) => !this.texts.has(id));
    if (missing.length) {
      const batch = invoke<string[]>('preview_table_cells', { ids: missing.map(({ id }) => id) });
      for (const [index, { id, timestamp }] of missing.entries()) {
        const text = batch
          .then((values) => values[index])
          .catch((error) => {
            if (this.texts.get(id)?.text === text) this.texts.delete(id);
            throw error;
          });
        this.texts.set(id, { timestamp, text });
      }
    }
    const texts = await Promise.all(items.map(({ id }) => this.texts.get(id)!.text));
    if (this.words !== items) return;
    const previous = new Map(this.fields.map(({ name }, i) => [name, i]));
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
    const clipboard = fields.some(
      (field) => field.automatic === 'clipboard' && !previous.has(field.name)
    )
      ? await invoke<string>('read_clipboard_text')
      : '';
    if (this.words !== items) return;
    this.entries = entries;
    if (fields.length === previous.size && fields.every(({ name }, i) => previous.get(name) === i))
      return;
    this.fields = fields;
    const initial = templateValues({ fields, parts: [] }, clipboard, new Date());
    const values = initial.slice();
    for (const [i, field] of fields.entries()) {
      const index = previous.get(field.name);
      if (index === undefined) continue;
      initial[i] = this.initialValues[index];
      values[i] = this.values[index];
    }
    this.initialValues = initial;
    this.values = values;
  }
}

export const selectionOutput = new SelectionOutput();

export function trackSelectionOutput(selected: () => ClipItem[], visible: () => boolean) {
  const key = $derived(
    JSON.stringify([
      selectionOutput.revision,
      ...selected().map((item) => [item.id, item.timestamp, item.isPinned, item.imageVersion]),
    ])
  );
  $effect.pre(() => {
    void key;
    untrack(() => selectionOutput.refresh(selected()));
  });
  $effect.pre(() => {
    void key;
    if (visible()) untrack(() => void selectionOutput.read());
  });
  return () => key;
}
