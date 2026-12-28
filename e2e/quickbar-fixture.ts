import { Buffer } from 'node:buffer';
import type { Settings } from '../src/lib/types';
import { test, expect, type Locator, type Page } from '@playwright/test';
import { useTauriMock } from './tauri-mock';

export function useQuickbarMock() {
  useTauriMock('main', () => {
    const w = window as any;
    let initialHistory = true;
    let imageToken = 0;
    let keepOpen = false;
    w.pasteTarget = 'PowerPoint';
    const clips = Array.from({ length: 1001 }, (_, index) => ({
      id: `clip-${index}`,
      contentType: 'text',
      content: `Clipboard entry ${index}`,
      timestamp: Math.floor(Date.now() / 1000) - index * 60,
      copiedAt: null as number | null,
      sourceUrl: null as string | null,
      sourceDevice: null as string | null,
      isPinned: false,
      pinOrder: null as number | null,
      label: null as string | null,
      sourceApp: 'Editor',
      hasHtml: false,
      contentBytes: 20,
      fileCount: 0,
      isLink: false,
      imageVersion: undefined as string | undefined,
      imageWidth: null as number | null,
      imageHeight: null as number | null,
      hasQr: undefined as boolean | undefined,
    }));
    const isLinkText = (text: string) => /^\s*https?:\/\/\S+\s*$/.test(text);
    const searchExample = 'ＡＢＣ 设计评审';
    const searchPrefix = 'Project notes\n'.repeat(40) + '𠮷 ';
    const examples = [
      'Keep common actions close to the content.\n\nThe list should be easy to scan, with room for text and a consistent visual rhythm.',
      'https://developer.apple.com/design/human-interface-guidelines/',
      '',
      '{ "theme": "system", "autoPaste": true }',
      '',
      '周会纪要：确认搜索体验、鼠标操作与发布验收。',
      'bun run check && bun run test:ui',
      'Release notes — clipboard history and search improvements',
    ];
    examples.forEach((text, index) => {
      if (text) {
        clips[index].content = text;
        clips[index].isLink = isLinkText(text);
      }
    });
    const canvas = document.createElement('canvas');
    canvas.width = 80;
    canvas.height = 40;
    const context = canvas.getContext('2d')!;
    context.fillStyle = '#476ac7';
    context.fillRect(0, 0, 80, 40);
    context.fillStyle = '#d9e5ff';
    context.fillRect(12, 12, 56, 16);
    clips[1] = {
      ...clips[1],
      sourceApp: 'A Very Long Source Application Name That Forces Metadata Truncation',
    };
    clips[2] = {
      ...clips[2],
      contentType: 'image',
      content: '',
      imageVersion: 'original',
      contentBytes: 750 * 1024,
      imageWidth: 80,
      imageHeight: 40,
    };
    clips[4] = {
      ...clips[4],
      contentType: 'files',
      content: JSON.stringify(['/tmp/report.pdf', '/tmp/budget.xlsx']),
      fileCount: 2,
    };
    clips[3].hasHtml = true;
    clips[9] = { ...clips[2], id: 'clip-9', timestamp: clips[9].timestamp, hasQr: false };
    const agenda = document.createElement('canvas');
    agenda.width = 800;
    agenda.height = 520;
    const pen = agenda.getContext('2d')!;
    pen.fillStyle = '#fcfbf8';
    pen.fillRect(0, 0, agenda.width, agenda.height);
    pen.fillStyle = '#d9d5cb';
    pen.fillRect(68, 175, 664, 2);
    const agendaLines = ['Team meeting', 'Review  design notes', 'Review launch dates'].map(
      (text, row) => {
        pen.font = row ? '42px sans-serif' : 'bold 56px sans-serif';
        pen.fillStyle = row ? '#344459' : '#173c32';
        const baseline = 120 + row * 130;
        pen.fillText(text, 68, baseline);
        const segments = Array.from(text.matchAll(/\S+/g), (match) => {
          const start = match.index!;
          const metrics = pen.measureText(match[0]);
          return {
            start,
            end: start + match[0].length,
            x: (68 + pen.measureText(text.slice(0, start)).width) / agenda.width,
            y: (baseline - metrics.actualBoundingBoxAscent - 5) / agenda.height,
            width: metrics.width / agenda.width,
            height:
              (metrics.actualBoundingBoxAscent + metrics.actualBoundingBoxDescent + 10) /
              agenda.height,
          };
        });
        return { text, segments };
      }
    );
    clips[9].imageWidth = 800;
    clips[9].imageHeight = 520;
    const annotations = new Map<string, string>();
    const imageText = (id: string) =>
      id === 'clip-9' && !w.recognizing && !annotations.has(id) ? agendaLines : [];
    clips[6] = { ...clips[6], label: 'Build gate' };
    clips[7] = {
      ...clips[7],
      contentType: 'files',
      content: JSON.stringify(['/tmp/report.pdf', '/tmp/budget.xlsx']),
      fileCount: 3,
    };
    clips[8] = {
      ...clips[8],
      contentType: 'files',
      content: JSON.stringify(['C:\\Users\\me\\report.docx']),
      fileCount: 1,
    };
    clips[22].copiedAt = clips[500].timestamp - 0.375;
    const browserIcon = document.createElement('canvas');
    browserIcon.width = browserIcon.height = 32;
    const brush = browserIcon.getContext('2d')!;
    brush.fillStyle = '#2f7d5b';
    brush.beginPath();
    brush.arc(16, 16, 15, 0, Math.PI * 2);
    brush.fill();
    brush.fillStyle = '#f4f1e6';
    brush.beginPath();
    brush.arc(16, 16, 6, 0, Math.PI * 2);
    brush.fill();
    const extraDetails: Record<string, object> = {};
    w.loadMetadataExamples = () => {
      const now = Date.now() / 1000;
      const tracked =
        'https://www.bilibili.com/video/BV1q5CLzcEaV/?spm_id_from=333.1007.tianma.1-1-1.click&vd_source=2c8f7f0b1a9d';
      const cleaned = 'https://www.youtube.com/watch?v=aqz-KE-bpKQ';
      const notes = [
        'Writing guidelines',
        '',
        'Use plain words that people already know, and name controls by what they do.',
        'Keep labels short so they scan well in narrow windows.',
        'Write errors that explain what happened and how to fix it.',
        'Leave out decoration that does not help people finish the task.',
      ].join('\n');
      const examples = [
        {
          id: 'meta-tracked',
          text: tracked,
          sourceUrl: 'https://www.bilibili.com/video/BV1q5CLzcEaV/',
          copiedAt: now - 20,
          isLink: true,
          hasHtml: false,
        },
        {
          id: 'meta-cleaned',
          text: cleaned,
          sourceUrl: 'https://news.ycombinator.com/item?id=42',
          copiedAt: now - 5 * 60,
          isLink: true,
          hasHtml: false,
        },
        {
          id: 'meta-notes',
          text: notes,
          sourceUrl: 'https://developer.apple.com/design/human-interface-guidelines/writing',
          copiedAt: now - 25 * 60,
          isLink: false,
          hasHtml: true,
        },
      ];
      extraDetails['meta-tracked'] = {
        cleanedText: 'https://www.bilibili.com/video/BV1q5CLzcEaV/',
        originalText: null,
      };
      extraDetails['meta-cleaned'] = {
        cleanedText: null,
        originalText: cleaned + '&si=Xk2s9a8LmQ',
        removedTracking: ['si'],
        reportSites: ['youtube.com'],
        reportParams: ['si'],
      };
      clips.unshift(
        ...examples.map(({ text, ...example }, index) => {
          const bytes = new TextEncoder().encode(text);
          return {
            ...clips[0],
            ...example,
            contentType: 'text',
            content: text,
            contentBytes: bytes.length,
            timestamp: now + 3 - index,
            sourceApp: 'Google Chrome',
            sourceDevice: null,
            fileCount: 0,
          };
        })
      );
      w.emitTestEvent('clips-used', null);
    };
    const remoteFiles = [
      { name: 'notes.pdf', bytes: 2048, directory: false },
      { name: 'Archive.zip', bytes: 0, directory: true },
    ];
    w.loadTemplate = (text: string, clipboard: string) => {
      w.clipboardText = clipboard;
      const bytes = new TextEncoder().encode(text);
      clips.unshift({
        ...clips[0],
        id: 'template',
        content: text,
        contentBytes: bytes.length,
        isPinned: true,
        pinOrder: 1,
        hasHtml: true,
      });
      w.emitTestEvent('clips-used', null);
    };
    const forget = (id: string) => {
      const index = clips.findIndex((item) => item.id === id);
      if (index >= 0) clips.splice(index, 1);
    };
    w.recopyDeleted = () =>
      w.capture({ ...deleted!.item, id: 'recopy', timestamp: Date.now() / 1000 + 1 });
    w.capture = (item: (typeof clips)[number]) => {
      forget(item.id);
      clips.unshift(item);
      w.emitTestEvent('clipboard-changed', item);
    };
    w.trim = (id: string) => {
      forget(id);
      w.emitTestEvent('history-trimmed', [id]);
    };
    w.splitExample = (text: string, html: string | null) => {
      const bytes = new TextEncoder().encode(text);
      clips[1] = {
        ...clips[0],
        id: 'split-example',
        timestamp: clips[1].timestamp,
        content: text,
        contentBytes: bytes.length,
        hasHtml: html !== null,
      };
      w.splitHtml = html;
      w.emitTestEvent('clips-used', null);
    };
    w.loadFolder = () => {
      clips[0] = {
        ...clips[0],
        id: 'folder',
        contentType: 'files',
        content: JSON.stringify(['/Users/me/Projects']),
        fileCount: 1,
      };
      w.emitTestEvent('clips-used', null);
    };
    w.loadRemoteFiles = () => {
      w.syncStatus.devices = [w.peer];
      for (const index of [0, 1]) {
        const id = 'remote-' + index;
        w.remote[id] = { ready: false, online: true, changed: false, received: 0, total: 2048 };
        clips[index] = {
          ...clips[index],
          id,
          contentType: 'files',
          sourceDevice: w.peer.name,
          content: JSON.stringify(remoteFiles.map((file) => file.name)),
          fileCount: 2,
          contentBytes: 2048,
          isLink: false,
        };
      }
      w.emitTestEvent('clips-used', null);
    };
    let deleted: { index: number; item: (typeof clips)[number] } | undefined;
    const appIcon = canvas.toDataURL();
    const composites = new Map<string, string>();
    const originals = new Map([['clip-9', agenda.toDataURL()]]);
    const thumbnails = new Map<string, string>();
    let revision = 0;
    w.readImage = (kind: string, id: string) => {
      if (kind === 'thumb')
        return thumbnails.get(id) ?? (id === 'clip-9' ? originals.get(id) : appIcon);
      return composites.get(id) ?? originals.get(id) ?? w.qrImage ?? appIcon;
    };
    const imageSizes = new Map([
      ['clip-2', { width: 80, height: 40 }],
      ['clip-9', { width: 800, height: 520 }],
    ]);
    w.annotationImage = (width: number, height: number, contrast = false) => {
      const source = document.createElement('canvas');
      source.width = width;
      source.height = height;
      const ctx = source.getContext('2d')!;
      ctx.scale(width / 640, height / 416);
      ctx.fillStyle = '#ffffff';
      ctx.fillRect(0, 0, 640, 416);
      ctx.fillStyle = '#f4f6f9';
      ctx.fillRect(0, 0, 150, 416);
      ctx.fillStyle = '#18181b';
      ctx.font = 'bold 16px system-ui';
      ctx.fillText('Export data', 178, 44);
      ctx.font = '12px system-ui';
      ctx.fillText('Project settings', 14, 44);
      ctx.fillText('Choose the data you want to export.', 178, 83);
      for (const [i, name] of ['Orders', 'Customers', 'Refunds'].entries()) {
        ctx.fillText(name, 178, 155 + i * 54);
        ctx.strokeStyle = '#e8ebef';
        ctx.strokeRect(178, 170 + i * 54, 432, 1);
      }
      ctx.fillStyle = '#3071f4';
      ctx.fillRect(532, 326, 78, 36);
      ctx.fillStyle = '#ffffff';
      ctx.fillText('Export', 551, 348);
      if (contrast) {
        const gradient = ctx.createLinearGradient(220, 0, 520, 0);
        gradient.addColorStop(0, '#202636');
        gradient.addColorStop(1, '#fafafa');
        ctx.fillStyle = gradient;
        ctx.fillRect(220, 120, 300, 180);
      }
      originals.set('clip-2', source.toDataURL());
      imageSizes.set('clip-2', { width, height });
    };
    w.captureImage = (id: string, source: HTMLCanvasElement) => {
      const { width, height } = source;
      const scale = Math.min(1, 256 / Math.max(width, height));
      const thumbnail = document.createElement('canvas');
      thumbnail.width = Math.max(1, Math.round(width * scale));
      thumbnail.height = Math.max(1, Math.round(height * scale));
      thumbnail.getContext('2d')!.drawImage(source, 0, 0, thumbnail.width, thumbnail.height);
      originals.set(id, source.toDataURL());
      thumbnails.set(id, thumbnail.toDataURL());
      imageSizes.set(id, { width, height });
      w.capture({
        ...clips.find((entry) => entry.id === 'clip-9')!,
        id,
        timestamp: Date.now() / 1000,
        imageWidth: width,
        imageHeight: height,
      });
    };
    const defaults: Settings = {
      globalShortcut: 'CommandOrControl+Shift+V',
      pinnedShortcut: null,
      previousShortcut: null,
      autoPaste: true,
      pasteFormat: 'original',
      ignoreConcealed: true,
      maxHistoryItems: 10000,
      historyRetentionDays: 0,
      trayTextLength: 70,
      trayLabelsOnly: false,
      hideTrayRecent: false,
      maxPinnedInTray: 5,
      maxRecentInTray: 20,
      customDataPath: null,
      enableAutostart: false,
      locale: 'en',
      followSystemLocale: false,
      ignoredApps: [],
      skipSecrets: true,
      maxTextBytes: 2000000,
      maxImageDimension: 4096,
      capturePaused: false,
      onboardingCompleted: true,
      autoCheckUpdates: true,
      shareUsageStats: true,
      trayClickOpensQuickbar: false,
      winVOpensQuickbar: false,
      cleanTrackingLinks: false,
      trackingExcludedDomains: [],
    };
    let settings = { ...defaults };
    w.__setPasteFormat = (value: Settings['pasteFormat']) => {
      settings.pasteFormat = value;
    };
    const favorites = () =>
      clips
        .filter((item) => item.isPinned)
        .sort((a, b) => (a.pinOrder ?? Infinity) - (b.pinOrder ?? Infinity));
    w.tieFavorites = () => {
      clips[1].pinOrder = clips[2].pinOrder = 1;
      clips[2].timestamp = clips[1].timestamp + 1;
    };
    return async (cmd: string, args: any) => {
      if (cmd === 'set_quickbar_keep_open') {
        keepOpen = args.enabled;
        return null;
      }
      if (cmd === 'recent_source_apps') return ['Editor'];
      if (cmd === 'quickbar_target_name') return w.pasteTarget;
      if (cmd === 'read_clipboard_text') return w.clipboardText;
      if (cmd === 'shortcut_failures') return [];
      if (cmd === 'set_capture_paused') {
        w.paused = args.paused;
        w.emitTestEvent('settings-changed');
        return null;
      }
      if (cmd === 'get_settings')
        return {
          ...structuredClone(settings),
          autoPaste: w.autoPaste ?? settings.autoPaste,
          capturePaused: w.paused ?? settings.capturePaused,
          locale: w.locale ?? settings.locale,
        };
      if (cmd === 'get_current_data_path') return '/qa/data';
      if (cmd === 'update_settings') {
        if (w.failSettings) throw new Error('Save failed');
        settings = args.settings
          ? { ...settings, ...structuredClone(args.settings) }
          : structuredClone(defaults);
        w.autoPaste = settings.autoPaste;
        w.paused = settings.capturePaused;
        w.locale = settings.locale;
        w.emitTestEvent('settings-changed');
        return { settings: structuredClone(settings), warning: null };
      }
      if (cmd === 'get_update_status')
        return {
          available: false,
          currentVersion: '2.5.3',
          latestVersion: null,
          body: null,
          date: null,
        };
      if (cmd === 'check_accessibility_permission') return { pane: 'accessibility', level: 'full' };
      if (cmd === 'get_app_icon')
        return args.name === 'Editor'
          ? appIcon
          : args.name === 'Google Chrome'
            ? browserIcon.toDataURL()
            : null;
      if (cmd === 'get_pinned_clips') return structuredClone(favorites());
      if (cmd === 'move_pinned' || cmd === 'reorder_pinned') {
        if (w.failMove) throw new Error('Move failed');
        const pinned = favorites();
        const from = pinned.findIndex((item) => item.id === args.id);
        if (from < 0) throw new Error('Not a favorite');
        const [item] = pinned.splice(from, 1);
        let to = 0;
        if (cmd === 'reorder_pinned') to = Math.max(0, from + (args.direction === 'up' ? -1 : 1));
        else if (args.after !== null) {
          to = pinned.findIndex((entry) => entry.id === args.after) + 1;
          if (!to) throw new Error('Missing favorite');
        }
        pinned.splice(to, 0, item);
        pinned.forEach((entry, index) => (entry.pinOrder = index + 1));
        return null;
      }
      const matchesFilter = (item: (typeof clips)[number], filter?: string) => {
        if (args.sourceApp && item.sourceApp !== args.sourceApp) return false;
        if (!filter || filter === 'all') return true;
        if (filter === 'image') return item.contentType === 'image';
        if (filter === 'files') return item.contentType === 'files';
        if (filter === 'text') return item.contentType === 'text';
        if (filter === 'link') return item.contentType === 'text' && item.isLink;
        return true;
      };
      if (cmd === 'get_recent_clips') {
        if (initialHistory) {
          initialHistory = false;
          setTimeout(() => w.emitTestEvent('quickbar-opened'), 5);
        }
        await new Promise((resolve) => setTimeout(resolve, 30));
        const pool = clips.filter((item) => !item.isPinned && matchesFilter(item, args.filter));
        const start = args.beforeId ? pool.findIndex((item) => item.id === args.beforeId) + 1 : 0;
        const items = structuredClone(pool.slice(start, start + args.limit));
        return { items, remaining: pool.length - start - items.length };
      }
      if (cmd === 'get_copy_history') {
        type Clip = (typeof clips)[number];
        const time = (item: Clip) => item.copiedAt ?? item.timestamp;
        const compare = (item: Clip, boundary: { time: number; id: string }) =>
          boundary.time - time(item) ||
          (item.id < boundary.id ? 1 : item.id > boundary.id ? -1 : 0);
        const rows = [...clips].sort((a, b) => compare(a, { time: time(b), id: b.id }));
        const index = rows.findIndex((row) => row.id === args.id);
        if (index < 0) throw new Error('Missing history anchor');
        const { newer, older } = args.cursor ?? {};
        const before = newer ? rows.filter((row) => compare(row, newer) < 0) : rows.slice(0, index);
        const after = older ? rows.filter((row) => compare(row, older) > 0) : rows.slice(index + 1);
        const items = [
          ...(older ? [] : before.slice(-args.limit)),
          ...(args.cursor ? [] : [rows[index]]),
          ...(newer ? [] : after.slice(0, args.limit)),
        ];
        return structuredClone({
          items,
          hasNewer: !!older || before.length > args.limit,
          hasOlder: !!newer || after.length > args.limit,
        });
      }
      if (cmd === 'batch_delete_clips' || cmd === 'clear_non_pinned_history') {
        const removed = clips.filter((item) =>
          cmd === 'batch_delete_clips' ? args.ids.includes(item.id) : !item.isPinned
        );
        const ids = new Set(removed.map((item) => item.id));
        clips.splice(0, clips.length, ...clips.filter((item) => !ids.has(item.id)));
        if (cmd === 'clear_non_pinned_history') w.emitTestEvent('history-cleared', [...ids]);
        return null;
      }
      if (cmd === 'delete_clip') {
        const index = clips.findIndex((row) => row.id === args.id);
        if (index < 0) throw new Error('Missing clip');
        deleted = { index, item: clips.splice(index, 1)[0] };
        return null;
      }
      if (cmd === 'undo_delete_clip') {
        if (!deleted || deleted.item.id !== args.id) throw new Error('Missing deleted clip');
        const merged = clips.find(
          (row) => row.id === 'recopy' && row.content === deleted!.item.content
        );
        if (merged) forget(merged.id);
        clips.splice(deleted.index, 0, deleted.item);
        deleted = undefined;
        return merged?.id ?? null;
      }
      if (cmd === 'get_preview_highlights') {
        if (args.query === 'review' && args.id === 'clip-9')
          return {
            textRanges: [],
            imageRanges: [
              [13, 19],
              [34, 40],
            ],
          };
        if (args.query === 'needle' && args.id === 'needle') {
          const offset = 'A wrapped line\n'.repeat(120).length;
          return { textRanges: [[offset, offset + 6]], imageRanges: [] };
        }
        if (args.query === 'abc "设计"' && args.id === 'mixed-search') {
          const offset = searchPrefix.length;
          const last = offset + searchExample.length + 1;
          return {
            textRanges: [
              [offset, offset + 3],
              [offset + 4, offset + 6],
              [last, last + 3],
            ],
            imageRanges: [],
          };
        }
        return { textRanges: [], imageRanges: [] };
      }
      if (cmd === 'search_clips') {
        await new Promise((resolve) => setTimeout(resolve, 90));
        if (args.query === 'entry 800') return clips.filter((item) => item.id === 'clip-800');
        if (args.query === 'needle' || args.query === 'abc "设计"') {
          const needle = args.query === 'needle';
          const excerpt = needle ? 'needle' : searchExample;
          const title = needle
            ? [[0, 6]]
            : [
                [0, 3],
                [4, 6],
              ];
          return [
            {
              ...clips[0],
              id: needle ? 'needle' : 'mixed-search',
              content: excerpt,
              contentBytes: 2000,
              highlights: {
                title,
                label: [],
                sourceApp: [],
                filenames: [],
                directory: [],
              },
            },
          ];
        }
        if (args.query === 'review')
          return [
            {
              ...clips[9],
              contentBytes: 5 * 1024 * 1024,
              highlights: {
                imageExcerpt: agendaLines[1].text,
                title: [[0, 6]],
                label: [],
                sourceApp: [],
                filenames: [],
                directory: [],
              },
            },
          ];
        return args.query === 'many'
          ? clips.filter(
              (item) => (!args.pinnedOnly || item.isPinned) && matchesFilter(item, args.filter)
            )
          : [
              {
                ...clips[0],
                id: args.query,
                contentBytes: args.query === 'large' ? 2_000_000 : 100,
                content: args.query,
              },
            ];
      }
      if (cmd === 'toggle_pin' || cmd === 'set_clip_label' || cmd === 'undo_clip_label') {
        const item = clips.find((item) => item.id === args.id);
        if (item) {
          if (cmd === 'toggle_pin') item.isPinned = args.isPinned;
          else {
            const previous = item.label;
            if (cmd === 'undo_clip_label' && previous !== args.expected) return false;
            item.label = args.label?.trim() || null;
            return cmd === 'undo_clip_label' ? true : previous;
          }
        }
        return null;
      }
      if (cmd === 'batch_toggle_pin') {
        let changed = 0;
        for (const id of args.ids) {
          const item = clips.find((entry) => entry.id === id);
          if (item && item.isPinned !== args.isPinned) {
            item.isPinned = args.isPinned;
            changed += 1;
          }
        }
        return changed;
      }
      if (cmd === 'set_quickbar_panel') return null;
      if (cmd === 'file_info') {
        const item = clips.find((clip) => clip.id === args.id)!;
        return Array.from({ length: item.fileCount }, (_, index) => {
          const info = w.fileInfo?.[args.id]?.[index];
          return {
            bytes: info?.bytes ?? null,
            directory:
              info?.directory ??
              (args.id === 'folder' || (!!w.remote[args.id] && remoteFiles[index].directory)),
            missing: w.missingFiles?.includes(index) ?? false,
            thumbnail: args.preview ? (info?.thumbnail ?? null) : null,
          };
        });
      }
      if (cmd === 'save_plain_copy') {
        const source = clips.find((item) => item.id === args.id)!;
        const id = 'plain-' + source.id;
        clips.unshift({
          ...source,
          id,
          content: args.content,
          hasHtml: false,
          contentBytes: new TextEncoder().encode(args.content).length,
          timestamp: Date.now() / 1000 + 10,
        });
        return id;
      }
      if (cmd === 'undo_text_edit') {
        const index = clips.findIndex((item) => item.id === args.id);
        if (index < 0 || clips[index].content !== args.expected) throw new Error('Clip changed');
        if (args.previous === undefined) clips.splice(index, 1);
        else
          Object.assign(clips[index], {
            content: args.previous,
            contentBytes: new TextEncoder().encode(args.previous).length,
          });
        return null;
      }
      if (cmd === 'update_clip_content') {
        const item = clips.find((entry) => entry.id === args.id);
        if (item) {
          item.content = args.content;
          item.contentBytes = args.content.length;
          item.hasHtml = false;
          item.isLink = isLinkText(args.content);
        }
        return null;
      }
      if (cmd === 'create_pinned_clip') {
        const created = {
          id: 'created-pinned',
          contentType: 'text',
          content: args.content,
          timestamp: Math.floor(Date.now() / 1000) + 10,
          isPinned: true,
          copiedAt: Math.floor(Date.now() / 1000) + 10,
          sourceUrl: null,
          sourceDevice: null,
          pinOrder: 99,
          label: args.label,
          sourceApp: 'ClipLeaf',
          hasHtml: false,
          contentBytes: args.content.length,
          fileCount: 0,
          isLink: isLinkText(args.content),
          imageVersion: undefined,
          imageWidth: null,
          imageHeight: null,
          hasQr: false,
        };
        clips.unshift(created);
        return structuredClone(created);
      }
      if (cmd === 'drag_clips') {
        for (const [id, name] of args.items) {
          if (name !== null) continue;
          if (w.remote[id] && !w.remote[id].ready) throw 'remote_files_not_ready';
          if (w.missingFiles?.length) throw 'File or folder no longer exists';
        }
        if (w.holdDrag) await new Promise<void>((resolve) => (w.cancelDrag = resolve));
        return null;
      }
      if (cmd === 'save_clip_file') {
        window.dispatchEvent(new Event('blur'));
        if (w.saveFails) throw new Error('Permission denied');
        return false;
      }
      if (cmd === 'discard_image') return null;
      if (cmd === 'begin_image') return ++imageToken;
      if (cmd === 'finish_compression' || cmd === 'prepare_image') {
        const tiers: number[] = w.tiers ?? [0, 1, 2];
        const results = tiers.map((tier) => ({
          token: args.token,
          tier,
          url: canvas.toDataURL('image/jpeg', [0.88, 0.7, 0.6][tier]),
          bytes: [318, 198, 90][tier] * 1024,
          originalBytes: 750 * 1024,
          hasTransparency: !!w.transparentImage,
          originalWidth: 2000,
          originalHeight: 1300,
          width: tier === 2 ? 1600 : 2000,
          height: tier === 2 ? 1040 : 1300,
        }));
        if (cmd === 'prepare_image') return results[0] ?? null;
        if (w.deferImage) await new Promise<void>((resolve) => (w.finishImage = resolve));
        return results.slice(1);
      }
      if (cmd === 'prepare_stitch') {
        if (w.stitchFails) throw 'Image exceeds pixel limit';
        if (w.holdStitch) await new Promise<void>((resolve) => (w.finishStitch = resolve));
        return null;
      }
      if (cmd === 'get_clip_html') return args.id === 'split-example' ? w.splitHtml : null;
      if (cmd === 'preview_table_cells') {
        if (w.delayCells) await new Promise((resolve) => setTimeout(resolve, w.delayCells));
        return args.ids.map((id: string) => {
          const item = clips.find((entry) => entry.id === id)!;
          if (item.contentType !== 'files') return item.content;
          return w.remote[id]?.ready
            ? remoteFiles.map((file) => '/received/' + id + '/' + file.name).join('\n')
            : JSON.parse(item.content).join('\n');
        });
      }
      if (cmd === 'preview_clip_text') {
        if (args.id === 'needle') return 'A wrapped line '.repeat(120) + 'needle at the end';
        return clips.find((entry) => entry.id === args.id)!.content;
      }
      if (cmd === 'decode_qr_code')
        return args.id === 'clip-2' && !annotations.has(args.id) ? 'https://clipleaf.app/' : null;
      if (cmd === 'get_clip' && args.id === 'uncleaned') {
        return {
          id: args.id,
          contentType: 'text',
          text: 'https://example.org/?utm_source=feed',
          cleanedText: 'https://example.org/',
          originalText: null,
          removedTracking: [],
          truncated: false,
        };
      }
      if (cmd === 'get_clip' && (args.id === 'tracked' || args.id === 'shared-post')) {
        const text =
          args.id === 'shared-post'
            ? 'Read this: https://reader@example.com:8443/post?id=1'
            : 'https://reader@example.com:8443/post?id=1';
        return {
          id: args.id,
          contentType: 'text',
          text,
          filePaths: [],
          truncated: false,
          imageVersion: null,
          originalText: text + '&utm_source=feed&spm_id_from=333',
          removedTracking: ['utm_source', 'spm_id_from'],
          reportSites: ['example.com'],
          reportParams: ['utm_*', 'spm_id_from'],
          cleanedText: null,
          hasPhotos: false,
        };
      }
      if (cmd === 'get_annotation')
        return {
          original: originals.get(args.id) ?? canvas.toDataURL(),
          document: annotations.get(args.id) ?? null,
          synced: w.syncStatus.devices.length > 0,
        };
      if (cmd === 'save_annotation' || cmd === 'remove_annotation') {
        if (w.holdAnnotation) await new Promise<void>((resolve) => (w.finishAnnotation = resolve));
        if (w.failAnnotation) throw new Error('Save failed');
        const clip = clips.find((entry) => entry.id === args.id)!;
        const hasAnnotation = cmd === 'save_annotation';
        let source: HTMLCanvasElement | HTMLImageElement;
        if (hasAnnotation) {
          source = document.createElement('canvas');
          source.width = args.image.width;
          source.height = args.image.height;
          source.getContext('2d')!.putImageData(args.image, 0, 0);
          annotations.set(args.id, args.json);
          composites.set(args.id, source.toDataURL());
        } else {
          annotations.delete(args.id);
          composites.delete(args.id);
          source = new Image();
          source.src = originals.get(args.id) ?? canvas.toDataURL();
          await source.decode();
        }
        const full = composites.get(args.id) ?? originals.get(args.id) ?? canvas.toDataURL();
        const thumb = document.createElement('canvas');
        const scale = Math.min(1, 256 / Math.max(source.width, source.height));
        thumb.width = Math.round(source.width * scale);
        thumb.height = Math.round(source.height * scale);
        thumb.getContext('2d')!.drawImage(source, 0, 0, thumb.width, thumb.height);
        thumbnails.set(args.id, thumb.toDataURL());
        const patch = {
          imageVersion: hasAnnotation ? `annotation-${++revision}` : 'original',
          contentBytes: atob(full.split(',')[1]).length,
          hasAnnotation,
          imageWidth: source.width,
          imageHeight: source.height,
        };
        Object.assign(clip, patch);
        imageSizes.set(args.id, { width: source.width, height: source.height });
        return patch;
      }
      if (cmd === 'get_image_text') return imageText(args.id);
      if (cmd === 'get_image_qr') {
        if (args.id === 'clip-2' && w.qrPending)
          return { qrText: null, qrUnreadable: false, qrPending: true };
        return {
          qrText:
            args.id === 'clip-2' && !annotations.has(args.id) ? 'https://clipleaf.app/' : null,
          qrUnreadable: false,
          qrPending: false,
        };
      }
      if (cmd === 'get_clip' && imageSizes.has(args.id))
        return {
          id: args.id,
          contentType: 'image',
          text: '',
          filePaths: [],
          imageVersion: clips.find((entry) => entry.id === args.id)!.imageVersion,
          imageWidth: imageSizes.get(args.id)?.width,
          imageHeight: imageSizes.get(args.id)?.height,
          imageText: imageText(args.id),
          qrPending: args.id === 'clip-2' && !!w.qrPending,
          qrUnreadable: false,
          qrText:
            args.id === 'clip-2' && !annotations.has(args.id) && !w.qrPending
              ? 'https://clipleaf.app/'
              : null,
        };
      if (cmd === 'get_clip') {
        const item = clips.find((entry) => entry.id === args.id);
        if (item?.contentType === 'files') {
          const remote = w.remote[item.id];
          const filePaths: string[] = remote
            ? remote.ready
              ? remoteFiles.map((file) => '/received/' + item.id + '/' + file.name)
              : []
            : JSON.parse(item.content);
          return {
            id: args.id,
            contentType: 'files',
            sourceDevice: item.sourceDevice,
            remoteFiles: remote ? remoteFiles : null,
            hasPhotos: !!remote?.ready || !!w.fileInfo?.[args.id]?.[0]?.thumbnail,
            text: filePaths.join('\n'),
            filePaths,
            truncated: false,
            imageVersion: null,
          };
        }
        return {
          id: args.id,
          contentType: 'text',
          sourceDevice: item?.sourceDevice ?? null,
          joinedText:
            args.id === 'needle' ? 'A wrapped line '.repeat(120) + 'needle at the end' : undefined,
          text:
            args.id === 'large' && args.forActions
              ? 'long '.repeat(210000) + 'tail'
              : args.id === 'mixed-search'
                ? searchPrefix + searchExample + '\nABC'
                : args.id === 'needle'
                  ? 'A wrapped line\n'.repeat(120) + 'needle at the end'
                  : item
                    ? item.content
                    : `Detail for ${args.id}`,
          filePaths: [],
          truncated: args.id === 'large' && !args.forActions,
          imageVersion: null,
          ...extraDetails[args.id],
        };
      }
      if (
        [
          'paste_clip',
          'paste_clips',
          'hide_quickbar',
          'use_draft',
          'use_file_selection',
          'start_file_sequence',
          'start_paste_sequence',
          'start_fragment_sequence',
          'use_image_result',
          'use_clip_file',
        ].includes(cmd)
      ) {
        if (args.mode === 'copyAndStay') return 'copied';
        if (keepOpen && cmd !== 'hide_quickbar' && !cmd.startsWith('start_')) {
          if (cmd === 'paste_clip' || cmd === 'paste_clips') {
            const index = clips.findIndex((entry) => entry.id === (args.id ?? args.ids[0]));
            if (index >= 0) {
              const [entry] = clips.splice(index, 1);
              entry.timestamp = Math.max(Date.now() / 1000, clips[0].timestamp) + 1;
              clips.unshift(entry);
            }
            w.emitTestEvent('clips-used', null);
          }
          const paste = args.mode === 'paste';
          if (!paste) return 'copied';
          window.dispatchEvent(new Event('blur'));
          return w.pasteTarget ? 'pasteRequested' : 'copiedOnly';
        }
        keepOpen = false;
        w.emitTestEvent('quickbar-hidden');
        return 'pasteRequested';
      }
      return null;
    };
  });

  test.beforeEach(async ({ page }) => {
    await page.route('**/clip/**', async (route) => {
      const [, , kind, id] = new URL(route.request().url()).pathname.split('/');
      const data = await page.evaluate(
        ([kind, id]) => (window as any).readImage(kind, id),
        [kind, id]
      );
      await route.fulfill({
        contentType: 'image/png',
        headers: { 'Cache-Control': 'no-store' },
        body: Buffer.from(data.split(',')[1], 'base64'),
      });
    });
    await page.goto('/');
    await expect(page.getByRole('row').first()).toBeVisible();
    await page.mouse.move(20, 4);
    await page.waitForFunction(() =>
      [...document.querySelectorAll<HTMLImageElement>('.clip-row img')].every(
        (image) => image.complete && image.naturalWidth > 0
      )
    );
  });
}

export async function editRowLabel(page: Page, row: Locator) {
  await row.locator('.clip-hit').click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Edit label' }).click();
}

export async function hideWithoutAnimation(page: Page) {
  await page.evaluate(async () => {
    for (const animation of document.getAnimations()) animation.pause();
    const animate = Element.prototype.animate;
    Element.prototype.animate = function (...args) {
      const animation = animate.apply(this, args);
      animation.pause();
      return animation;
    };
    window.dispatchEvent(new Event('blur'));
    await Promise.resolve();
    (window as any).emitTestEvent('quickbar-hidden');
  });
}

export async function expectListOnReopen(page: Page) {
  const overlays = page.locator('section.quickbar-panel, [role=menu], [data-result], .reordering');
  expect(await overlays.count()).toBe(0);
  await page.evaluate(() => (window as any).emitTestEvent('quickbar-opened'));
  expect(await overlays.count()).toBe(0);
  await expect(page.getByRole('row').first()).toBeVisible();
  await expect(page.getByRole('combobox')).toBeFocused();
}

export async function pressCenter(page: Page, target: Locator) {
  await target.scrollIntoViewIfNeeded();
  const box = (await target.boundingBox())!;
  const x = Math.floor(box.x + box.width / 2);
  const y = Math.floor(box.y + box.height / 2);
  await page.mouse.move(x, y);
  await page.mouse.down();
  return { x, y };
}

export async function openFavorites(page: Page, ids = ['clip-1', 'clip-2', 'clip-3']) {
  await page.evaluate(async (ids) => {
    const path = '/src/lib/stores/clipboard.svelte.ts';
    const { clipboardStore } = await import(path);
    await clipboardStore.batchTogglePin(ids);
  }, ids);
  await page
    .getByRole('button', { name: /^Favorites/ })
    .first()
    .click();
  await expect(page.locator('#clipboard-results')).toHaveAttribute(
    'aria-rowcount',
    String(ids.length)
  );
  await waitForRows(page);
}

export async function waitForRows(page: Page) {
  await expect(page.locator('#clipboard-results')).toHaveAttribute('aria-busy', 'false');
  await page
    .locator('.clip-row')
    .evaluateAll((rows) =>
      Promise.all(rows.flatMap((row) => row.getAnimations().map((animation) => animation.finished)))
    );
}

export async function dragFavorite(page: Page, source: number, destination: number) {
  const row = page.locator('#clip-item-clip-' + source);
  const box = (await page.locator('#clip-item-clip-' + destination).boundingBox())!;
  const { x } = await pressCenter(page, row.locator('.clip-hit'));
  await page.mouse.move(x, box.y + box.height / 2, { steps: 5 });
  await expect(row).toHaveClass(/reordering/);
  await expect(row).toHaveAttribute('aria-selected', 'true');
}

export async function showInHistory(page: Page) {
  await expect(page.locator('#clipboard-results')).toHaveAttribute('aria-busy', 'false');
  const input = page.getByRole('combobox');
  await input.press('ControlOrMeta+k');
  await expect(page.locator('#action-history')).toContainText('Show in history');
  await page.getByPlaceholder('Search actions').fill('zlszck');
  await expect(page.locator('#action-history')).toHaveAttribute('data-active', 'true');
  await page.keyboard.press('Enter');
  await expect(input).toHaveValue('Sorted by copy time');
  await expect(input).not.toBeEditable();
  await expect(page.locator('#clipboard-results')).toHaveAttribute('aria-busy', 'false');
  await expect(page.locator('.qb-filter-bar')).toHaveCount(0);
}

export async function searchForHistoryAnchor(page: Page) {
  const input = page.getByRole('combobox');
  await input.fill('many');
  await expect(page.getByRole('grid')).toHaveAttribute('aria-rowcount', '1000');
  for (let i = 0; i < 22; i++) await input.press('ArrowDown');
  await expect(input).toHaveAttribute('aria-activedescendant', 'clip-item-clip-22');
}

export async function showTemplate(page: Page, text: string, clipboard = '') {
  await page.evaluate(
    ([text, clipboard]) => (window as any).loadTemplate(text, clipboard),
    [text, clipboard]
  );
  await page.getByRole('button', { name: /^Favorites/ }).click();
  await expect(page.locator('#clip-item-template')).toBeVisible();
  await page.locator('#quickbar-search').focus();
}

export async function keepQuickBarOpen(page: Page) {
  await page.getByRole('button', { name: 'Keep open', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Unpin window' })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
}

export async function expectMenu(page: Page, groups: string[][]) {
  const entries = page.locator('#menu-entries');
  await expect
    .poll(() =>
      entries
        .locator(':scope > button,:scope > hr')
        .evaluateAll((nodes) =>
          nodes.map((node) => (node.tagName === 'HR' ? '|' : node.id.slice(7))).join(' ')
        )
    )
    .toBe(groups.map((group) => group.join(' ')).join(' | '));
}

export const take = ['paste', 'copy'];
export const save = ['copyFile', 'saveFile', 'sendToPhone'];
export const organize = ['pin', 'edit', 'label', 'selectMultiple', 'source'];
