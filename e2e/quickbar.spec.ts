import { test, expect, type Locator, type Page } from '@playwright/test';
import { encode as encodeQrCode } from 'uqr';
import { checkHtmlTables } from '../tests/frontend/split-html';
import { clipboardTables } from '../tests/frontend/split-cases';
import { calls, expectFixedWindow, expectInternalScroll, useTauriMock } from './tauri-mock';

useTauriMock('main', () => {
  const w = window as any;
  let initialHistory = true;
  let keepOpen = false;
  w.pasteTarget = 'PowerPoint';
  let imageToken = 0;
  const clips = Array.from({ length: 1001 }, (_, index) => ({
    id: `clip-${index}`,
    contentType: 'text',
    content: btoa(`Clipboard entry ${index}`),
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
  }));
  const isLinkText = (text: string) => /^\s*https?:\/\/\S+\s*$/.test(text);
  const decodeContent = (content: string) =>
    new TextDecoder().decode(Uint8Array.from(atob(content), (c) => c.charCodeAt(0)));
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
      clips[index].content = btoa(String.fromCharCode(...new TextEncoder().encode(text)));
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
    content: canvas.toDataURL(),
    contentBytes: 750 * 1024,
  };
  clips[4] = {
    ...clips[4],
    contentType: 'files',
    content: btoa(JSON.stringify(['/tmp/report.pdf', '/tmp/budget.xlsx'])),
    fileCount: 2,
  };
  clips[3].hasHtml = true;
  clips[9] = { ...clips[2], id: 'clip-9', timestamp: clips[9].timestamp };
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
  clips[9].content = agenda.toDataURL();
  const annotations = new Map<string, string>();
  const imageText = (id: string) =>
    id === 'clip-9' && !w.recognizing && !annotations.has(id) ? agendaLines : [];
  clips[6] = { ...clips[6], label: 'Build gate' };
  clips[7] = {
    ...clips[7],
    contentType: 'files',
    content: btoa(JSON.stringify(['/tmp/report.pdf', '/tmp/budget.xlsx'])),
    fileCount: 3,
  };
  clips[8] = {
    ...clips[8],
    contentType: 'files',
    content: btoa(JSON.stringify(['C:\\Users\\me\\report.docx'])),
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
          content: btoa(String.fromCharCode(...bytes)),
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
      content: btoa(String.fromCharCode(...bytes)),
      contentBytes: bytes.length,
      isPinned: true,
      pinOrder: 1,
      hasHtml: true,
    });
    w.emitTestEvent('clips-used', null);
  };
  w.splitExample = (text: string, html: string | null) => {
    const bytes = new TextEncoder().encode(text);
    clips[1] = {
      ...clips[0],
      id: 'split-example',
      timestamp: clips[1].timestamp,
      content: btoa(String.fromCharCode(...bytes)),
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
      content: btoa(JSON.stringify(['/Users/me/Projects'])),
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
        content: btoa(JSON.stringify(remoteFiles.map((file) => file.name))),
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
  const originals = new Map([['clip-9', clips[9].content]]);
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
  };
  let pasteFormat = 'original';
  w.__setPasteFormat = (value: string) => {
    pasteFormat = value;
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
    if (cmd === 'quickbar_target_name') return w.pasteTarget;
    if (cmd === 'read_clipboard_text') return w.clipboardText;
    if (cmd === 'shortcut_failures') return [];
    if (cmd === 'missing_file_indices') return w.missingFiles ?? [];
    if (cmd === 'set_capture_paused') {
      w.paused = args.paused;
      w.emitTestEvent('settings-changed');
      return null;
    }
    if (cmd === 'get_settings')
      return {
        autoPaste: w.autoPaste ?? true,
        maxHistoryItems: 10000,
        capturePaused: w.paused ?? false,
        ignoredApps: [],
        pasteFormat,
        locale: w.locale ?? 'en',
        onboardingCompleted: true,
        globalShortcut: 'CommandOrControl+Shift+V',
      };
    if (cmd === 'get_update_status')
      return {
        available: false,
        currentVersion: '2.5.3',
        latestVersion: null,
        body: null,
        date: null,
      };
    if (cmd === 'check_accessibility_permission') return true;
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
      return structuredClone(pool.slice(start, start + args.limit));
    }
    if (cmd === 'get_copy_history') {
      type Clip = (typeof clips)[number];
      const time = (item: Clip) => item.copiedAt ?? item.timestamp;
      const compare = (item: Clip, boundary: { time: number; id: string }) =>
        boundary.time - time(item) || (item.id < boundary.id ? 1 : item.id > boundary.id ? -1 : 0);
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
    if (cmd === 'delete_clip') {
      const index = clips.findIndex((row) => row.id === args.id);
      if (index < 0) throw new Error('Missing clip');
      deleted = { index, item: clips.splice(index, 1)[0] };
      return null;
    }
    if (cmd === 'undo_delete_clip') {
      if (!deleted || deleted.item.id !== args.id) throw new Error('Missing deleted clip');
      clips.splice(deleted.index, 0, deleted.item);
      deleted = undefined;
      return null;
    }
    if (cmd === 'search_clips') {
      await new Promise((resolve) => setTimeout(resolve, 90));
      if (args.query === 'needle' || args.query === 'abc "设计"') {
        const needle = args.query === 'needle';
        const excerpt = needle ? 'needle' : searchExample;
        const offset = needle ? 'A wrapped line\n'.repeat(120).length : searchPrefix.length;
        const title = needle
          ? [[0, 6]]
          : [
              [0, 3],
              [4, 6],
            ];
        const textRanges = title.map(([start, end]) => [start + offset, end + offset]);
        if (!needle)
          textRanges.push([offset + searchExample.length + 1, offset + searchExample.length + 4]);
        return [
          {
            ...clips[0],
            id: needle ? 'needle' : 'mixed-search',
            content: btoa(String.fromCharCode(...new TextEncoder().encode(excerpt))),
            contentBytes: 2000,
            highlights: {
              title,
              textRanges,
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
              imageRanges: [
                [13, 19],
                [34, 40],
              ],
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
              content: btoa(String.fromCharCode(...new TextEncoder().encode(args.query))),
            },
          ];
    }
    if (cmd === 'toggle_pin' || cmd === 'set_clip_label') {
      const item = clips.find((item) => item.id === args.id);
      if (item) {
        if (cmd === 'toggle_pin') item.isPinned = args.isPinned;
        else item.label = args.label;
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
    if (cmd === 'update_clip_content') {
      const item = clips.find((entry) => entry.id === args.id);
      if (item) {
        item.content = btoa(String.fromCharCode(...new TextEncoder().encode(args.content)));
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
        content: btoa(String.fromCharCode(...new TextEncoder().encode(args.content))),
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
    if (cmd === 'prepare_image') {
      const result = {
        token: ++imageToken,
        url: canvas.toDataURL(),
        bytes: args.targetKb ? (args.targetKb - 1) * 1024 : 0,
        originalBytes: args.targetKb
          ? clips.find((item) => item.id === args.ids[0])!.contentBytes
          : 0,
        hasTransparency: !!args.targetKb && !!w.transparentImage,
        originalWidth: 80,
        originalHeight: 40,
        width: args.targetKb ? (w.transparentImage ? 80 : 40) : args.horizontal ? 160 : 80,
        height: args.targetKb ? (w.transparentImage ? 40 : 20) : args.horizontal ? 40 : 80,
        jpeg: !!args.targetKb,
      };
      if (w.deferImage === args.targetKb && args.targetKb)
        return new Promise((resolve) => (w.finishImage = () => resolve(result)));
      return result;
    }
    if (cmd === 'get_clip_html') return args.id === 'split-example' ? w.splitHtml : null;
    if (cmd === 'preview_table_cells') {
      return args.ids.flatMap((id: string) => {
        const item = clips.find((entry) => entry.id === id)!;
        if (item.contentType === 'image') return [];
        const value = decodeContent(item.content);
        return [item.contentType === 'files' ? JSON.parse(value).join('\n') : value];
      });
    }
    if (cmd === 'preview_clip_text') {
      if (args.joinLines && args.ids[0] === 'needle')
        return 'A wrapped line '.repeat(120) + 'needle at the end';
      const items = args.ids.map((id: string) => clips.find((entry) => entry.id === id));
      return items
        .filter((item: (typeof clips)[number]) => item.contentType !== 'image')
        .map((item: (typeof clips)[number]) => {
          const value = decodeContent(item.content);
          if (item.contentType !== 'files') return value;
          return w.remote[item.id]?.ready
            ? remoteFiles.map((file) => '/received/' + item.id + '/' + file.name).join('\n')
            : JSON.parse(value).join('\n');
        })
        .join('\n');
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
        imageUrl: null,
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
      const patch = {
        content: thumb.toDataURL(),
        contentBytes: atob(full.split(',')[1]).length,
        hasAnnotation,
      };
      Object.assign(clip, patch);
      return patch;
    }
    if (cmd === 'get_image_text') return imageText(args.id);
    if (cmd === 'get_clip' && args.id === 'clip-2' && w.qrPending)
      return { id: args.id, contentType: 'image', qrPending: true, imageUrl: null };
    if (cmd === 'get_clip' && (args.id === 'clip-2' || args.id === 'clip-9'))
      return {
        id: args.id,
        contentType: 'image',
        text: '',
        filePaths: [],
        imageUrl:
          composites.get(args.id) ??
          originals.get(args.id) ??
          w.qrImage ??
          clips.find((entry) => entry.id === args.id)!.content,
        imageText: imageText(args.id),
        qrPending: false,
        qrUnreadable: false,
        qrText: args.id === 'clip-2' && !annotations.has(args.id) ? 'https://clipleaf.app/' : null,
      };
    if (cmd === 'get_clip') {
      const item = clips.find((entry) => entry.id === args.id);
      if (item?.contentType === 'files') {
        const remote = w.remote[item.id];
        const filePaths: string[] = remote
          ? remote.ready
            ? remoteFiles.map((file) => '/received/' + item.id + '/' + file.name)
            : []
          : JSON.parse(decodeContent(item.content));
        return {
          id: args.id,
          contentType: 'files',
          sourceDevice: item.sourceDevice,
          remoteFiles: remote ? remoteFiles : null,
          hasPhotos: !!remote?.ready,
          text: filePaths.join('\n'),
          filePaths,
          truncated: false,
          imageUrl: null,
        };
      }
      return {
        id: args.id,
        contentType: 'text',
        sourceDevice: item?.sourceDevice ?? null,
        text:
          args.id === 'large' && args.forActions
            ? 'long '.repeat(210000) + 'tail'
            : args.id === 'mixed-search'
              ? searchPrefix + searchExample + '\nABC'
              : args.id === 'needle'
                ? 'A wrapped line\n'.repeat(120) + 'needle at the end'
                : item
                  ? decodeContent(item.content)
                  : `Detail for ${args.id}`,
        filePaths: [],
        truncated: args.id === 'large' && !args.forActions,
        imageUrl: null,
        ...extraDetails[args.id],
      };
    }
    if (
      [
        'paste_clip',
        'paste_clips',
        'hide_quickbar',
        'use_draft',
        'start_paste_sequence',
        'start_fragment_sequence',
        'use_image_result',
        'use_clip_file',
      ].includes(cmd)
    ) {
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
        const paste = (args.mode === 'default') === (w.autoPaste ?? true);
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
  await page.goto('/');
  await expect(page.getByRole('row').first()).toBeVisible();
});

async function editRowLabel(page: Page, row: Locator) {
  await row.locator('.clip-hit').click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Edit label' }).click();
}

async function hideWithoutAnimation(page: Page) {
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

async function expectListOnReopen(page: Page) {
  const overlays = page.locator('section.quickbar-panel, [role=menu], [data-result], .reordering');
  expect(await overlays.count()).toBe(0);
  await page.evaluate(() => (window as any).emitTestEvent('quickbar-opened'));
  expect(await overlays.count()).toBe(0);
  await expect(page.getByRole('row').first()).toBeVisible();
  await expect(page.getByRole('combobox')).toBeFocused();
}

async function pressCenter(page: Page, target: Locator) {
  await target.scrollIntoViewIfNeeded();
  const box = (await target.boundingBox())!;
  const x = Math.floor(box.x + box.width / 2);
  const y = Math.floor(box.y + box.height / 2);
  await page.mouse.move(x, y);
  await page.mouse.down();
  return { x, y };
}

test('row drag starts beyond five pixels and cancellation preserves focus and selection', async ({
  page,
}) => {
  const search = page.getByRole('combobox');
  await page.evaluate(() => ((window as any).holdDrag = true));
  await page.locator('#clip-item-clip-4 .clip-glyph').click();
  await page.locator('#clip-item-clip-0 .clip-glyph').click();
  await page.locator('#clip-item-clip-2 .clip-glyph').click();
  await search.focus();
  const image = page.locator('#clip-item-clip-2 .clip-hit img').first();
  const { x, y } = await pressCenter(page, image);
  await page.mouse.move(x + 3, y + 4);
  expect(await calls(page, 'drag_clips')).toEqual([]);
  await page.mouse.move(x + 4, y + 4);
  await page.mouse.move(x + 12, y);
  await expect
    .poll(() => calls(page, 'drag_clips'))
    .toEqual([
      {
        cmd: 'drag_clips',
        args: {
          sourceId: 'clip-2',
          items: [
            ['clip-4', null],
            ['clip-0', expect.stringMatching(/^Text .*\.txt$/)],
            ['clip-2', expect.stringMatching(/^Screenshot .*\.png$/)],
          ],
        },
      },
    ]);
  await page.keyboard.press('Escape');
  await page.evaluate(() => (window as any).cancelDrag());
  await page.mouse.up();
  await expect(search).toBeFocused();
  await expect(page.locator('.clip-row[data-multi=true]')).toHaveCount(3);
  expect(
    await calls(page, 'hide_quickbar', 'paste_clip', 'paste_clips', 'copy_to_system_clipboard')
  ).toEqual([]);
});

test('row drag excludes controls and label input and leaves small movements as clicks', async ({
  page,
}) => {
  const row = page.locator('#clip-item-clip-0');
  await page.keyboard.press('Control+Shift+i');
  await row.hover();
  for (const target of [
    row.locator('.clip-glyph'),
    row.getByRole('button', { name: 'Item actions', exact: true }),
  ]) {
    const { x, y } = await pressCenter(page, target);
    await page.mouse.move(x + 30, y + 36);
    await page.mouse.up();
    await row.hover();
  }
  await editRowLabel(page, row);
  const input = row.getByRole('textbox');
  const start = await pressCenter(page, input);
  await page.mouse.move(start.x + 30, start.y);
  await page.mouse.up();
  await input.press('Escape');
  const { x, y } = await pressCenter(page, row.locator('.clip-hit'));
  await page.mouse.move(x + 5, y);
  await page.mouse.up();
  await expect.poll(async () => (await calls(page, 'paste_clip')).length).toBe(1);
  expect(await calls(page, 'drag_clips')).toEqual([]);
});

test('row drag reports missing and unreceived files without starting a transfer', async ({
  page,
}) => {
  await page.evaluate(() => ((window as any).missingFiles = [0]));
  await page.locator('#clip-item-clip-4').hover();
  const local = page.locator('#clip-item-clip-4 .clip-hit');
  await expect(local).toBeDisabled();
  const first = await pressCenter(page, local);
  await page.mouse.move(first.x + 10, first.y);
  await page.mouse.up();
  await expect(page.getByText('The file or folder no longer exists.').first()).toBeVisible();
  await page.evaluate(() => (window as any).loadRemoteFiles());
  const second = await pressCenter(page, page.locator('#clip-item-remote-0 .clip-hit'));
  await page.mouse.move(second.x + 10, second.y);
  await page.mouse.up();
  await expect(page.getByText('Receive the files first.')).toBeVisible();
  expect(await calls(page, 'fetch_remote_files', 'paste_clip')).toEqual([]);
});

test.describe('remote files', () => {
  test.beforeEach(async ({ page }) => {
    await page.evaluate(() => (window as any).loadRemoteFiles());
    await expect(page.locator('#clip-item-remote-0')).toContainText('notes.pdf');
    await page.getByRole('combobox').focus();
  });

  const fetched = async (page: Page) =>
    (await calls(page, 'fetch_remote_files')).map((call) => call.args.id);
  const finish = (page: Page, id = 'remote-0', error?: string) =>
    page.evaluate(({ id, error }) => (window as any).finishFiles(id, error), { id, error });

  test('metadata, availability and actions change when files become local', async ({ page }) => {
    const preview = page.locator('aside');
    const input = page.getByRole('combobox');
    await expect(preview).toContainText('2.0 KB');
    await expect(preview).toContainText('Archive.zip');
    await expect(preview).toContainText('Folder');
    await expect(preview).not.toContainText('0 B');
    await expect(preview.locator('dl')).toContainText('2.0 KB');
    await expect(preview.getByRole('button', { name: 'Copy path' })).toHaveCount(0);
    await page.evaluate(() => {
      const w = window as any;
      Object.assign(w.remote['remote-0'], { online: false, changed: true });
      w.emitTestEvent('sync-status', w.syncStatus);
    });
    await expect(preview).toContainText('Changed since copying');
    await expect(preview).toContainText('Office PC is offline');
    await expect(page.locator('#clip-item-remote-0')).not.toContainText('Office PC is offline');
    await expect(preview.locator('footer button:enabled')).toHaveCount(0);
    await input.press('Shift+F10');
    await expect(page.getByRole('menuitem').first()).toBeDisabled();
    await page.keyboard.press('Escape');
    await page.evaluate(() => {
      const w = window as any;
      w.remote['remote-0'].online = true;
      w.emitTestEvent('sync-status', w.syncStatus);
    });
    await expect(preview.locator('footer button').last()).toBeEnabled();
    await input.press('Control+k');
    await expect(page.locator('#action-paste')).toBeVisible();
    await expect(
      page.locator('#action-paths,#action-reveal,#action-withoutLocation,#action-view')
    ).toHaveCount(0);
    expect(
      await calls(page, 'missing_file_indices', 'preview_clip_text', 'fetch_remote_files')
    ).toEqual([]);
    await page.locator('#action-copy').click();
    await expect.poll(() => fetched(page)).toEqual(['remote-0']);
    expect(await calls(page, 'paste_clip')).toEqual([]);
    await finish(page);
    await expect.poll(async () => (await calls(page, 'paste_clip'))[0]?.args.mode).toBe('opposite');
    await page.evaluate(() => {
      const w = window as any;
      w.remote['remote-0'].online = false;
      w.emitTestEvent('quickbar-opened');
    });
    await expect(preview.getByRole('button', { name: 'Copy path' })).toHaveCount(2);
    await preview.getByRole('button', { name: 'Copy path' }).first().click();
    expect((await calls(page, 'copy_plain_text'))[0].args.text).toBe(
      '/received/remote-0/notes.pdf'
    );
    await input.press('Control+k');
    await expect(page.locator('#action-reveal')).toBeVisible();
    await expect(page.locator('#action-withoutLocation')).toBeVisible();
    await page.locator('#action-reveal').click();
    await page.locator('#action-file-0').click();
    await expect
      .poll(async () => (await calls(page, 'reveal_in_folder'))[0]?.args.paths)
      .toEqual(['/received/remote-0/notes.pdf']);
    await input.press('Control+k');
    await page.locator('#action-paths').click();
    await expect
      .poll(async () => (await calls(page, 'use_draft'))[0]?.args.text)
      .toBe('/received/remote-0/notes.pdf\n/received/remote-0/Archive.zip');
    await page.evaluate(() => (window as any).emitTestEvent('quickbar-opened'));
    await input.press('Enter');
    await expect.poll(() => calls(page, 'paste_clip')).toHaveLength(2);
    expect(await fetched(page)).toEqual(['remote-0']);
  });

  for (const entry of ['click', 'Meta+Enter', 'Control+2', 'menu', 'preview copy'] as const) {
    test(entry + ' waits for download and then uses the requested mode', async ({ page }) => {
      const input = page.getByRole('combobox');
      const id = entry === 'Control+2' ? 'remote-1' : 'remote-0';
      const command = entry === 'preview copy' ? 'copy_to_system_clipboard' : 'paste_clip';
      if (entry === 'click') await page.locator('#clip-item-remote-0 .clip-hit').click();
      else if (entry === 'menu') {
        await input.press('Shift+F10');
        await page.getByRole('menuitem', { name: /^Copy/ }).click();
      } else if (entry === 'preview copy')
        await page
          .locator('aside footer')
          .getByRole('button', { name: 'Copy', exact: true })
          .click();
      else await input.press(entry);
      await expect.poll(() => fetched(page)).toEqual([id]);
      expect(await calls(page, command)).toEqual([]);
      await finish(page, id);
      await expect.poll(() => calls(page, command)).toHaveLength(1);
      const args = (await calls(page, command))[0].args;
      if (entry === 'preview copy') expect(args.clipId).toBe(id);
      else
        expect(args).toMatchObject({
          id,
          mode: entry === 'Meta+Enter' || entry === 'menu' ? 'opposite' : 'default',
        });
    });
  }

  test('missing originals are reported by the status check before use', async ({ page }) => {
    await page.evaluate(() => {
      const w = window as any;
      w.statusError = 'remote_file_missing';
      w.emitTestEvent('sync-status', w.syncStatus);
    });
    await expect(page.locator('aside')).toContainText('Original file was deleted');
    await expect(page.locator('aside footer button').last()).toBeDisabled();
    expect(await calls(page, 'missing_file_indices', 'fetch_remote_files')).toEqual([]);
  });

  test('fast downloads do not display progress', async ({ page }) => {
    await page.evaluate(() => {
      const w = window as any;
      w.fastFiles = true;
      w.progressShown = false;
      new MutationObserver((records) => {
        for (const record of records)
          for (const node of record.addedNodes)
            if (
              node instanceof Element &&
              (node.matches('progress') || node.querySelector('progress'))
            )
              w.progressShown = true;
      }).observe(document.body, { childList: true, subtree: true });
    });
    await page.keyboard.press('Enter');
    await expect.poll(() => calls(page, 'paste_clip')).toHaveLength(1);
    await page.waitForTimeout(350);
    expect(await page.evaluate(() => (window as any).progressShown)).toBe(false);
  });

  test('progress follows folder expansion and the row when moving away and back', async ({
    page,
  }) => {
    const input = page.getByRole('combobox');
    await input.press('Enter');
    await input.press('Enter');
    const preview = page.locator('aside');
    await expect(preview.getByRole('progressbar')).toBeVisible();
    expect(await fetched(page)).toEqual(['remote-0']);
    await page.evaluate(() => (window as any).progressFiles('remote-0', 1024, 8192));
    await expect(preview).toContainText('1.0 KB / 8.0 KB');
    await expect(preview.getByRole('progressbar')).toHaveAttribute('max', '8192');
    await input.press('ArrowDown');
    await expect(page.locator('#clip-item-remote-0 progress')).toHaveAttribute('value', '1024');
    await input.press('ArrowUp');
    await expect(preview.getByRole('progressbar')).toBeVisible();
    await finish(page);
    await expect(preview.getByRole('button', { name: 'Copy path' }).first()).toBeVisible();
    expect(await calls(page, 'paste_clip')).toEqual([]);
  });

  test('narrow rows allow cancellation and Esc wins over clearing search', async ({ page }) => {
    await page.setViewportSize({ width: 520, height: 460 });
    const input = page.getByRole('combobox');
    await input.fill('many');
    await expect(page.getByRole('grid')).toHaveAttribute('aria-busy', 'false');
    const row = page.locator('#clip-item-remote-0');
    for (const method of ['button', 'Escape']) {
      await input.press('Enter');
      await expect(row.getByRole('progressbar')).toBeVisible();
      if (method === 'button') await row.getByRole('button', { name: 'Cancel' }).click();
      else await input.press('Escape');
      await expect(row.getByRole('progressbar')).toHaveCount(0);
      await expect(input).toHaveValue('many');
    }
    expect(await calls(page, 'cancel_remote_files')).toHaveLength(2);
    expect(await calls(page, 'paste_clip', 'hide_quickbar')).toEqual([]);
  });

  for (const change of ['search', 'blur', 'hide']) {
    test(change + ' lets downloads finish without pasting', async ({ page }) => {
      const input = page.getByRole('combobox');
      await input.press('Enter');
      await expect(page.getByRole('progressbar')).toBeVisible();
      if (change === 'search') await input.fill('many');
      else if (change === 'blur')
        await page.evaluate(() => window.dispatchEvent(new Event('blur')));
      else
        await page.evaluate(() => {
          const w = window as any;
          w.emitTestEvent('quickbar-hidden');
          w.emitTestEvent('quickbar-opened');
        });
      await expect(page.getByRole('grid')).toHaveAttribute('aria-busy', 'false');
      await expect(page.getByRole('progressbar')).toBeVisible();
      await finish(page);
      await expect(page.getByRole('progressbar')).toHaveCount(0);
      await expect(
        page.locator('aside').getByRole('button', { name: 'Copy path' }).first()
      ).toBeVisible();
      expect(await calls(page, 'paste_clip', 'cancel_remote_files')).toEqual([]);
    });
  }

  test('preview cancels and resumes a partial file, and reports interruptions', async ({
    page,
  }) => {
    const preview = page.locator('aside');
    await page.keyboard.press('Enter');
    await expect(preview.getByRole('progressbar')).toBeVisible();
    await page.evaluate(() => (window as any).progressFiles('remote-0', 512, 2048));
    await preview.getByRole('button', { name: 'Cancel' }).click();
    await expect(preview).toContainText('Paused. Resume to finish.');
    const resume = preview.getByRole('button', { name: /Resume/ });
    await resume.click();
    await expect(preview).toContainText('512 B / 2.0 KB');
    await finish(page, 'remote-0', 'remote_transfer_interrupted');
    await expect(preview).toContainText('Transfer interrupted');
    expect(await calls(page, 'paste_clip')).toEqual([]);
    await resume.click();
    await expect.poll(() => fetched(page)).toHaveLength(3);
    await finish(page);
    await expect.poll(() => calls(page, 'paste_clip')).toHaveLength(1);
  });

  for (const [code, reason] of [
    ['remote_file_missing', 'Original file was deleted'],
    ['remote_no_space', 'Not enough space'],
    ['remote_device_offline', 'Office PC is offline'],
  ]) {
    test(code + ' stops use with a specific reason', async ({ page }) => {
      await page.keyboard.press('Enter');
      await expect(page.getByRole('progressbar')).toBeVisible();
      await finish(page, 'remote-0', code);
      await expect(page.locator('aside')).toContainText(reason);
      expect(await calls(page, 'paste_clip')).toEqual([]);
    });
  }

  for (const command of ['paste_clips', 'start_paste_sequence']) {
    test(command + ' downloads in order and preserves selection on failure', async ({ page }) => {
      const input = page.getByRole('combobox');
      await input.press('Shift+ArrowDown');
      await input.press('Control+k');
      await expect(page.locator('#action-merge')).toBeVisible();
      expect(await calls(page, 'preview_clip_text')).toEqual([]);
      await page.locator(command === 'paste_clips' ? '#action-merge' : '#action-sequence').click();
      await expect.poll(() => fetched(page)).toEqual(['remote-0']);
      await finish(page);
      await expect.poll(() => fetched(page)).toEqual(['remote-0', 'remote-1']);
      expect(await calls(page, command)).toEqual([]);
      await finish(page, 'remote-1', 'remote_no_space');
      await expect(page.locator('.qb-toast-pill')).toContainText('Not enough space');
      expect(await calls(page, command)).toEqual([]);
      await expect(page.getByRole('row', { selected: true })).toHaveCount(2);
      if (command === 'paste_clips') await input.press('Enter');
      else await page.getByRole('button', { name: /Paste in order/ }).click();
      await expect.poll(() => fetched(page)).toEqual(['remote-0', 'remote-1', 'remote-1']);
      await finish(page, 'remote-1');
      if (command === 'paste_clips') {
        await expect(page.locator('[data-result=merge]')).toBeVisible();
        await page.keyboard.press('Enter');
      }
      await expect
        .poll(async () => (await calls(page, command))[0]?.args.ids)
        .toEqual(['remote-0', 'remote-1']);
    });
  }
});

test('preview metadata keeps labels for screen readers and puts the full time in the title', async ({
  page,
}) => {
  const metadata = page.locator('aside dl');
  await expect(metadata.getByTitle(/^Last used /)).toHaveText('Just now');
  await expect(metadata.locator('dt:not(.sr-only)')).toHaveCount(0);
  const url = 'https://www.example.org/source';
  await page.evaluate(async (sourceUrl) => {
    const path = '/src/lib/stores/clipboard.svelte.ts';
    const { clipboardStore } = await import(path);
    (window as any).emitTestEvent('clipboard-changed', {
      ...clipboardStore.recentItems[0],
      copiedAt: 946728000.25,
      sourceUrl,
    });
  }, url);
  await expect(metadata.getByTitle(/^Copied .*2000/)).toBeVisible();
  const site = metadata.getByRole('button', { name: 'example.org', exact: true });
  await expect(site).toHaveAttribute('title', url);
  await site.click();
  await expect.poll(() => calls(page, 'open_url')).toEqual([{ cmd: 'open_url', args: { url } }]);
});

test('renders a bounded list and keyboard navigation reveals the selected row', async ({
  page,
}) => {
  expect(await page.getByRole('row').count()).toBeLessThan(20);
  await page.getByRole('combobox').focus();
  for (let i = 0; i < 30; i++) await page.keyboard.press('ArrowDown');
  await expect(page.getByRole('combobox')).toHaveAttribute(
    'aria-activedescendant',
    'clip-item-clip-30'
  );
  await expect(page.locator('#clip-item-clip-30')).toBeInViewport();
  expect(await page.getByRole('row').count()).toBeLessThan(20);
});

for (const index of [10, 25]) {
  test(`reopening a draft reveals the edited row at index ${index}`, async ({ page }) => {
    const input = page.getByRole('combobox');
    const row = page.locator(`#clip-item-clip-${index}`);
    const draft = page.locator('aside textarea');
    await input.focus();
    for (let i = 0; i < index; i++) await page.keyboard.press('ArrowDown');
    await expect(row).toBeInViewport();
    await page.locator('aside').getByRole('button', { name: 'Edit content' }).click();
    await draft.fill('Unsaved draft');
    await page.evaluate(() => (window as any).emitTestEvent('quickbar-hidden'));
    await expect(page.locator('#clip-item-clip-0')).toBeInViewport();
    await page.evaluate(() => (window as any).emitTestEvent('quickbar-opened'));
    await expect(draft).toHaveValue('Unsaved draft');
    await expect(row).toBeInViewport();
    await expect(row).toHaveAttribute('data-active', 'true');
    await draft.press('Escape');
    await expect(input).toBeFocused();
    await input.press('Enter');
    await expect
      .poll(async () => (await calls(page, 'paste_clip')).map((c) => c.args.id))
      .toEqual([`clip-${index}`]);
  });
}

test('Enter submits the current query once without waiting for debounce', async ({ page }) => {
  await page.getByRole('combobox').fill('needle');
  await page.keyboard.press('Enter');
  await expect
    .poll(() => calls(page, 'paste_clip'))
    .toEqual([{ cmd: 'paste_clip', args: { id: 'needle', mode: 'default', plain: false } }]);
});

test('takePlain paste format makes Enter plain and ⌥Enter rich', async ({ page }) => {
  await page.evaluate(() => (window as any).__setPasteFormat('takePlain'));
  await page.evaluate(() => (window as any).emitTestEvent('settings-changed'));
  await page.waitForTimeout(100);
  await page.getByRole('combobox').fill('plain-default');
  await page.keyboard.press('Enter');
  await expect
    .poll(() => calls(page, 'paste_clip'))
    .toEqual([{ cmd: 'paste_clip', args: { id: 'plain-default', mode: 'default', plain: true } }]);
  await page.getByRole('combobox').fill('plain-inverted');
  await page.keyboard.press('Alt+Enter');
  await expect
    .poll(async () => (await calls(page, 'paste_clip')).map((c) => c.args.plain))
    .toEqual([true, false]);
});

test('closing the session cancels Enter while a search is running', async ({ page }) => {
  await page.getByRole('combobox').evaluate((input: HTMLInputElement) => {
    input.value = 'cancelled';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    for (const key of ['Enter', 'Escape'])
      input.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
  });
  await page.waitForTimeout(150);
  const used = await calls(page, 'search_clips', 'paste_clip');
  expect(used.map((c) => c.cmd)).toEqual(['search_clips']);
  expect(used[0].args.query).toBe('cancelled');
});

test('large searches show a truncation notice and reset the scroller', async ({ page }) => {
  await page.locator('#clipboard-results').evaluate((el) => {
    el.scrollTop = 1200;
  });
  await page.getByRole('combobox').fill('many');
  await expect(page.getByText('Showing the first 1000 results. Refine your search.')).toBeVisible();
  await expect(page.getByRole('combobox')).toHaveAttribute(
    'aria-activedescendant',
    'clip-item-clip-0'
  );
  expect(await page.getByRole('row').count()).toBeLessThan(20);
});

test('IME composition does not search or paste before composition ends', async ({ page }) => {
  const input = page.getByRole('combobox');
  await input.dispatchEvent('compositionstart');
  await input.fill('中');
  await input.dispatchEvent('keydown', { key: 'Enter', isComposing: true, bubbles: true });
  await page.waitForTimeout(60);
  expect(await calls(page, 'search_clips', 'paste_clip')).toEqual([]);
  await input.dispatchEvent('compositionend');
  await expect.poll(async () => (await calls(page, 'search_clips')).length > 0).toBe(true);
});

test('IME confirmation after compositionend leaves Enter available for the next paste', async ({
  page,
}) => {
  const input = page.getByRole('combobox');
  const prevented = await input.evaluate((element: HTMLInputElement) => {
    element.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true }));
    element.value = '中文';
    element.dispatchEvent(new InputEvent('input', { bubbles: true, isComposing: true }));
    element.dispatchEvent(new CompositionEvent('compositionend', { bubbles: true }));
    const confirmation = new KeyboardEvent('keydown', {
      key: 'Enter',
      keyCode: 229,
      isComposing: false,
      bubbles: true,
      cancelable: true,
    });
    element.dispatchEvent(confirmation);
    return confirmation.defaultPrevented;
  });
  expect(prevented).toBe(false);
  await expect(page.getByRole('row')).toHaveCount(1);
  expect(await calls(page, 'paste_clip')).toEqual([]);
  await input.press('Enter');
  await expect
    .poll(() => calls(page, 'paste_clip'))
    .toEqual([{ cmd: 'paste_clip', args: { id: '中文', mode: 'default', plain: false } }]);
});

test('Tab reaches controls and screenshots cover both panel sizes', async ({
  page,
  browserName,
}, testInfo) => {
  await page.getByRole('combobox').focus();
  await page.keyboard.press(browserName === 'webkit' ? 'Alt+Tab' : 'Tab');
  await expect(page.getByRole('button', { name: 'History', exact: true })).toBeFocused();
  await page.screenshot({ path: testInfo.outputPath('quickbar-wide.png') });
  const link = page.locator('#clip-item-clip-1');
  await link.hover();
  await expect(
    page.locator('aside footer').getByRole('button', { name: 'Open link' })
  ).toBeVisible();
  await page.screenshot({
    animations: 'disabled',
    path: testInfo.outputPath('quickbar-link-preview.png'),
  });
  await expect(
    page.locator('aside footer').getByRole('button', { name: 'Show QR code' })
  ).toBeVisible();
  await page.keyboard.press('Control+Shift+i');
  await expect(link.getByRole('button', { name: 'Show QR code' })).toBeVisible();
  await page.screenshot({
    animations: 'disabled',
    path: testInfo.outputPath('quickbar-link-row.png'),
  });
  await page.keyboard.press('Control+Shift+i');
  await page.locator('aside header').getByRole('button', { name: 'Item actions' }).click();
  await expect(page.getByRole('menuitem', { name: 'Show QR code' })).toBeVisible();
  await page.screenshot({
    animations: 'disabled',
    path: testInfo.outputPath('quickbar-link-menu.png'),
  });
  await page.keyboard.press('Escape');
  await page.locator('#clip-item-clip-2').hover();
  await expect(page.locator('aside header').getByRole('button', { name: 'Annotate' })).toHaveCount(
    0
  );
  await expect(
    page.locator('aside footer').getByRole('button', { name: 'Annotate' })
  ).toBeVisible();
  await expect(page.locator('aside .img-checkerboard img')).toBeVisible();
  await page.screenshot({
    animations: 'disabled',
    path: testInfo.outputPath('quickbar-image-preview.png'),
  });
  await page.locator('#clip-item-clip-0').hover();
  await expect(page.locator('aside footer').getByRole('button', { name: 'Split' })).toBeVisible();
  await page.evaluate(() => {
    localStorage.setItem('theme', 'dark');
    window.dispatchEvent(new StorageEvent('storage', { key: 'theme', newValue: 'dark' }));
  });
  await expect(page.locator('html')).toHaveClass(/dark/);
  await page.screenshot({ path: testInfo.outputPath('quickbar-dark.png') });
  await page.locator('#clip-item-clip-0 .clip-hit').click({ button: 'right' });
  await expect(page.getByRole('menuitem', { name: 'Split paste' })).toBeVisible();
  await page.locator('#action-transform').hover();
  await expect(page.locator('#action-upper')).toBeVisible();
  const cases = page.locator('#action-upper > svg, #action-lower > svg, #action-capitalize > svg');
  await expect(cases).toHaveCount(3);
  expect(
    new Set(await cases.evaluateAll((nodes) => nodes.map((node) => node.innerHTML))).size
  ).toBe(3);
  await page.screenshot({
    animations: 'disabled',
    path: testInfo.outputPath('quickbar-text-menu-dark.png'),
  });
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  await page.locator('#clip-item-clip-3 .clip-hit').click({ button: 'right' });
  await expect(page.locator('#action-compactJson > svg')).toBeVisible();
  expect(await page.locator('#action-compactJson > svg').innerHTML()).not.toBe(
    await page.locator('#action-formatJson > svg').innerHTML()
  );
  await page.locator('#action-formatJson').click();
  await expect(page.locator('aside pre').first()).toContainText('"autoPaste": true');
  await page.screenshot({
    animations: 'disabled',
    path: testInfo.outputPath('quickbar-json-result.png'),
  });
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Settings and more' }).click();
  await expect(page.locator('#action-settings')).toBeVisible();
  await page.screenshot({
    animations: 'disabled',
    path: testInfo.outputPath('quickbar-gear-menu.png'),
  });
  await page.keyboard.press('Escape');
  await page.setViewportSize({ width: 560, height: 480 });
  await expect(page.locator('aside')).toHaveCount(0);
  await page.screenshot({ path: testInfo.outputPath('quickbar-narrow.png') });
  await page.setViewportSize({ width: 820, height: 600 });
  await page.evaluate(() => {
    window.dispatchEvent(new StorageEvent('storage', { key: 'theme', newValue: 'light-pink' }));
  });
  await expect(page.locator('html')).toHaveClass(/light-pink/);
  await page.screenshot({ path: testInfo.outputPath('quickbar-pink.png') });
});

for (const alpha of ['opaque', 'transparent']) {
  test('screenshots cover ' + alpha + ' image bounds in all themes', async ({ page }, info) => {
    if (alpha === 'transparent') {
      await page.evaluate(() => {
        const canvas = document.createElement('canvas');
        canvas.width = 240;
        canvas.height = 144;
        const ctx = canvas.getContext('2d')!;
        ctx.fillStyle = '#476ac7';
        ctx.fillRect(0, 0, 240, 144);
        ctx.clearRect(60, 32, 120, 80);
        (window as any).qrImage = canvas.toDataURL();
      });
    }
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('ArrowDown');
    const frame = page.locator('aside .img-checkerboard');
    await expect(frame.locator('img')).toBeVisible();
    await expect(frame).toHaveCSS('background-image', /linear-gradient/);
    await expect(frame.locator('..')).toHaveCSS('background-image', 'none');
    expect(await frame.boundingBox()).toEqual(await frame.locator('img').boundingBox());
    expect((await frame.locator('..').boundingBox())!.width).toBeGreaterThan(
      (await frame.boundingBox())!.width
    );
    for (const theme of ['light', 'dark', 'light-pink']) {
      if (theme !== 'light') {
        await page.evaluate(
          (newValue) =>
            window.dispatchEvent(new StorageEvent('storage', { key: 'theme', newValue })),
          theme
        );
        await expect(page.locator('html')).toHaveClass(new RegExp(theme));
      }
      await page.screenshot({
        path: info.outputPath('quickbar-' + alpha + '-' + theme + '.png'),
        animations: 'disabled',
      });
    }
  });
}

test('screenshots cover multi-selection widths and stitch tabs', async ({ page }, info) => {
  for (const id of [2, 9]) {
    const row = page.locator('#clip-item-clip-' + id);
    await row.hover();
    await row.getByRole('button', { name: 'Select / deselect' }).click();
  }
  const bar = page.locator('.qb-filter-bar');
  const sequence = bar.getByRole('button', { name: 'Paste in order' });
  const stitch = bar.getByRole('button', { name: 'Stitch images' });
  const cancel = bar.getByRole('button', { name: 'Cancel' });
  await expect(sequence).toBeVisible();
  for (const label of ['Favorite selected', 'Delete selected']) {
    const button = bar.getByRole('button', { name: label });
    await expect(button).toHaveAttribute('title', label);
    await expect(button).toHaveText('');
    await expect(button.locator('svg')).toHaveCSS('width', '16px');
  }
  await expect(page.locator('aside .img-checkerboard img')).toBeVisible();
  await page.screenshot({
    path: info.outputPath('quickbar-multi-wide.png'),
    animations: 'disabled',
  });
  await page.setViewportSize({ width: 420, height: 480 });
  await expect(sequence).toBeHidden();
  await expect(stitch).toBeVisible();
  await expect(cancel).toBeInViewport({ ratio: 1 });
  expect((await stitch.boundingBox())!.y).toEqual((await cancel.boundingBox())!.y);
  expect(await bar.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
  await page.screenshot({
    path: info.outputPath('quickbar-multi-narrow.png'),
    animations: 'disabled',
  });
  await bar.getByRole('button', { name: 'More actions' }).click();
  await expect(page.getByRole('menuitem', { name: 'Paste in order' })).toBeVisible();
  await page.keyboard.press('Escape');
  await page.setViewportSize({ width: 820, height: 600 });
  await stitch.click();
  const result = page.locator('[data-result=stitch]');
  await expect(result).toHaveCSS('animation-duration', '0.12s');
  const tabs = result.locator('.qb-tabs');
  await expect(tabs.locator('button')).toHaveText(['Vertical', 'Horizontal']);
  await tabs.getByText('Horizontal').click();
  await expect(result.locator('figcaption')).toHaveText('160 × 40');
  await expect(tabs).toHaveAttribute('data-sliding', '');
  await expect(tabs.locator('[aria-pressed=true]')).toHaveText('Horizontal');
  await page.screenshot({
    path: info.outputPath('quickbar-stitch-tabs.png'),
    animations: 'disabled',
  });
  await page.keyboard.press('ArrowRight');
  await expect(tabs.locator('[aria-pressed=true]')).toHaveText('Vertical');
  await expect(result.locator('figcaption')).toHaveText('80 × 80');
});

for (const layout of ['split', 'hidden', 'narrow']) {
  test('screenshots cover toast above status bar with layout ' + layout, async ({ page }, info) => {
    if (layout === 'hidden') await page.keyboard.press('Control+Shift+i');
    if (layout === 'narrow') await page.setViewportSize({ width: 520, height: 480 });
    await expect(page.locator('aside')).toHaveCount(layout === 'split' ? 1 : 0);
    await page.keyboard.press('Control+p');
    const pill = page.locator('.qb-toast-pill');
    await expect(pill).toHaveText('Added to Favorites');
    await page.screenshot({
      path: info.outputPath('quickbar-toast-' + layout + '.png'),
      animations: 'disabled',
    });
    const toast = (await pill.boundingBox())!;
    const list = (await page.locator('main').boundingBox())!;
    const footer = (await page.locator('.qb-footer').boundingBox())!;
    expect(Math.abs(toast.x + toast.width / 2 - list.x - list.width / 2)).toBeLessThan(1);
    expect(toast.y + toast.height).toBeLessThan(footer.y);
    expect(toast.y + toast.height).toBeLessThanOrEqual(list.y + list.height);
    expect(toast.x + toast.width).toBeLessThanOrEqual(list.x + list.width);
  });
}

test('preview titles match link and file counts while filters stay plural', async ({ page }) => {
  const title = page.locator('aside header');
  await page.keyboard.press('ArrowDown');
  await expect(title).toHaveText('Link');
  await expect(page.locator('.qb-filters')).toContainText('Links');
  for (let i = 1; i < 4; i++) await page.keyboard.press('ArrowDown');
  await expect(title).toHaveText('Files');
  for (let i = 4; i < 8; i++) await page.keyboard.press('ArrowDown');
  await expect(title).toHaveText('File');
  await expect(page.locator('aside dd').filter({ hasText: '1 file' })).toHaveText('1 file');
  await expect(page.locator('.qb-filters')).toContainText('Files');
});

test('color formats omit icons and align with the other menu labels', async ({ page }) => {
  await page.evaluate(() => (window as any).splitExample('#476ac7', null));
  await page.locator('#clip-item-split-example .clip-hit').click({ button: 'right' });
  const formats = page.locator('#action-hex, #action-rgb, #action-hsl');
  await expect(formats).toHaveText(['HEX', 'RGB', 'HSL']);
  await expect(formats.locator('svg')).toHaveCount(0);
  const labels = page.locator(
    '#action-copy span.truncate, #action-hex span.truncate, #action-rgb span.truncate, #action-hsl span.truncate'
  );
  await expect(labels).toHaveCount(4);
  expect(
    new Set(
      await labels.evaluateAll((nodes) => nodes.map((node) => (node as HTMLElement).offsetLeft))
    ).size
  ).toBe(1);
});

test('hiding QuickBar removes the menu without animation frames', async ({ page }) => {
  await page.keyboard.press('Control+k');
  await expect(page.getByPlaceholder('Search actions')).toBeFocused();
  await hideWithoutAnimation(page);
  await expectListOnReopen(page);
});

test('a toast that expires while hidden leaves no exit on reopen', async ({ page }) => {
  await page.clock.install();
  await page.keyboard.press('Control+p');
  const toast = page.locator('.qb-toast-pill');
  await expect(toast).toHaveText('Added to Favorites');
  await hideWithoutAnimation(page);
  await page.clock.fastForward(2100);
  expect(await toast.count()).toBe(0);
  await expectListOnReopen(page);
  expect(await toast.count()).toBe(0);
});

test('hiding QuickBar removes a narrow result without animation frames', async ({ page }) => {
  await page.setViewportSize({ width: 510, height: 450 });
  await page.keyboard.press('Control+k');
  await page.getByPlaceholder('Search actions').fill('upper');
  await page.locator('#action-upper').click();
  await expect(page.locator('[data-result="upper"]')).toBeVisible();
  await hideWithoutAnimation(page);
  await expectListOnReopen(page);
  await expect(page.locator('aside')).toHaveCount(0);
});

test('menu fades inert, restores focus and reopens without stale search or duplicate panels', async ({
  page,
}) => {
  await page.keyboard.press('Control+k');
  const query = page.getByPlaceholder('Search actions');
  await query.fill('uppercase');
  await expect(page.locator('#action-upper')).toBeVisible();
  const closing = await query.evaluate(async (input) => {
    const menu = input.closest('[role=menu]')!;
    input.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })
    );
    await Promise.resolve();
    const layer = menu.closest('[inert]');
    const focused = document.activeElement;
    focused?.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'k', ctrlKey: true, bubbles: true, cancelable: true })
    );
    return { inert: !!layer, focus: focused?.id };
  });
  expect(closing).toEqual({ inert: true, focus: 'quickbar-search' });
  await expect(query).toBeFocused();
  await expect(query).toHaveValue('');
  await expect(page.locator('[role=menu]')).toHaveCount(1);
  await expect(page.locator('#action-paste')).toBeVisible();
  const duration = await query.evaluate(async (input) => {
    const panel = input.closest('[role=menu]')!;
    input.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })
    );
    await Promise.resolve();
    const layer = panel.closest('[inert]')!;
    while (layer.isConnected) {
      const active = layer.getAnimations().find((a) => a.effect?.getTiming().duration);
      if (active) return active.effect!.getTiming().duration;
      await new Promise(requestAnimationFrame);
    }
    return 0;
  });
  expect(duration).toBe(80);
  await expect(page.locator('[role=menu]')).toHaveCount(0);
  await expect(page.locator('#quickbar-search')).toBeFocused();
});

test('filters and tabs slide only when selection changes', async ({ page }) => {
  for (const [selector, label] of [
    ['.qb-filters', 'Links'],
    ['.qb-header .qb-tabs', 'Favorites'],
  ]) {
    const group = page.locator(selector);
    const indicator = () =>
      group.evaluate((node) => {
        const pressed = node.querySelector<HTMLElement>('[aria-pressed=true]')!;
        const style = getComputedStyle(node, '::before');
        return {
          duration: style.transitionDuration,
          easing: style.transitionTimingFunction,
          offset: new DOMMatrixReadOnly(style.transform).m41,
          target: pressed.offsetLeft,
        };
      });
    expect((await indicator()).duration).toBe('0s');
    await group.getByRole('button', { name: label, exact: true }).click();
    await expect.poll(async () => (await indicator()).duration).toContain('0.16s');
    expect((await indicator()).easing).toContain('ease-out');
    await expect
      .poll(async () => {
        const { offset, target } = await indicator();
        return Math.abs(offset - target);
      })
      .toBeLessThan(1);
    await group.evaluate((node) =>
      Promise.all(node.getAnimations().map((animation) => animation.finished))
    );
    await page.setViewportSize({ width: selector === '.qb-filters' ? 560 : 820, height: 490 });
    expect(await group.evaluate((node) => node.getAnimations().length)).toBe(0);
  }
});

test('reduced motion skips image, result, menu and indicator animations', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  const filters = page.locator('.qb-filters');
  await filters.getByText('Images').click();
  const frame = page.locator('aside .img-checkerboard');
  await expect(frame.locator('img')).toBeVisible();
  await expect(frame).toHaveCSS('animation-name', 'none');
  expect(
    await filters.evaluate((el) => getComputedStyle(el, '::before').transitionProperty)
  ).not.toContain('transform');
  await page.keyboard.press('Control+k');
  await expect(page.locator('[role=menu]')).toHaveCSS('animation-name', 'none');
  await page.locator('#action-compress').click();
  await expect(page.locator('[data-result=compress]')).toHaveCSS('animation-name', 'none');
  await expect(page.locator('[role=menu]')).toHaveCount(0);
});

test('QuickBar icon size follows whether the button shows text', async ({ page }) => {
  await page.keyboard.press('ArrowDown');
  const header = page.locator('aside header button svg');
  await expect(header).toHaveCount(4);
  for (const icon of await header.all()) await expect(icon).toHaveCSS('width', '16px');
  for (const icon of await page.locator('.qb-footer-icon svg').all())
    await expect(icon).toHaveCSS('width', '16px');
  const featured = page.locator('aside .featured button svg');
  await expect(featured).toHaveCount(2);
  await expect(featured.last()).toHaveCSS('width', '14px');
  await page.setViewportSize({ width: 620, height: 480 });
  await expect(featured.last()).toHaveCSS('width', '16px');
  await page.keyboard.press('Control+k');
  await expect(page.locator('#action-qr > svg')).toHaveCSS('width', '14px');
  await expect(page.locator('#action-qr')).toHaveAccessibleName('Show QR code');
});

test('10000 loaded results keep the DOM bounded', async ({ page }) => {
  await page.evaluate(async () => {
    const path = '/src/lib/stores/clipboard.svelte.ts';
    const { clipboardStore } = await import(path);
    const item = clipboardStore.recentItems[0];
    clipboardStore.recentItems = Array.from({ length: 10000 }, (_, index) => ({
      ...item,
      id: `scale-${index}`,
      timestamp: item.timestamp - index,
    }));
    await new Promise<void>((resolve) =>
      requestAnimationFrame(() => requestAnimationFrame(() => resolve()))
    );
  });
  expect(await page.getByRole('row').count()).toBeLessThan(20);
});

test('tracking cleanup leads the common actions and cleaned links keep extras in the menu', async ({
  page,
}) => {
  const input = page.getByRole('combobox');
  const preview = page.locator('aside');
  const featured = preview.locator('footer .featured > button');
  await input.fill('tracked');
  await expect(featured).toHaveText(['Open link', 'QR code']);
  await expect(preview.locator('dl button')).toHaveCount(1);
  await expect(preview.locator('dl')).not.toContainText('utm_source');
  await input.press('Control+k');
  await expect(page.locator('#action-original')).toContainText('Paste original link');
  await expect(page.locator('#action-report')).toContainText('Report a link cleaning issue');
  await page.keyboard.press('Escape');
  await input.fill('uncleaned');
  await expect(featured).toHaveText(['Clean link', 'Open link']);
  await expect(featured.first()).toHaveAccessibleName('Remove tracking parameters');
  await expect(preview.locator('dl button')).toHaveCount(1);
  await page.keyboard.press('Control+Shift+i');
  await expect(
    page.locator('#clip-item-uncleaned').getByRole('button', { name: 'Remove tracking parameters' })
  ).toBeVisible();
  await page.keyboard.press('Control+Shift+i');
  await featured.first().click();
  await expect(page.locator('[data-result=cleanLinks] pre').first()).toHaveText(
    'https://example.org/'
  );
  expect(await calls(page, 'use_draft')).toEqual([]);
  await page.keyboard.press('Enter');
  await expect
    .poll(async () => (await calls(page, 'use_draft'))[0]?.args)
    .toEqual({ text: 'https://example.org/', mode: 'default' });
  expect(await page.evaluate(() => localStorage.getItem('learned-clean'))).toBe('3');
});

test('actions restore cleaned text and report only cleaning metadata', async ({ page }) => {
  await page.getByRole('combobox').fill('tracked');
  const preview = page.locator('aside');
  await expect(preview.locator('footer .featured > button')).toHaveText(['Open link', 'QR code']);
  await expect(preview.locator('dl')).not.toContainText('utm_source');
  const input = page.getByRole('combobox');
  await input.press('Control+k');
  await page.locator('#action-original').click();
  await expect(preview.locator('pre')).toContainText('&utm_source=feed&spm_id_from=333');
  await expect(preview.getByText('Original', { exact: true })).toHaveCount(0);
  await page.keyboard.press('Escape');
  await input.press('Control+k');
  await page.locator('#action-report').click();
  await expect.poll(async () => (await calls(page, 'open_url')).length).toBe(1);
  const [report] = await calls(page, 'open_url');
  const reportUrl = new URL(report.args.url);
  expect(reportUrl.pathname).toBe('/RustyPiano/ClipLeaf/issues/new');
  expect(reportUrl.searchParams.get('title')).toBe('Link cleaning problem: example.com');
  const reportBody = reportUrl.searchParams.get('body');
  expect(reportBody).toContain('utm_*, spm_id_from');
  expect(reportBody).not.toContain('https://');
  expect(reportBody).not.toContain('reader');
  expect(reportBody).not.toContain('8443');
  await input.fill('shared-post');
  await expect(page.locator('#clip-item-shared-post')).toBeVisible();
  await input.press('Control+k');
  await page.locator('#action-original').click();
  await page.keyboard.press('Enter');
  await expect
    .poll(async () => (await calls(page, 'use_draft')).at(-1)?.args)
    .toEqual({
      text: 'Read this: https://reader@example.com:8443/post?id=1&utm_source=feed&spm_id_from=333',
      mode: 'default',
    });
});

test('screenshots cover preview metadata for links, text, images and files', async ({
  page,
}, info) => {
  await page.evaluate(() => (window as any).loadRemoteFiles());
  await page.evaluate(() => (window as any).loadMetadataExamples());
  const preview = page.locator('aside');
  const metadata = preview.locator('dl');
  const rows = metadata.locator(':scope > div');
  const featured = preview.locator('footer .featured > button');
  const time = metadata.getByTitle(/^Copied /);
  const select = async (id: string) => {
    const active = page.locator('[data-active=true]');
    const from = Number(await active.getAttribute('aria-rowindex'));
    const to = Number(await page.locator('#clip-item-' + id).getAttribute('aria-rowindex'));
    for (let step = 0; step < Math.abs(to - from); step++)
      await page.getByRole('combobox').press(to > from ? 'ArrowDown' : 'ArrowUp');
    await expect(active).toHaveId('clip-item-' + id);
  };
  const shot = (name: string) =>
    preview.screenshot({ animations: 'disabled', path: info.outputPath(name) });
  const truncated = (element: Locator) => element.evaluate((el) => el.scrollWidth > el.clientWidth);

  await select('meta-tracked');
  await expect(featured).toHaveText(['Clean link', 'Open link']);
  await expect(rows).toHaveCount(1);
  await expect(
    metadata.getByRole('button', { name: 'Show clips from Google Chrome' })
  ).toBeVisible();
  await expect(metadata.getByRole('button', { name: 'bilibili.com' })).toHaveCount(0);
  await expect(time).toHaveText('Just now');
  await shot('metadata-link-tracking.png');

  await select('meta-cleaned');
  await expect(featured).toHaveText(['Open link', 'QR code']);
  await expect(rows).toHaveCount(1);
  await expect(metadata.getByRole('button', { name: 'news.ycombinator.com' })).toHaveAttribute(
    'title',
    'https://news.ycombinator.com/item?id=42'
  );
  await expect(time).toHaveText(/^\d+m ago$/);
  const chrome = metadata.getByRole('button', { name: 'Show clips from Google Chrome' });
  expect(await truncated(chrome.locator('span'))).toBe(false);
  expect(await truncated(time)).toBe(false);
  await shot('metadata-link-cleaned.png');

  await select('meta-notes');
  await expect(rows).toHaveCount(2);
  await expect(rows.nth(1).locator('dd')).toHaveText(['274 chars', '· 6 lines', '· Rich text']);
  await expect(metadata.getByRole('button', { name: 'developer.apple.com' })).toBeVisible();
  await shot('metadata-text.png');

  await select('clip-2');
  await expect(rows.nth(1).locator('dd')).toHaveText(['80 × 40', '· 750.0 KB']);
  await expect(metadata.getByRole('button', { name: 'Show clips from Editor' })).toBeVisible();
  await shot('metadata-image.png');

  await select('clip-4');
  await expect(rows.nth(1).locator('dd')).toHaveText(['2 files']);
  await shot('metadata-files.png');

  await page.setViewportSize({ width: 390, height: 480 });
  await select('meta-notes');
  await page.keyboard.press('Control+Shift+i');
  expect((await preview.boundingBox())!.width).toBeGreaterThan(380);
  await expect(metadata.getByRole('button', { name: 'developer.apple.com' })).toBeVisible();
  await shot('metadata-narrow.png');

  const longName = 'A Very Long Source Application Name That Forces Metadata Truncation';
  await page.evaluate(async (sourceApp) => {
    const path = '/src/lib/stores/clipboard.svelte.ts';
    const { clipboardStore } = await import(path);
    (window as any).emitTestEvent('clipboard-changed', {
      ...clipboardStore.recentItems.find((item: { id: string }) => item.id === 'meta-notes'),
      sourceApp,
    });
  }, longName);
  const longApp = metadata.getByRole('button', { name: 'Show clips from ' + longName });
  await expect(longApp).toBeVisible();
  const site = metadata.getByRole('button', { name: 'developer.apple.com' });
  expect(await truncated(site)).toBe(true);
  expect(await truncated(longApp.locator('span'))).toBe(true);
  expect(await truncated(time)).toBe(false);
  const fontSize = await site.evaluate((el) => parseFloat(getComputedStyle(el).fontSize));
  expect((await site.locator('..').boundingBox())!.width).toBeCloseTo(fontSize * 4.5, 0);
  await shot('metadata-narrow-long-source.png');

  await page.setViewportSize({ width: 820, height: 600 });
  await select('remote-0');
  await expect(rows.first()).toContainText('Office PC');
  await expect(metadata.getByRole('button', { name: 'Show clips from Editor' })).toBeVisible();
  await expect(metadata.locator('img')).toHaveCount(0);
  await expect(rows.nth(1).locator('dd')).toHaveText(['2 files', '· 2.0 KB']);
  await shot('metadata-remote-files.png');

  for (const id of ['clip-2', 'clip-4']) {
    const row = page.locator('#clip-item-' + id);
    await row.hover();
    await row.getByRole('button', { name: 'Select / deselect' }).click();
  }
  await expect(metadata.getByRole('button', { name: 'Editor' })).toBeDisabled();
  await shot('metadata-multi.png');
  await page.locator('.qb-filter-bar').getByRole('button', { name: 'Cancel' }).click();

  await page.evaluate(() => {
    const w = window as any;
    w.locale = 'zh-CN';
    w.emitTestEvent('settings-changed');
  });
  await select('meta-tracked');
  await expect(featured).toHaveText(['清理链接', '打开链接']);
  await select('meta-notes');
  await expect(rows.nth(1).locator('dd')).toHaveText(['274 字符', '· 6 行', '· 富文本']);
  await expect(metadata.getByTitle(/^复制时间 /)).toHaveText('24分钟前');
  await shot('metadata-text-zh.png');
});

test('screenshots cover QR content with the first visible image after recognition', async ({
  page,
}, info) => {
  await page.evaluate(
    ({ data, size }) => {
      const w = window as any;
      const canvas = document.createElement('canvas');
      canvas.width = canvas.height = size * 10;
      const context = canvas.getContext('2d')!;
      context.fillStyle = '#fff';
      context.fillRect(0, 0, canvas.width, canvas.height);
      context.fillStyle = '#000';
      data.forEach((row, y) =>
        row.forEach((dark, x) => {
          if (dark) context.fillRect(x * 10, y * 10, 10, 10);
        })
      );
      w.qrImage = canvas.toDataURL();
      w.qrPending = true;
    },
    encodeQrCode('https://clipleaf.app/', { ecc: 'M', border: 4 })
  );
  const input = page.getByRole('combobox');
  await input.press('ArrowDown');
  await input.press('ArrowDown');
  await expect
    .poll(
      async () => (await calls(page, 'get_clip')).filter((call) => call.args.id === 'clip-2').length
    )
    .toBe(1);
  const image = page.locator('aside .img-checkerboard');
  await expect(image).toBeHidden();
  await page.evaluate(() => {
    const w = window as any;
    w.qrPending = false;
    w.emitTestEvent('image-qr-ready', 'clip-2');
  });
  await expect(image).toBeVisible();
  await expect(
    page.locator('aside [role=group]').filter({ hasText: 'https://clipleaf.app/' })
  ).toBeVisible();
  await expect(image).toHaveCSS('animation-duration', '0.1s');
  await page.screenshot({
    path: info.outputPath('quickbar-qr-preview.png'),
    animations: 'disabled',
  });
  await input.press('ArrowUp');
  await expect(image).toHaveCount(0);
  await input.press('ArrowDown');
  await expect(image).toBeVisible();
  await expect(image).toHaveCSS('animation-name', 'none');
  await expect(page.locator('aside')).toContainText('https://clipleaf.app/');
  expect(await calls(page, 'decode_qr_code')).toEqual([]);
});

test('image preview opens decoded QR links', async ({ page }) => {
  const preview = page.locator('aside');
  await page.getByRole('combobox').fill('');
  await page.getByRole('combobox').focus();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  const decoded = preview.getByRole('group', { name: 'QR code in this image' });
  await expect(decoded).toContainText('https://clipleaf.app/');
  await decoded.getByRole('button', { name: 'Open link' }).click();
  await expect
    .poll(async () => (await calls(page, 'open_url')).at(-1)?.args.url)
    .toBe('https://clipleaf.app/');
});

test('remote clips show the computer in the list and keep the source filter in the preview', async ({
  page,
}) => {
  await page.evaluate(async () => {
    const path = '/src/lib/stores/clipboard.svelte.ts';
    const { clipboardStore } = await import(path);
    const w = window as any;
    w.syncStatus.devices = [w.peer];
    w.emitTestEvent('clipboard-changed', {
      ...clipboardStore.recentItems[0],
      sourceDevice: w.peer.name,
    });
  });
  const row = page.getByRole('row').first().locator('.row-meta');
  await expect(row).toContainText('Office PC');
  await expect(row).not.toContainText('Editor');
  const metadata = page.locator('aside dl');
  await expect(metadata.getByText('Office PC')).toBeVisible();
  await expect(metadata.getByRole('button', { name: 'Show clips from Editor' })).toBeVisible();
  await page.evaluate(() => (window as any).emitTestEvent('confirm-clear-history'));
  await expect(page.getByRole('alertdialog')).toContainText('Only this computer');
});

test('tray clear opens the same cancellable confirmation as QuickBar', async ({ page }) => {
  const requestClear = () =>
    page.evaluate(() => (window as any).emitTestEvent('confirm-clear-history'));
  const dialog = page.getByRole('alertdialog');
  await requestClear();
  await expect(dialog.getByRole('button', { name: 'Cancel' })).toBeFocused();
  await expect(dialog).not.toContainText('Only this computer');
  await page.keyboard.press('Enter');
  await expect(dialog).toBeHidden();
  expect(await calls(page, 'clear_non_pinned_history')).toEqual([]);
  await requestClear();
  await dialog.getByRole('button', { name: 'Clear', exact: true }).click();
  await expect.poll(async () => (await calls(page, 'clear_non_pinned_history')).length).toBe(1);
});

test('Windows shortcut hints use the same key names in the footer and menu', async ({ page }) => {
  await page.addInitScript(() =>
    Object.defineProperty(navigator, 'userAgent', { value: 'Windows NT 10.0' })
  );
  await page.reload();
  const footer = page.locator('.quickbar-panel > footer');
  await expect(footer).toContainText('Ctrl+Enter');
  await expect(footer).toContainText('Ctrl+K');
  await expect(
    page.locator('aside footer').getByRole('button', { name: 'Paste Enter', exact: true })
  ).toBeVisible();
  await footer.getByRole('button', { name: 'Settings and more', exact: true }).click();
  await page.locator('#action-shortcuts').click();
  const menu = page.locator('#submenu');
  for (const shortcut of ['Ctrl+K', 'Ctrl+P', 'Alt+Enter', 'Ctrl+Shift+↑↓', 'Ctrl+Backspace']) {
    await expect(menu.getByText(shortcut, { exact: true })).toBeVisible();
  }
});

test('copy mode offers paste in the preview and plain-text copy in actions', async ({ page }) => {
  await page.evaluate(() => {
    (window as any).autoPaste = false;
    (window as any).emitTestEvent('settings-changed');
  });
  const preview = page.locator('aside footer');
  const input = page.getByRole('combobox');
  for (let i = 0; i < 3; i++) await input.press('ArrowDown');
  await expect(preview.getByRole('button', { name: /^Copy (Enter|↵)$/ })).toBeVisible();
  await expect(preview.getByRole('button', { name: 'Paste', exact: true })).toBeVisible();
  await input.press('Control+k');
  await page.getByPlaceholder('Search actions').fill('plain text');
  await page.locator('#action-format').click();
  await expect
    .poll(async () => (await calls(page, 'paste_clip')).at(-1)?.args)
    .toEqual({
      id: 'clip-3',
      mode: 'default',
      plain: true,
    });
  for (let i = 0; i < 3; i++) await input.press('ArrowDown');
  await preview.getByRole('button', { name: 'Paste', exact: true }).click();
  await expect
    .poll(async () => (await calls(page, 'paste_clip')).at(-1)?.args)
    .toEqual({
      id: 'clip-3',
      mode: 'opposite',
      plain: false,
    });
});

for (const [autoPaste, alternate] of [
  [true, 'Paste rich text'],
  [false, 'Copy with formatting'],
] as const) {
  test(`plain-text default offers ${alternate} only for a clip with formatting`, async ({
    page,
  }) => {
    await page.evaluate((autoPaste) => {
      const w = window as any;
      w.autoPaste = autoPaste;
      w.__setPasteFormat('takePlain');
      w.emitTestEvent('settings-changed');
    }, autoPaste);
    const preview = page.locator('aside footer');
    const button = page.locator('#action-format');
    await expect(preview.getByRole('button', { name: alternate })).toHaveCount(0);
    const input = page.getByRole('combobox');
    await input.press('Control+k');
    await page.getByPlaceholder('Search actions').fill(alternate);
    await expect(page.locator('#menu-entries [role=status]')).toBeVisible();
    await expect(button).toHaveCount(0);
    await page.keyboard.press('Escape');
    for (let i = 0; i < 3; i++) await input.press('ArrowDown');
    await input.press('Control+k');
    await page.getByPlaceholder('Search actions').fill(alternate);
    await expect(button).toHaveAccessibleName(alternate);
    await button.click();
    await expect
      .poll(async () => (await calls(page, 'paste_clip')).at(-1)?.args)
      .toEqual({
        id: 'clip-3',
        mode: 'default',
        plain: false,
      });
  });
}

test('image-only selections enable merging and mixed selections skip images', async ({ page }) => {
  await page.evaluate(() => {
    (window as any).autoPaste = false;
    (window as any).emitTestEvent('settings-changed');
  });
  for (const id of [2, 9]) {
    const row = page.locator('#clip-item-clip-' + id);
    await row.hover();
    await row.getByRole('button', { name: 'Select / deselect' }).click();
  }
  const merge = page.locator('.qb-filter-bar').getByRole('button', { name: 'Merge and copy' });
  const stitch = page.locator('.qb-filter-bar').getByRole('button', { name: 'Stitch images' });
  await expect(stitch).toBeEnabled();
  await expect(page.locator('.quickbar-panel > footer')).toContainText('Stitch images');
  await expect(page.locator('.quickbar-panel > footer')).not.toContainText(/Merge|newline/);
  const textRow = page.locator('#clip-item-clip-3');
  await textRow.hover();
  await textRow.getByRole('button', { name: 'Select / deselect' }).click();
  await expect(page.locator('.quickbar-panel > footer')).toContainText('Merge skips 2 image(s)');
  await merge.click();
  await page.keyboard.press('Enter');
  await expect
    .poll(async () => (await calls(page, 'paste_clips')).at(-1)?.args)
    .toEqual({
      ids: ['clip-2', 'clip-9', 'clip-3'],
      mode: 'default',
    });
});

for (const key of ['Enter', 'Control+Enter']) {
  test('stitching keeps selection order and direction on ' + key, async ({ page }, testInfo) => {
    for (const id of [9, 2]) {
      const row = page.locator('#clip-item-clip-' + id);
      await row.hover();
      await row.getByRole('button', { name: 'Select / deselect' }).click();
    }
    const input = page.getByRole('combobox');
    await input.press('Control+k');
    await page.locator('#action-stitch').click();
    await expect(page.locator('aside figcaption')).toHaveText('80 × 80');
    await input.press('ArrowLeft');
    await expect(page.locator('aside header .qb-tabs [aria-pressed=true]')).toHaveText(
      'Horizontal'
    );
    await expect(page.locator('aside figcaption')).toHaveText('160 × 40');
    await page.screenshot({ path: testInfo.outputPath('stitch.png') });
    await input.press('Escape');
    await input.press('Enter');
    await expect(page.locator('aside header .qb-tabs [aria-pressed=true]')).toHaveText(
      'Horizontal'
    );
    await input.press(key);
    await expect
      .poll(async () => (await calls(page, 'use_image_result')).at(-1)?.args.mode)
      .toBe(key === 'Enter' ? 'default' : 'opposite');
    expect((await calls(page, 'prepare_image')).at(-1)?.args).toMatchObject({
      ids: ['clip-9', 'clip-2'],
      horizontal: true,
    });
    expect(await calls(page, 'paste_clips')).toEqual([]);
  });
}

test('screenshots cover compression budgets, fallback and white fill', async ({ page }, info) => {
  await page.evaluate(() => {
    localStorage.setItem('action-option-compress', '2');
    (window as any).transparentImage = true;
  });
  const input = page.getByRole('combobox');
  await input.press('ArrowDown');
  await input.press('ArrowDown');
  await input.press('Control+k');
  await page.locator('#action-compress').click();
  const result = page.locator('[data-result="compress"]');
  const small = result.getByRole('button', { name: '200 KB' });
  const medium = result.getByRole('button', { name: '500 KB' });
  await expect(result.getByRole('button', { name: '1 MB' })).toBeDisabled();
  await expect(medium).toHaveAttribute('aria-pressed', 'true');
  await expect(result.locator('figcaption')).toHaveText(
    'Original 750 KB → 499 KB · Transparent areas filled with white'
  );
  await page.screenshot({ path: info.outputPath('compress-options.png'), animations: 'disabled' });
  await small.click();
  await expect(result.locator('figcaption')).toContainText('199 KB');
  await expect(small).toHaveAttribute('aria-pressed', 'true');
  await expect(result.locator('.qb-tabs')).toHaveAttribute('data-sliding', '');
  await input.press('ArrowLeft');
  await expect(medium).toHaveAttribute('aria-pressed', 'true');
  await input.press('ArrowRight');
  await expect(small).toHaveAttribute('aria-pressed', 'true');
  await medium.click();
  await expect(result.locator('figcaption')).toContainText('499 KB');
  expect((await calls(page, 'prepare_image')).map((call) => call.args.targetKb)).toEqual([
    500, 200, 500, 200, 500,
  ]);
});

test('old compression results cannot replace or paste a new choice', async ({ page }, testInfo) => {
  await page.evaluate(() => {
    (window as any).deferImage = 200;
  });
  const input = page.getByRole('combobox');
  await input.press('ArrowDown');
  await input.press('ArrowDown');
  await input.press('Control+k');
  await page.locator('#action-compress').click();
  await page.waitForFunction(() => !!(window as any).finishImage);
  await input.press('Enter');
  await input.press('ArrowRight');
  await expect(page.locator('aside figcaption')).toHaveText(
    'Original 750 KB · 80 × 40 → 499 KB · 40 × 20'
  );
  await page.evaluate(() => (window as any).finishImage());
  await expect.poll(async () => (await calls(page, 'discard_image'))[0]?.args.token).toBe(1);
  expect(await calls(page, 'use_image_result')).toEqual([]);
  await expect(page.locator('aside figcaption')).toContainText('499 KB');
  await input.press('Escape');
  await page.setViewportSize({ width: 510, height: 450 });
  await input.press('Control+k');
  await page.getByPlaceholder('Search actions').fill('compress');
  await page.locator('#action-compress').click();
  await expect(page.locator('aside img')).toBeVisible();
  await expect(page.getByRole('button', { name: '500 KB' })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await page.screenshot({ path: testInfo.outputPath('compress-narrow.png') });
  await input.press('Enter');
  await expect
    .poll(async () => (await calls(page, 'use_image_result'))[0]?.args)
    .toMatchObject({
      token: 3,
      mode: 'default',
      name: expect.stringMatching(/^Screenshot .*\.jpg$/),
    });
});

test('saving preserves the history search on cancel and error and copying uses the same filename', async ({
  page,
}) => {
  const input = page.getByRole('combobox');
  await input.press('Control+k');
  await page.locator('#action-saveFile').click();
  await expect.poll(async () => (await calls(page, 'save_clip_file')).length).toBe(1);
  await expect(input).toHaveValue('');
  await expect(input).toBeFocused();
  await page.evaluate(() => {
    (window as any).saveFails = true;
  });
  await input.press('Control+k');
  await page.locator('#action-saveFile').click();
  await expect(page.getByText(/Could not save the file/)).toBeVisible();
  const filename = (await calls(page, 'save_clip_file'))[0].args.name;
  expect(filename).toMatch(/^Text .*\.txt$/);
  await input.press('Control+k');
  await page.locator('#action-copyFile').click();
  await expect
    .poll(async () => (await calls(page, 'use_clip_file'))[0]?.args)
    .toEqual({ id: 'clip-0', mode: 'opposite', name: filename });
});

test('normal images auto-load original preview while huge images require manual expand', async ({
  page,
}) => {
  await page.getByRole('combobox').focus();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await expect
    .poll(async () => (await calls(page, 'get_clip')).some((call) => call.args.id === 'clip-2'))
    .toBe(true);
});

test('multi-selection is distinct from keyboard focus and exposes image skipping', async ({
  page,
}) => {
  await page.getByRole('combobox').focus();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await page
    .locator('#clip-item-clip-0 [role=gridcell]')
    .first()
    .getByRole('button')
    .click({ modifiers: ['ControlOrMeta'] });
  await expect(page.locator('#clip-item-clip-2')).toHaveAttribute('aria-selected', 'false');
  await page
    .locator('#clip-item-clip-2')
    .getByRole('button', { name: 'Select / deselect' })
    .click();
  await expect(page.locator('.quickbar-panel > footer')).toContainText('Merge skips 1 image(s)');
  await page
    .locator('#clip-item-clip-1')
    .getByRole('button', { name: 'Select / deselect' })
    .click();
  await expect(page.locator('#clip-item-clip-0 .clip-check')).toHaveText('1');
  await expect(page.locator('#clip-item-clip-2 .clip-check')).toHaveText('2');
  await expect(page.locator('#clip-item-clip-1 .clip-check')).toHaveText('3');
});

test('multi-selection works from the keyboard and Enter pastes it after mouse toggles', async ({
  page,
}) => {
  const pasted = async () => (await calls(page, 'paste_clips')).map((c) => c.args.ids);
  await page.getByRole('combobox').focus();
  await page.keyboard.press('Shift+ArrowDown');
  await expect(page.locator('.quickbar-panel > footer')).toContainText('2 selected');
  await page.keyboard.press('Enter');
  await expect(page.locator('[data-result=merge]')).toBeVisible();
  await page.keyboard.press('Enter');
  await expect.poll(pasted).toEqual([['clip-0', 'clip-1']]);

  await page.keyboard.press('Escape');
  for (const id of ['clip-3', 'clip-4']) {
    const row = page.locator(`#clip-item-${id}`);
    await row.hover();
    await row.getByRole('button', { name: 'Select / deselect' }).click();
  }
  await expect(page.getByRole('combobox')).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.locator('[data-result=merge]')).toBeVisible();
  await page.keyboard.press('Enter');
  await expect.poll(pasted).toEqual([
    ['clip-0', 'clip-1'],
    ['clip-3', 'clip-4'],
  ]);
});

test('shift-click selects a range and Enter uses a single checked row', async ({ page }) => {
  const footer = page.locator('.quickbar-panel > footer');
  const body = (id: string) =>
    page.locator(`#clip-item-${id} [role=gridcell]`).nth(1).getByRole('button');
  await body('clip-1').click({ modifiers: ['Shift'] });
  await expect(footer).toContainText('1 selected');
  await body('clip-3').click({ modifiers: ['Shift'] });
  await expect(footer).toContainText('3 selected');
  await page.keyboard.press('Escape');
  await body('clip-3').click({ modifiers: ['ControlOrMeta'] });
  await page.locator('#clip-item-clip-5').hover();
  await expect(page.locator('#clip-item-clip-5')).toHaveAttribute('data-active', 'true');
  await page.keyboard.press('Enter');
  const used = await calls(page, 'paste_clip', 'paste_clips');
  expect(used.map((c) => c.args.id ?? c.args.ids)).toEqual(['clip-3']);
});

test('opening a link requests the stored record by id, including a partial preview', async ({
  page,
}) => {
  await page.evaluate(async () => {
    const path = '/src/lib/stores/clipboard.svelte.ts';
    const { clipboardStore: store } = await import(path);
    store.recentItems = [
      {
        ...store.recentItems[0],
        id: 'partial',
        content: btoa('https://example.org/short'),
        contentBytes: 300000,
        isLink: true,
      },
    ];
  });
  await page.getByRole('combobox').press('Control+k');
  await page.locator('#action-open').click();
  expect(await calls(page, 'open_url', 'open_clip_url')).toEqual([
    { cmd: 'open_clip_url', args: { id: 'partial' } },
  ]);
});

test('search editing never deletes a matching clip', async ({ page }) => {
  const input = page.getByRole('combobox');
  for (const shortcut of ['Meta+Backspace', 'Control+Backspace', 'Control+Delete']) {
    await input.fill('needle');
    await expect(input).toHaveAttribute('aria-activedescendant', 'clip-item-needle');
    await input.press(shortcut);
    expect(await calls(page, 'delete_clip', 'batch_delete_clips')).toEqual([]);
  }
});

test('switching panels searches within favorites before truncating results', async ({ page }) => {
  await page.evaluate(async () => {
    await (window as any).__TAURI_INTERNALS__.invoke('toggle_pin', {
      id: 'clip-1000',
      isPinned: true,
    });
  });
  await page.getByRole('combobox').fill('many');
  await expect(page.getByText('Showing the first 1000 results. Refine your search.')).toBeVisible();
  await page
    .getByRole('button', { name: /Favorites/ })
    .first()
    .click();
  await expect(page.locator('#clip-item-clip-1000')).toBeVisible();
  await expect(page.getByText('Showing the first 1000 results. Refine your search.')).toHaveCount(
    0
  );
});

test('deletion during page load permits a new page request', async ({ page }) => {
  const result = await page.evaluate(async () => {
    const path = '/src/lib/stores/clipboard.svelte.ts';
    const { clipboardStore: store } = await import(path);
    const fetch = store.loadMoreRecent();
    await store.deleteItem('clip-3');
    await fetch;
    await store.loadMoreRecent();
    return [store.isLoadingMore, store.recentItems.length];
  });
  expect(result).toEqual([false, 199]);
});

test('one-time edits keep the original and sequence paste uses selection order', async ({
  page,
}) => {
  const aside = page.locator('aside');
  await aside.getByRole('button', { name: 'Edit content', exact: true }).click();
  await aside.locator('textarea').fill('temporary draft');
  await aside.getByRole('button', { name: 'Paste once' }).click();
  await expect(aside.locator('textarea')).toHaveCount(0);
  expect(await calls(page, 'use_draft', 'update_clip_content')).toEqual([
    { cmd: 'use_draft', args: { text: 'temporary draft', mode: 'default' } },
  ]);
  await expect(aside.locator('pre')).toContainText('Keep common actions');
  const input = page.getByRole('combobox');
  await input.focus();
  await input.press('Shift+ArrowDown');
  await page.getByRole('button', { name: /Paste in order/ }).click();
  expect((await calls(page, 'start_paste_sequence'))[0].args.ids).toEqual(['clip-0', 'clip-1']);
});

test('deleting the cursor row keeps the cursor in place', async ({ page }) => {
  await page.getByRole('combobox').focus();
  for (let i = 0; i < 3; i++) await page.keyboard.press('ArrowDown');
  await expect(page.locator('#clip-item-clip-3')).toHaveAttribute('data-active', 'true');
  await page.keyboard.press('ControlOrMeta+Backspace');
  await expect(page.locator('#clip-item-clip-3')).toHaveCount(0);
  await expect(page.locator('#clip-item-clip-4')).toHaveAttribute('data-active', 'true');
  await page.getByRole('button', { name: 'Undo', exact: true }).click();
  await expect
    .poll(async () => (await calls(page, 'undo_delete_clip')).at(-1)?.args)
    .toEqual({ id: 'clip-3' });
  await expect(page.locator('#clip-item-clip-3')).toBeVisible();
});

test('limited text preview explains that copy still uses complete content', async ({ page }) => {
  await page.getByRole('combobox').fill('large');
  const expand = page.getByRole('button', { name: 'Expand preview' });
  await expect(expand).toBeVisible();
  await expand.click();
  await expect(
    page.getByText('Preview limited to 1 MiB. Copy and paste use the full content.')
  ).toBeVisible();
  await expect(expand).toHaveCount(0);
  await expect(page.locator('pre')).toHaveText('Detail for large');
  await expect(
    page.locator('aside').getByRole('button', { name: 'Edit content', exact: true })
  ).toBeDisabled();
});

test('row mouse actions show immediate pin badge, pinned count, and keep row height on edit', async ({
  page,
}) => {
  const row = page.locator('#clip-item-clip-1');
  await page.keyboard.press('Control+Shift+i');
  await row.hover();
  await row.getByRole('button', { name: 'Favorite', exact: true }).click();
  await expect(row.getByRole('button', { name: 'Unfavorite', exact: true })).toBeVisible();
  await expect(row.getByRole('button', { name: 'Unfavorite' })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await expect(page.locator('[data-pinned-count]')).toHaveText('1');
  await editRowLabel(page, row);
  const input = row.getByRole('textbox', { name: 'Edit label' });
  await input.fill('Mouse label');
  expect((await row.boundingBox())?.height).toBe(60);
  await page.locator('#clip-item-clip-3').hover();
  await input.press('Enter');
  await expect(row).toContainText('Mouse label');
  await row.hover();
  await row.getByRole('button', { name: 'Item actions' }).click();
  await page.getByRole('menuitem', { name: /^Delete/ }).click();
  await expect(row).toHaveCount(0);
  const recorded = await page.evaluate(() => (window as any).calls);
  expect(recorded.find((call: any) => call.cmd === 'set_clip_label').args).toEqual({
    id: 'clip-1',
    label: 'Mouse label',
  });
  expect(recorded.find((call: any) => call.cmd === 'delete_clip').args).toEqual({ id: 'clip-1' });
  expect(
    recorded.filter((call: any) => call.cmd === 'paste_clip' || call.cmd === 'paste_clips')
  ).toEqual([]);
});

test('category filters, creating pinned snippets, and editing preview content work end-to-end', async ({
  page,
}) => {
  await page.getByRole('button', { name: 'Links', exact: true }).click();
  await expect(page.getByRole('row')).toHaveCount(1);
  await expect(page.locator('#clip-item-clip-1')).toBeVisible();
  await page.getByRole('button', { name: 'All', exact: true }).click();

  await page.getByRole('button', { name: /^Favorites/ }).click();
  const create = page.getByRole('button', { name: 'New', exact: true });
  await expect(create).toHaveCount(1);
  await create.click();
  await expect(page.getByText('No favorites yet')).toHaveCount(0);
  await page.getByPlaceholder('Label (optional)').fill('Standup');
  await page.getByPlaceholder('Type reusable text, snippet, or prompt...').fill('Daily update');
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(page.locator('#clip-item-created-pinned')).toContainText('Standup');

  await page.locator('aside').getByRole('button', { name: 'Edit content', exact: true }).click();
  await page.locator('aside textarea').fill('Updated daily note');
  await page.locator('#clip-item-created-pinned').hover();
  await page.evaluate(() => {
    (window as any).emitTestEvent('quickbar-hidden');
    (window as any).emitTestEvent('quickbar-opened', { panel: 'pinned' });
  });
  await expect(page.locator('aside textarea')).toHaveValue('Updated daily note');
  await page.locator('aside').getByRole('button', { name: 'Save', exact: true }).click();
  await expect(page.locator('aside pre')).toHaveText('Updated daily note');
});

test('Escape cancels row editing without closing QuickBar or saving', async ({ page }) => {
  const row = page.locator('#clip-item-clip-0');
  await row.hover();
  await editRowLabel(page, row);
  await row.getByRole('textbox').fill('discard this');
  await row.getByRole('textbox').press('Escape');
  await expect(row.getByRole('textbox')).toHaveCount(0);
  await expect(page.getByRole('combobox')).toBeVisible();
  expect(await calls(page, 'hide_quickbar', 'set_clip_label', 'paste_clip')).toEqual([]);
});

test('row content preserves full width before and during hover', async ({ page }) => {
  const row = page.locator('#clip-item-clip-1');
  const content = row.locator('[role=gridcell]').nth(1);
  const rowBox = (await row.boundingBox())!;
  const before = (await content.boundingBox())!;
  expect(before.width).toBeGreaterThan(rowBox.width - 70);
  await row.hover();
  const after = (await content.boundingBox())!;
  expect(after.width).toBe(before.width);
  await expect(row.locator('.row-actions')).toHaveCount(0);
});

test('file rows show basenames with +N badge and Windows paths split correctly', async ({
  page,
}) => {
  const multi = page.locator('#clip-item-clip-7');
  await expect(multi).toContainText('report.pdf');
  await expect(multi).toContainText('budget.xlsx');
  await expect(multi.getByText('+1')).toBeVisible();
  await expect(multi).not.toContainText('/tmp/');
  expect(await multi.locator('.row-meta > span.truncate').textContent()).not.toMatch(/\s{2}/);

  const windows = page.locator('#clip-item-clip-8');
  await expect(windows).toContainText('report.docx');
  await expect(windows).toContainText('C:\\Users\\me');
});

test('duplicate file preview paths render both entries and keep the total count', async ({
  page,
}) => {
  await page.evaluate(() => {
    (window as any).emitTestEvent('clipboard-changed', {
      id: 'duplicate-files',
      contentType: 'files',
      content: btoa(JSON.stringify(['/qa/report.pdf', '/qa/report.pdf'])),
      timestamp: Date.now() / 1000,
      isPinned: false,
      pinOrder: null,
      label: null,
      sourceApp: 'Editor',
      hasHtml: false,
      contentBytes: 60,
      fileCount: 3,
      isLink: false,
    });
  });
  const row = page.locator('#clip-item-duplicate-files');
  const filenames = row.getByText('report.pdf', { exact: true });
  await expect(filenames).toHaveCount(2);
  await expect(row.getByText('+1', { exact: true })).toBeVisible();
  await filenames.first().click();
  await expect
    .poll(() => calls(page, 'paste_clip'))
    .toEqual([
      { cmd: 'paste_clip', args: { id: 'duplicate-files', mode: 'default', plain: false } },
    ]);
});

test('screenshots cover normalized multi-word hits across the text preview', async ({
  page,
}, info) => {
  await page.getByRole('combobox').fill('abc "设计"');
  await expect(page.locator('#clip-item-mixed-search mark')).toHaveText(['ＡＢＣ', '设计']);
  const marks = page.locator('aside pre mark');
  await expect(marks).toHaveText(['ＡＢＣ', '设计', 'ABC']);
  await expect(marks.first()).toBeInViewport();
  await page.screenshot({ path: info.outputPath('quickbar-search-preview.png') });
});

test('wheel scrolling stays inside the list and preview without moving QuickBar', async ({
  page,
}) => {
  await expectFixedWindow(page);
  const panel = page.locator('div.quickbar-panel');
  await expectInternalScroll(panel, page.locator('#clipboard-results'));
  await page.getByRole('combobox').fill('needle');
  await expect(page.locator('aside pre')).toContainText('needle at the end');
  await expectInternalScroll(panel, page.locator('aside [aria-busy]'));
});

test('preview scrolls to a late match and previews joined lines before pasting', async ({
  page,
}) => {
  await page.getByRole('combobox').fill('needle');
  const preview = page.locator('aside');
  const body = preview.locator('[aria-busy]');
  await expect(preview.locator('pre')).toContainText('needle at the end');
  await expect(preview.locator('mark')).toHaveText('needle');
  await expect.poll(() => body.evaluate((el) => el.scrollTop)).toBeGreaterThan(100);
  await expect(preview.locator('mark')).toBeInViewport();
  const join = preview.getByRole('button', { name: 'Join wrapped lines' });
  await expect(preview.locator('footer button')).toHaveCount(3);
  await expect(
    preview.locator('footer').getByRole('button', { name: 'Copy', exact: true })
  ).toHaveCount(1);
  await join.click();
  const joined = 'A wrapped line '.repeat(120) + 'needle at the end';
  await expect(preview.locator('pre').first()).toHaveText(joined);
  await expect(preview.locator('pre').last()).toContainText('A wrapped line\nA wrapped line', {
    useInnerText: false,
  });
  await page.keyboard.press('Escape');
  await expect(join).toBeVisible();
  expect(await calls(page, 'use_draft')).toEqual([]);
  await join.click();
  await page.keyboard.press('Enter');
  await expect
    .poll(() => calls(page, 'use_draft'))
    .toEqual([{ cmd: 'use_draft', args: { text: joined, mode: 'default' } }]);
});

test('source and category filters combine and each file copies its own path', async ({ page }) => {
  await page.getByRole('button', { name: 'Show clips from Editor', exact: true }).click();
  const clear = page.getByRole('button', { name: 'Clear source filter (Editor)' });
  await expect(clear).toBeVisible();
  await page.getByRole('button', { name: 'Links', exact: true }).click();
  await expect(page.getByRole('row')).toHaveCount(0);
  await page.getByRole('button', { name: 'Files', exact: true }).click();
  await page
    .locator('aside li')
    .filter({ hasText: 'budget.xlsx' })
    .getByRole('button', { name: 'Copy path' })
    .click();
  await expect
    .poll(() => calls(page, 'copy_plain_text'))
    .toEqual([{ cmd: 'copy_plain_text', args: { text: '/tmp/budget.xlsx' } }]);
  await clear.click();
  await expect(clear).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Files', exact: true })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
});

test('metadata starts with the source app icon and name', async ({ page }) => {
  const meta = page.locator('#clip-item-clip-0 .row-meta');
  await expect(meta.locator('img')).toHaveAttribute('src', /^data:image\/png;base64,/);
  await expect(meta.locator('span.truncate')).toHaveText(/^Editor\u00a0·\u00a0/);
  await expect(page.locator('#clip-item-clip-1 .row-meta img')).toHaveCount(0);
});

test('labeled rows keep a one-line preview next to the label', async ({ page }) => {
  const labeled = page.locator('#clip-item-clip-6');
  await expect(labeled).toContainText('Build gate');
  await expect(labeled).toContainText('bun run check');
});

for (const [dwell, expected] of [
  [120, 'clip-1'],
  [160, 'clip-3'],
] as const) {
  test(`diagonal pointer travel into the preview with a ${dwell} ms stop`, async ({ page }) => {
    const start = page.locator('#clip-item-clip-1 .clip-hit');
    await page.locator('#clip-item-clip-0 .clip-hit').hover();
    await start.hover();
    const active = page.locator('[data-active=true]');
    await expect(active).toHaveId('clip-item-clip-1');
    const from = await start.boundingBox();
    const to = await page.locator('aside footer button').last().boundingBox();
    if (!from || !to) throw new Error('Missing clip or paste button');
    const x = from.x + from.width / 2;
    const y = from.y + from.height / 2;
    const endX = to.x + to.width / 2;
    const endY = to.y + to.height / 2;
    const now = Date.now();
    await page.clock.install({ time: now });
    await page.clock.pauseAt(now + 1000);
    await page.mouse.move(x + (endX - x) / 3, y + (endY - y) / 3, { steps: 9 });
    await expect(page.locator('.clip-row:hover')).toHaveId('clip-item-clip-3');
    await page.clock.runFor(dwell);
    await expect(active).toHaveId(`clip-item-${expected}`);
    await page.mouse.move(endX, endY, { steps: 17 });
    await page.clock.runFor(200);
    await expect(active).toHaveId(`clip-item-${expected}`);
    await page.mouse.down();
    await page.mouse.up();
    await expect.poll(async () => (await calls(page, 'paste_clip'))[0]?.args.id).toBe(expected);
  });
}

test('multi-select body toggles and preview submits the entire selection', async ({ page }) => {
  await page.locator('#clip-item-clip-1 .clip-glyph').click();
  await page.locator('#clip-item-clip-2 .clip-hit').click();
  await page.locator('#clip-item-clip-3 .clip-hit').click();
  await expect(page.locator('aside footer button')).toHaveCount(1);
  await expect(page.locator('aside footer')).toContainText('Merge paste · 2');
  await page.locator('aside footer button').click();
  await page.keyboard.press('Enter');
  expect((await calls(page, 'paste_clip', 'paste_clips')).map((c) => c.args.ids)).toEqual([
    ['clip-1', 'clip-2', 'clip-3'],
  ]);
});

test('pending search blocks stale preview actions and clearing it discards hidden selections', async ({
  page,
}) => {
  await page.evaluate(() => {
    const w = window as any;
    const invoke = w.__TAURI_INTERNALS__.invoke;
    w.__TAURI_INTERNALS__.invoke = async (cmd: string, args: any) => {
      if (cmd === 'search_clips') await new Promise<void>((resolve) => (w.release = resolve));
      return invoke(cmd, args);
    };
  });
  const input = page.getByRole('combobox');
  await input.fill('many');
  await page.waitForFunction(() => !!(window as any).release);
  await expect(page.locator('aside footer button').last()).toBeDisabled();
  await expect(page.locator('aside').getByRole('button', { name: 'Delete' })).toBeDisabled();
  await page.evaluate(() => (window as any).release());
  const grid = page.getByRole('grid');
  await expect(grid).toHaveAttribute('aria-rowcount', '1000');
  await grid.evaluate((el) => (el.scrollTop = 601 * 60));
  await page.locator('#clip-item-clip-602 .clip-glyph').click();
  const lastGlyph = page.locator('#clip-item-clip-603 .clip-glyph');
  await lastGlyph.click();
  const point = await lastGlyph.boundingBox();
  if (!point) throw new Error('Missing selection button');
  await input.fill('');
  await expect(page.locator('.qb-filter-bar')).not.toContainText('selected');
  await expect(page.locator('#clip-item-clip-0')).toBeVisible();
  await page.mouse.move(point.x + point.width / 2, point.y + point.height / 2);
  await input.press('Enter');
  expect(
    (await calls(page, 'paste_clip', 'paste_clips', 'delete_clip')).map((c) => c.args.id)
  ).toEqual(['clip-0']);
});

test('label draft survives virtualization until cancelled', async ({ page }) => {
  const row = page.locator('#clip-item-clip-0');
  await row.hover();
  await editRowLabel(page, row);
  await row.getByRole('textbox').fill('Draft');
  const grid = page.getByRole('grid');
  await grid.evaluate((el) => (el.scrollTop = 2500));
  await expect(row).toHaveCount(0);
  await grid.evaluate((el) => (el.scrollTop = 0));
  await expect(row.getByRole('textbox')).toHaveValue('Draft');
  await row.getByRole('textbox').press('Escape');
  await expect(page.getByRole('combobox')).toBeFocused();
  expect(await calls(page, 'set_clip_label')).toEqual([]);
});

test('context menu opens the selected link in a narrow preview and restores the list', async ({
  page,
}) => {
  await page.setViewportSize({ width: 560, height: 480 });
  await page.locator('#clip-item-clip-1 .clip-hit').click({ button: 'right' });
  const menu = page.getByRole('menu');
  await expect(menu.getByRole('menuitem', { name: 'Open link' })).toBeVisible();
  await page.locator('#action-qr').click();
  await expect(page.locator('aside svg[role=img]')).toBeVisible();
  await page.locator('aside').getByRole('button', { name: 'Back to list' }).click();
  await expect(page.locator('aside')).toHaveCount(0);
  await expect(page.locator('[data-active=true]')).toHaveId('clip-item-clip-1');
  await page.keyboard.press('Shift+F10');
  await expect(menu).toBeVisible();
  await page.keyboard.press('End');
  await expect(menu).toHaveAttribute('aria-activedescendant', 'action-delete');
  await page.keyboard.press('Escape');
  await expect(page.getByRole('combobox')).toBeFocused();
  expect(await calls(page, 'paste_clip', 'hide_quickbar')).toEqual([]);
});

test('release highlights can be dismissed and restart supersedes the available badge', async ({
  page,
}) => {
  await page.evaluate(() => localStorage.setItem('last-run-version', '2.9.0'));
  await page.reload();
  const news = page.getByRole('button', { name: 'What’s new' });
  await news.click();
  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText('transform text');
  await expect(dialog).not.toContainText('ClipLeaf 2.9.0');
  await expect(dialog).not.toContainText('Set retention period');
  await page.keyboard.press('Escape');
  await expect(news).toHaveCount(0);
  await page.reload();
  await expect(page.getByRole('grid')).toBeVisible();
  await expect(news).toHaveCount(0);
  await page.evaluate(() =>
    (window as any).emitTestEvent('update-status', { latestVersion: '3.0.0', readyToRestart: true })
  );
  await page.getByRole('button', { name: 'Restart to finish update' }).click();
  expect((await calls(page, 'open_settings_window'))[0].args.tab).toBe('about');
});

test('upgrades show completed 3.0 features without phone transfer', async ({ page }) => {
  await page.evaluate(() => localStorage.setItem('last-run-version', '2.8.0'));
  await page.reload();
  await page.getByRole('button', { name: 'What’s new' }).click();
  const dialog = page.getByRole('dialog');
  for (const text of ['ClipLeaf 3.0', 'Drag out', 'Computer sync', 'Split paste', 'Templates'])
    await expect(dialog).toContainText(text);
  const linux = await page.evaluate(() => /linux/i.test(navigator.userAgent));
  for (const title of ['Text in images', 'Keep open']) {
    await expect(dialog.getByText(title, { exact: true })).toHaveCount(linux ? 0 : 1);
  }
  await expect(dialog).not.toContainText(/phone|ClipLeaf 2\./i);
});

test('tips count only sustained views and stop after three views', async ({ page }) => {
  const now = Date.now();
  await page.clock.install({ time: now });
  await page.clock.pauseAt(now + 1000);
  const show = async () => {
    await page.evaluate(() => (window as any).emitTestEvent('quickbar-opened'));
    await page.getByRole('combobox').press('Shift+ArrowDown');
    await page.clock.runFor(750);
  };
  const hide = () => page.evaluate(() => (window as any).emitTestEvent('quickbar-hidden'));
  const tip = page.locator('.qb-footer').getByRole('button', { name: 'Got it' });
  await hide();
  await show();
  await expect(tip).toBeVisible();
  await hide();
  await page.clock.runFor(2500);
  expect(await page.evaluate(() => localStorage.getItem('learned-sequence'))).toBeNull();
  for (let i = 0; i < 3; i++) {
    await show();
    await expect(tip).toBeVisible();
    await page.clock.runFor(2200);
    await hide();
  }
  await show();
  await expect(tip).toHaveCount(0);
});

test('recording can resume in place and preview privacy follows the shortcut', async ({ page }) => {
  const before = await calls(page, 'get_settings');
  await page.keyboard.press('Control+Shift+P');
  await page.getByRole('button', { name: 'Resume recording' }).click();
  await expect(page.getByText('Recording paused')).toHaveCount(0);
  expect((await calls(page, 'set_capture_paused')).map((c) => c.args.paused)).toEqual([
    true,
    false,
  ]);
  expect(await calls(page, 'get_settings')).toHaveLength(before.length + 2);
  await page.keyboard.press('Control+Shift+I');
  await expect(page.locator('aside')).toHaveCount(0);
  await page.keyboard.press('Control+Shift+I');
  await expect(page.locator('aside')).toBeVisible();
});

test('unavailable files cannot be pasted but their individual paths remain copyable', async ({
  page,
}) => {
  await page.evaluate(() => {
    (window as any).missingFiles = [0];
  });
  await page.getByRole('button', { name: 'Files', exact: true }).click();
  const preview = page.locator('aside');
  await expect(preview.getByText('File unavailable')).toBeVisible();
  await expect(preview.locator('footer button').last()).toBeDisabled();
  await page.getByRole('combobox').press('Enter');
  expect(await calls(page, 'paste_clip')).toEqual([]);
  await preview.getByRole('button', { name: 'Copy path' }).first().click();
  expect((await calls(page, 'copy_plain_text'))[0].args.text).toMatch(/report\.pdf$/);
});

test('filter waits for Enter, and Escape clears a filter with a single history load', async ({
  page,
}) => {
  await page.evaluate(() => {
    const w = window as any;
    const invoke = w.__TAURI_INTERNALS__.invoke;
    w.__TAURI_INTERNALS__.invoke = async (cmd: string, args: any) => {
      if (cmd === 'get_recent_clips' && args?.filter === 'files')
        await new Promise<void>((resolve) => (w.release = resolve));
      return invoke(cmd, args);
    };
  });
  await page.getByRole('button', { name: 'Files', exact: true }).click();
  await page.waitForFunction(() => !!(window as any).release);
  await page.getByRole('combobox').press('Enter');
  expect(await calls(page, 'paste_clip')).toHaveLength(0);
  await page.evaluate(() => (window as any).release());
  await expect.poll(async () => (await calls(page, 'paste_clip'))[0]?.args.id).toBe('clip-4');
  await page.evaluate(() => (window as any).emitTestEvent('quickbar-opened'));
  await page.getByRole('button', { name: 'Links', exact: true }).click();
  await expect(page.getByRole('row')).toHaveCount(1);
  const before = await calls(page, 'get_recent_clips', 'get_pinned_clips');
  await page.keyboard.press('Escape');
  await expect(page.locator('#clip-item-clip-0')).toBeVisible();
  expect(await calls(page, 'get_recent_clips', 'get_pinned_clips')).toHaveLength(before.length + 2);
});

test('clearing a search waits for history under the current filter before pasting', async ({
  page,
}) => {
  const input = page.getByRole('combobox');
  await page.getByRole('button', { name: 'Links', exact: true }).click();
  await expect(page.getByRole('row')).toHaveCount(1);
  await input.fill('many');
  await expect.poll(async () => (await calls(page, 'search_clips')).length).toBe(1);
  await page.getByRole('button', { name: 'All', exact: true }).click();
  await expect(page.locator('#clip-item-clip-0')).toBeVisible();
  await page.evaluate(() => {
    const w = window as any;
    const invoke = w.__TAURI_INTERNALS__.invoke;
    w.__TAURI_INTERNALS__.invoke = async (cmd: string, args: any) => {
      if (cmd === 'get_recent_clips') await new Promise<void>((resolve) => (w.release = resolve));
      return invoke(cmd, args);
    };
  });
  await input.fill('');
  await page.waitForFunction(() => !!(window as any).release);
  await input.press('Enter');
  expect(await calls(page, 'paste_clip')).toHaveLength(0);
  await page.evaluate(() => (window as any).release());
  await expect
    .poll(async () => (await calls(page, 'paste_clip')).map((c) => c.args.id))
    .toEqual(['clip-0']);
});

async function openFavorites(page: Page, ids = ['clip-1', 'clip-2', 'clip-3']) {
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
}

async function dragFavorite(page: Page, source: number, destination: number) {
  const row = page.locator('#clip-item-clip-' + source);
  const box = (await page.locator('#clip-item-clip-' + destination).boundingBox())!;
  const { x } = await pressCenter(page, row.locator('.clip-hit'));
  await page.mouse.move(x, box.y + box.height / 2, { steps: 5 });
  await expect(row).toHaveClass(/reordering/);
  await expect(row).toHaveAttribute('aria-selected', 'true');
}

test('hiding QuickBar cancels a reorder without animation frames', async ({ page }) => {
  await openFavorites(page);
  await dragFavorite(page, 1, 3);
  await hideWithoutAnimation(page);
  await page.mouse.up();
  await expectListOnReopen(page);
  expect(await calls(page, 'move_pinned')).toHaveLength(0);
});

for (const method of ['keyboard', 'drag']) {
  test('tied favorites keep backend order after ' + method + ' and reload', async ({ page }) => {
    await page.evaluate(() => (window as any).tieFavorites());
    await openFavorites(page, ['clip-1', 'clip-2']);
    const rows = page.getByRole('row');
    await expect(rows.first()).toHaveId('clip-item-clip-1');
    if (method === 'keyboard') {
      await rows.last().hover();
      await expect(rows.last()).toHaveAttribute('aria-selected', 'true');
      await page.keyboard.press('Meta+Shift+ArrowUp');
    } else {
      await dragFavorite(page, 2, 1);
      await page.mouse.up();
    }
    await expect(rows.first()).toHaveId('clip-item-clip-2');
    await page.evaluate(async () => {
      const path = '/src/lib/stores/clipboard.svelte.ts';
      const { clipboardStore } = await import(path);
      await clipboardStore.loadHistory();
    });
    await expect(rows.first()).toHaveId('clip-item-clip-2');
  });
}

test('favorites move to first and last without pasting and screenshots cover dragging', async ({
  page,
}, info) => {
  await openFavorites(page);
  const rows = page.getByRole('row');
  await dragFavorite(page, 3, 1);
  await page.screenshot({
    animations: 'disabled',
    path: info.outputPath('quickbar-favorites-drag.png'),
  });
  await page.mouse.up();
  await expect(rows.first()).toHaveId('clip-item-clip-3');
  await expect(rows.first()).toHaveAttribute('aria-selected', 'true');
  await expect(rows.first().locator('[data-pin-badge]')).toBeVisible();
  await page.evaluate(() =>
    window.dispatchEvent(new StorageEvent('storage', { key: 'theme', newValue: 'dark' }))
  );
  await expect(page.locator('html')).toHaveClass(/dark/);
  await dragFavorite(page, 3, 2);
  const dragged = page.locator('.clip-row.reordering');
  await expect(dragged).toHaveCSS('border-top-width', '0px');
  await expect(dragged).not.toHaveCSS('box-shadow', 'none');
  await expect(dragged.locator('.clip-hit')).toHaveCSS('outline-style', 'none');
  await page.screenshot({
    animations: 'disabled',
    path: info.outputPath('quickbar-favorites-drag-dark.png'),
  });
  await page.mouse.up();
  await expect(rows.last()).toHaveId('clip-item-clip-3');
  await expect(rows.last()).toHaveAttribute('aria-selected', 'true');
  expect(await calls(page, 'move_pinned')).toEqual([
    { cmd: 'move_pinned', args: { id: 'clip-3', after: null } },
    { cmd: 'move_pinned', args: { id: 'clip-3', after: 'clip-2' } },
  ]);
  expect(await calls(page, 'paste_clip', 'drag_clips')).toEqual([]);
  await page.keyboard.press('Control+Shift+i');
  await expect(rows.last().locator('.row-actions')).toBeVisible();
  await expect(rows.last().getByRole('button', { name: /^(Unf|F)avorite$/ })).toHaveCount(0);
});

test('Escape cancels favorite dragging and a rejected move restores the order', async ({
  page,
}) => {
  await openFavorites(page);
  await dragFavorite(page, 1, 3);
  await page.keyboard.press('Escape');
  await page.mouse.up();
  await expect(page.locator('.reordering')).toHaveCount(0);
  await expect(page.getByRole('row').first()).toHaveId('clip-item-clip-1');
  expect(await calls(page, 'move_pinned', 'hide_quickbar', 'paste_clip')).toEqual([]);
  await page.evaluate(() => ((window as any).failMove = true));
  await dragFavorite(page, 1, 2);
  await page.mouse.up();
  await expect(page.getByText('Operation failed')).toBeVisible();
  await expect(page.getByRole('row').first()).toHaveId('clip-item-clip-1');
});

test('dragging near the bottom scrolls past virtual rows and leaving the window starts a file drag', async ({
  page,
}) => {
  await openFavorites(
    page,
    Array.from({ length: 40 }, (_, i) => 'clip-' + i)
  );
  const list = page.locator('#clipboard-results');
  const bounds = (await list.boundingBox())!;
  const { x } = await pressCenter(page, page.locator('#clip-item-clip-0 .clip-hit'));
  await page.mouse.move(x, bounds.y + bounds.height - 2, { steps: 4 });
  await expect.poll(() => list.evaluate((node) => node.scrollTop)).toBeGreaterThan(600);
  await expect(page.locator('#clip-item-clip-0.reordering')).toBeInViewport();
  await page.mouse.move(-10, bounds.y + 20);
  await expect.poll(async () => (await calls(page, 'drag_clips'))[0]?.args.sourceId).toBe('clip-0');
  await page.mouse.up();
  expect(await calls(page, 'move_pinned', 'paste_clip')).toEqual([]);
});

test('filtered favorites drag out and only unfiltered favorites support keyboard reordering', async ({
  page,
}) => {
  await openFavorites(page);
  await page.getByRole('button', { name: 'Text', exact: true }).click();
  await expect(page.getByRole('row')).toHaveCount(2);
  const row = page.locator('#clip-item-clip-3');
  const { x, y } = await pressCenter(page, row.locator('.clip-hit'));
  await page.mouse.move(x, y - 60);
  await page.mouse.up();
  await expect.poll(() => calls(page, 'drag_clips')).toHaveLength(1);
  await page.getByRole('combobox').press('Control+Shift+ArrowUp');
  expect(await calls(page, 'reorder_pinned', 'move_pinned')).toHaveLength(0);
  await page.getByRole('button', { name: 'All', exact: true }).click();
  await expect(page.getByRole('row')).toHaveCount(3);
  await row.hover();
  await expect(row).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press('Meta+Shift+ArrowUp');
  await expect(row).toHaveAttribute('aria-rowindex', '2');
  await page.keyboard.press('Meta+Shift+ArrowDown');
  await expect(row).toHaveAttribute('aria-rowindex', '3');
  expect(await calls(page, 'reorder_pinned')).toEqual([
    { cmd: 'reorder_pinned', args: { id: 'clip-3', direction: 'up' } },
    { cmd: 'reorder_pinned', args: { id: 'clip-3', direction: 'down' } },
  ]);
});

test('reorder discovery requires two favorites and stops after dismissal', async ({ page }) => {
  await page.evaluate(() => {
    for (const key of ['favorite', 'menu', 'drag']) localStorage.setItem('learned-' + key, '3');
  });
  await openFavorites(page, ['clip-1']);
  const hint = page.locator('.qb-hints');
  const text = 'Drag favorites up or down to reorder them';
  await page.clock.install();
  await page.clock.fastForward(1000);
  await expect(hint).not.toContainText(text);
  await page.evaluate(async () => {
    const path = '/src/lib/stores/clipboard.svelte.ts';
    const { clipboardStore } = await import(path);
    await clipboardStore.togglePin('clip-3', false);
  });
  await expect(page.getByRole('row')).toHaveCount(2);
  await page.clock.fastForward(1000);
  await expect(hint).toContainText(text);
  await hint.getByRole('button', { name: 'Got it' }).click();
  expect(await page.evaluate(() => localStorage.getItem('learned-reorder'))).toBe('3');
});

test('a nonmatching capture removes an evicted link from the filtered view', async ({ page }) => {
  await page.getByRole('button', { name: 'Links', exact: true }).click();
  await expect(page.getByRole('row')).toHaveCount(1);
  await page.evaluate(async () => {
    const path = '/src/lib/stores/clipboard.svelte.ts';
    const { clipboardStore } = await import(path);
    const link = clipboardStore.recentItems[0];
    const w = window as any;
    w.emitTestEvent('history-trimmed', [link.id]);
    w.emitTestEvent('clipboard-changed', {
      ...link,
      id: 'new',
      content: btoa('text'),
      isLink: false,
    });
  });
  await expect(page.getByRole('row')).toHaveCount(0);
});

test('label save stays pending across a virtual row remount without stealing focus', async ({
  page,
}) => {
  await page.evaluate(() => {
    const w = window as any;
    const invoke = w.__TAURI_INTERNALS__.invoke;
    w.__TAURI_INTERNALS__.invoke = async (cmd: string, args: any) => {
      if (cmd === 'set_clip_label') await new Promise<void>((resolve) => (w.release = resolve));
      return invoke(cmd, args);
    };
  });
  const row = page.locator('#clip-item-clip-0');
  await row.hover();
  await editRowLabel(page, row);
  await row.getByRole('textbox').fill('Label A');
  await row.getByRole('textbox').press('Enter');
  await page.waitForFunction(() => !!(window as any).release);
  const grid = page.getByRole('grid');
  await grid.evaluate((el) => (el.scrollTop = 2500));
  await expect(row).toHaveCount(0);
  await grid.evaluate((el) => (el.scrollTop = 0));
  await expect(row.getByRole('textbox')).toBeDisabled();
  const history = page.getByRole('button', { name: 'History', exact: true });
  await history.focus();
  await page.evaluate(() => (window as any).release());
  await expect(row).toContainText('Label A');
  await expect(history).toBeFocused();
});

test('narrow context menu reveals and focuses the label editor', async ({ page }) => {
  await page.setViewportSize({ width: 560, height: 480 });
  await page.getByRole('button', { name: 'Toggle preview' }).click();
  await page.keyboard.press('Shift+F10');
  await page.getByRole('menuitem', { name: 'Edit label' }).click();
  await expect(page.locator('aside')).toHaveCount(0);
  await expect(page.getByRole('textbox', { name: 'Edit label' })).toBeFocused();
});

test('preview and menu share a file check and reflect a restored file', async ({ page }) => {
  await page.evaluate(() => {
    (window as any).missingFiles = [0];
  });
  await page.locator('#clip-item-clip-4 .clip-hit').click({ button: 'right' });
  await expect(page.getByText('File unavailable')).toBeVisible();
  await expect(page.getByRole('menuitem').first()).toBeDisabled();
  expect(await calls(page, 'missing_file_indices')).toHaveLength(1);
  await page.keyboard.press('Escape');
  await page.evaluate(() => {
    (window as any).missingFiles = [];
  });
  await page.keyboard.press('Shift+F10');
  await expect(page.getByRole('menuitem').first()).toBeEnabled();
  await expect(page.getByText('File unavailable')).toHaveCount(0);
  await expect(page.locator('aside footer button').last()).toBeEnabled();
});

test('closing the preview does not dismiss a newly opened context menu', async ({ page }) => {
  await page.getByRole('button', { name: 'Toggle preview' }).click();
  await page.locator('#clip-item-clip-3 .clip-hit').click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Edit content' }).click();
  await expect(page.locator('aside textarea')).toBeFocused();
});

test('actions filter by name, pinyin and initials, preview results, and restore search and scroll', async ({
  page,
}) => {
  const input = page.getByRole('combobox');
  await input.fill('many');
  await expect(page.getByRole('grid')).toHaveAttribute('aria-rowcount', '1000');
  for (let i = 0; i < 22; i++) await input.press('ArrowDown');
  const scroll = await page.locator('#clipboard-results').evaluate((el) => el.scrollTop);
  await input.press('Meta+k');
  const search = page.getByPlaceholder('Search actions');
  await expect(search).toBeFocused();
  for (const term of ['file', 'wenjianming', 'zcwjm']) {
    await search.fill(term);
    await expect(page.getByRole('menuitem')).toHaveCount(term === 'file' ? 3 : 1);
    await expect(page.locator('#menu-entries hr')).toHaveCount(0);
    await expect(search).toHaveAttribute('aria-activedescendant', 'action-filename');
  }
  await search.fill('case');
  await search.press('ArrowDown');
  await search.press('Enter');
  await expect(page.locator('aside pre').first()).toHaveText('clipboard entry 22');
  await page.keyboard.press('Escape');
  await expect(input).toHaveValue('many');
  await expect(input).toHaveAttribute('aria-activedescendant', 'clip-item-clip-22');
  await expect(page.locator('#clip-item-clip-22')).toBeInViewport();
  expect(await page.locator('#clipboard-results').evaluate((el) => el.scrollTop)).toBe(scroll);
  expect(await calls(page, 'search_clips')).toHaveLength(1);
  expect(await calls(page, 'paste_clip', 'use_draft', 'hide_quickbar')).toEqual([]);
});

test('action Enter ignores composition and takes the preview exactly once', async ({ page }) => {
  const input = page.getByRole('combobox');
  await input.press('Control+k');
  const action = page.getByPlaceholder('Search actions');
  await action.fill('uppercase');
  await expect(page.locator('#action-upper')).toBeVisible();
  await action.evaluate((el) => {
    for (const options of [{ isComposing: true }, { keyCode: 229 }]) {
      el.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, ...options }));
    }
  });
  await action.dispatchEvent('compositionstart');
  await action.press('Enter');
  await action.dispatchEvent('compositionend');
  await expect(action).toBeFocused();
  await action.press('Enter');
  await expect(page.locator('aside pre').first()).toContainText('KEEP COMMON ACTIONS');
  const expected = await page.locator('aside pre').first().textContent();
  expect(await calls(page, 'use_draft', 'paste_clip')).toEqual([]);
  await page.keyboard.press('Enter');
  await expect
    .poll(() => calls(page, 'use_draft', 'paste_clip', 'update_clip_content'))
    .toEqual([{ cmd: 'use_draft', args: { text: expected, mode: 'default' } }]);
});

test('action results overlay the list in a narrow window and support opposite mode', async ({
  page,
}) => {
  await page.setViewportSize({ width: 510, height: 450 });
  await page.evaluate(() => {
    (window as any).autoPaste = false;
    (window as any).emitTestEvent('settings-changed');
  });
  const input = page.getByRole('combobox');
  await input.press('Control+k');
  await page.getByPlaceholder('Search actions').fill('zdx');
  await page.locator('#action-upper').click();
  await expect(page.locator('aside pre').first()).toContainText('KEEP COMMON ACTIONS');
  await expect(page.locator('aside footer button').last()).toContainText('Copy');
  await input.press('Control+Enter');
  await expect.poll(async () => (await calls(page, 'use_draft'))[0]?.args.mode).toBe('opposite');
});

test('multi-selection actions preview in selection order and preserve selection on Escape', async ({
  page,
}) => {
  const input = page.getByRole('combobox');
  await input.press('Shift+ArrowDown');
  await input.press('Control+k');
  await expectMenu(page, [['merge', 'sequence', 'row', 'column'], ['pin'], ['delete']]);
  await page.locator('#action-merge').click();
  await expect(page.locator('aside pre')).toContainText('developer.apple.com');
  await input.press('Escape');
  await expect(page.getByRole('row', { selected: true })).toHaveCount(2);
  await input.press('Shift+F10');
  await expectMenu(page, [['merge', 'sequence', 'row', 'column'], ['pin'], ['delete']]);
  await page.keyboard.press('Enter');
  await page.keyboard.press('Enter');
  await expect
    .poll(() => calls(page, 'paste_clips'))
    .toEqual([{ cmd: 'paste_clips', args: { ids: ['clip-0', 'clip-1'], mode: 'default' } }]);
});

test('actions transform the full clip beyond the detail limit', async ({ page }) => {
  const input = page.getByRole('combobox');
  await input.fill('large');
  await expect(page.locator('#clip-item-large')).toBeVisible();
  await input.press('Control+k');
  await expect(page.locator('#action-transform')).toBeVisible();
  await expect(page.locator('#action-split')).toHaveCount(0);
  await page.getByPlaceholder('Search actions').fill('upper');
  await page.locator('#action-upper').click();
  await input.press('Enter');
  await expect
    .poll(async () =>
      page.evaluate(() =>
        (window as any).calls.find((entry: any) => entry.cmd === 'use_draft')?.args.text.slice(-9)
      )
    )
    .toBe('LONG TAIL');
});

test('late QR preview cannot take a result after canceling the result', async ({ page }) => {
  await page.evaluate(() => {
    const w = window as any;
    const invoke = w.__TAURI_INTERNALS__.invoke;
    w.__TAURI_INTERNALS__.invoke = (cmd: string, args: any) =>
      cmd === 'decode_qr_code'
        ? new Promise((resolve) => (w.finishQr = resolve))
        : invoke(cmd, args);
  });
  const input = page.getByRole('combobox');
  await input.press('ArrowDown');
  await input.press('ArrowDown');
  await input.press('Control+k');
  await page.locator('#action-scan').click();
  await page.waitForFunction(() => !!(window as any).finishQr);
  await input.press('Enter');
  await input.press('Escape');
  await page.evaluate(() => (window as any).finishQr('old'));
  await expect(page.locator('#clipboard-results')).toBeVisible();
  expect(await calls(page, 'use_draft', 'copy_plain_text', 'paste_clip')).toEqual([]);
});

test('reveal lists each available basename', async ({ page }) => {
  await page.locator('#clip-item-clip-4 .clip-hit').click({ button: 'right' });
  await page.locator('#action-reveal').click();
  await expect(page.locator('#submenu [role=menuitem]')).toHaveText(['report.pdf', 'budget.xlsx']);
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  await expect
    .poll(async () => (await calls(page, 'reveal_in_folder'))[0]?.args.paths)
    .toEqual(['/tmp/budget.xlsx']);
});

test('the rich text menu offers formatting and the favorite shortcut still works', async ({
  page,
}) => {
  await page.locator('#clip-item-clip-3 .clip-hit').click({ button: 'right' });
  await expect(page.getByRole('menuitem', { name: 'Format JSON' })).toBeVisible();
  await expect(page.getByRole('menuitem', { name: 'Paste as plain text' })).toBeVisible();
  await page.keyboard.press('Escape');
  await page.getByRole('combobox').press('Control+p');
  await expect.poll(async () => (await calls(page, 'toggle_pin'))[0]?.args.id).toBe('clip-3');
});

async function showInHistory(page: Page) {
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

async function searchForHistoryAnchor(page: Page) {
  const input = page.getByRole('combobox');
  await input.fill('many');
  await expect(page.getByRole('grid')).toHaveAttribute('aria-rowcount', '1000');
  for (let i = 0; i < 22; i++) await input.press('ArrowDown');
  await expect(input).toHaveAttribute('aria-activedescendant', 'clip-item-clip-22');
}

test('copy history centers the copy, keeps both page boundaries stable and restores the search', async ({
  page,
}) => {
  await searchForHistoryAnchor(page);
  const grid = page.locator('#clipboard-results');
  const scroll = await grid.evaluate((el) => el.scrollTop);
  expect(scroll).toBeGreaterThan(0);
  await showInHistory(page);
  await expect(page.locator('.qb-header')).toContainText('Clipboard entry 22');
  await expect(page.locator('.qb-footer')).toContainText('Back to search results');
  await expect(grid).toHaveAttribute('aria-multiselectable', 'false');
  const copied = await page.locator('aside dl dd[title]').first().innerText();
  await expect(page.locator('#clip-item-clip-22 .row-meta')).toContainText(copied);
  await expect(grid).toHaveAttribute('aria-rowcount', '101');
  await expect(page.locator('#clip-item-clip-22')).toHaveAttribute('data-active', 'true');
  await expect(
    page.locator('#clip-item-clip-500 + #clip-item-clip-22 + #clip-item-clip-501')
  ).toHaveCount(1);
  await expect
    .poll(() =>
      grid.evaluate((el) => {
        const row = el.querySelector('[data-active=true]')!.getBoundingClientRect();
        return Math.abs(
          row.top + row.height / 2 - el.getBoundingClientRect().top - el.clientHeight / 2
        );
      })
    )
    .toBeLessThan(1);
  await grid.evaluate((el) => (el.scrollTop = 0));
  await expect(grid).toHaveAttribute('aria-rowcount', '151');
  await expect
    .poll(() =>
      grid.evaluate((el) => {
        const first = el.querySelector('#clip-item-clip-451');
        return first
          ? Math.abs(first.getBoundingClientRect().top - el.getBoundingClientRect().top)
          : Infinity;
      })
    )
    .toBeLessThan(1);
  await grid.evaluate((el) => (el.scrollTop = el.scrollHeight));
  await expect(grid).toHaveAttribute('aria-rowcount', '201');
  await expect
    .poll(() =>
      grid.evaluate((el) => {
        const last = el.querySelector('#clip-item-clip-550');
        return last
          ? Math.abs(last.getBoundingClientRect().bottom - el.getBoundingClientRect().bottom)
          : Infinity;
      })
    )
    .toBeLessThan(1);
  await page.keyboard.press('ArrowDown');
  await expect(page.locator('#clip-item-clip-501')).toHaveAttribute('data-active', 'true');
  await page.keyboard.press('Escape');
  const input = page.getByRole('combobox');
  await expect(input).toBeFocused();
  await expect(input).toHaveValue('many');
  await expect(input).toHaveAttribute('aria-activedescendant', 'clip-item-clip-22');
  await expect(grid).toHaveAttribute('aria-rowcount', '1000');
  expect(await grid.evaluate((el) => el.scrollTop)).toBe(scroll);
  expect(await calls(page, 'search_clips')).toHaveLength(1);
});

test('copy history can delete its anchor, load another page and paste the next row', async ({
  page,
}) => {
  await searchForHistoryAnchor(page);
  await showInHistory(page);
  await page.keyboard.press('ControlOrMeta+Backspace');
  await expect(page.locator('#clip-item-clip-22')).toHaveCount(0);
  await expect(page.locator('#clip-item-clip-501')).toHaveAttribute('data-active', 'true');
  const grid = page.locator('#clipboard-results');
  await grid.evaluate((el) => (el.scrollTop = el.scrollHeight));
  await expect(grid).toHaveAttribute('aria-rowcount', '150');
  await page.keyboard.press('Enter');
  await expect.poll(async () => (await calls(page, 'paste_clip'))[0]?.args.id).toBe('clip-501');
  await expect(page.getByRole('combobox')).toHaveValue('');
});

test('copy history is available from filters and favorites, with no nested or unfiltered entry', async ({
  page,
}) => {
  const input = page.getByRole('combobox');
  await input.press('Control+k');
  await expect(page.locator('#action-delete')).toBeVisible();
  await expect(page.locator('#action-view,#action-keepOpen,#action-more')).toHaveCount(0);
  await expect(page.locator('#action-history')).toHaveCount(0);
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Show clips from Editor', exact: true }).click();
  await showInHistory(page);
  await expect(page.locator('#clip-item-clip-1')).toBeVisible();
  await input.press('Escape');
  await expect(page.getByRole('button', { name: 'Clear source filter (Editor)' })).toBeVisible();
  await page.getByRole('button', { name: 'Files', exact: true }).click();
  await expect(page.getByRole('row')).toHaveCount(3);
  await page.setViewportSize({ width: 420, height: 520 });
  await showInHistory(page);
  await expect(page.locator('#clip-item-clip-4')).toHaveAttribute('data-active', 'true');
  await expect(page.locator('aside')).toHaveCount(0);
  await input.press('Control+k');
  await expect(page.locator('#action-delete')).toBeVisible();
  await expect(page.locator('#action-view,#action-keepOpen,#action-more')).toHaveCount(0);
  await expect(page.locator('#action-history')).toHaveCount(0);
  await page.keyboard.press('Escape');
  await input.press('Escape');
  await expect(page.getByRole('button', { name: 'Files', exact: true })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await expect(page.getByRole('button', { name: 'Clear source filter (Editor)' })).toBeVisible();
  await input.press('Control+p');
  await expect(page.locator('[data-pinned-count]')).toHaveText('1');
  await page
    .getByRole('button', { name: /Favorites/ })
    .first()
    .click();
  await expect(page.getByRole('row')).toHaveCount(1);
  await showInHistory(page);
  await expect(page.locator('.qb-footer')).toContainText('Back to list');
  await expect(page.locator('#clip-item-clip-4')).toHaveAttribute('data-pinned', 'true');
  await input.press('Control+p');
  await expect(page.locator('#clip-item-clip-4')).toHaveAttribute('data-pinned', 'false');
  await input.press('Control+2');
  await expect.poll(async () => (await calls(page, 'paste_clip'))[0]?.args.id).toBe('clip-1');
});

test.describe('split paste', () => {
  const editor = (page: Page) => page.getByRole('region', { name: 'Split paste' });

  async function selectExample(page: Page, text: string, html: string | null = null) {
    await page.evaluate(({ text, html }) => (window as any).splitExample(text, html), {
      text,
      html,
    });
    await expect(page.locator('#clip-item-split-example')).toBeVisible();
    await page.getByRole('combobox').press('ArrowDown');
    await expect(page.getByRole('combobox')).toHaveAttribute(
      'aria-activedescendant',
      'clip-item-split-example'
    );
  }

  async function open(page: Page) {
    await expect(page.locator('section.quickbar-panel')).toHaveCount(0);
    const input = page.getByRole('combobox');
    await input.press('Control+k');
    await page.getByPlaceholder('Search actions').fill('cfzt');
    await expect(page.locator('#action-split')).toHaveAttribute('data-active', 'true');
    await page.keyboard.press('Enter');
    await expect(editor(page).getByRole('button', { name: 'Select', exact: true })).toBeVisible();
  }

  test('HTML table sources and cell boundaries', async ({ page }) => {
    let requests = 0;
    await page.route('**/never-fetch', (route) => {
      requests++;
      return route.abort();
    });
    await checkHtmlTables(page);
    expect(requests).toBe(0);
  });

  test('hiding QuickBar removes the split editor without animation frames', async ({ page }) => {
    await selectExample(page, 'A\nB');
    await open(page);
    await hideWithoutAnimation(page);
    await expectListOnReopen(page);
  });

  test('reduced motion skips editor transitions and returns focus to search', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await selectExample(page, 'A\nB');
    await open(page);
    const closed = await editor(page).evaluate((panel) => {
      const animations = panel.getAnimations().length;
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', cancelable: true }));
      return new Promise((resolve) =>
        requestAnimationFrame(() => resolve({ animations, removed: !panel.isConnected }))
      );
    });
    expect(closed).toEqual({ animations: 0, removed: true });
    await expect(page.getByRole('combobox')).toBeFocused();
  });

  test('Excel single column opens from the contextual button', async ({ page }) => {
    const sample = clipboardTables.find((sample) => sample.columns === 1)!;
    await selectExample(page, sample.text, sample.html);
    const footer = page.locator('aside footer');
    await expect(footer.getByRole('button', { name: 'Split paste' })).toBeVisible();
    await expect(footer.getByRole('button')).toHaveCount(4);
    await expect(footer.getByRole('button', { name: 'Paste as plain text' })).toBeVisible();
    await expect(footer).not.toContainText('Join wrapped lines');
    await page.keyboard.press('Shift+F10');
    await expectMenu(page, [
      [...take, 'format'],
      ['split', 'transform'],
      save,
      organize,
      ['delete'],
    ]);
    await expect(page.locator('#action-joinLines')).toHaveCount(0);
    await page.keyboard.press('Escape');
    await footer.getByRole('button', { name: 'Split paste', exact: true }).click();
    await expect(editor(page).getByRole('button', { name: 'Cells' })).toHaveAttribute(
      'aria-pressed',
      'true'
    );
    await expect(editor(page).getByRole('gridcell')).toHaveText(sample.values);
  });

  test('renumbers after excluding headers, preserves blanks and sends ordered fragments', async ({
    page,
  }) => {
    await selectExample(page, 'ID\tName\n0001\t\n0001\tA\n');
    await open(page);
    const cells = editor(page).getByRole('gridcell');
    await expect(cells.nth(3)).toHaveAttribute('data-number', '4');
    await cells.nth(0).click();
    await cells.nth(1).click();
    await expect(cells.nth(3)).toHaveAttribute('data-number', '2');
    await page.keyboard.press('Control+z');
    await expect(cells.nth(1)).toHaveAttribute('data-number', '1');
    await cells.nth(1).click();
    await editor(page).getByRole('button', { name: 'Cells', exact: true }).focus();
    await page.keyboard.press('ArrowRight');
    await expect(editor(page).getByRole('button', { name: 'Lines' })).toHaveAttribute(
      'aria-pressed',
      'true'
    );
    await page.keyboard.press('ArrowLeft');
    await expect(cells.nth(2)).toHaveAttribute('data-number', '1');
    await editor(page).getByRole('grid').press('Enter');
    await expect
      .poll(() => calls(page, 'start_fragment_sequence'))
      .toEqual([
        { cmd: 'start_fragment_sequence', args: { fragments: ['0001', '', '0001', 'A'] } },
      ]);
    await expect(editor(page)).toHaveCount(0);
  });

  test('drag across cells keeps the separator and grid', async ({ page }) => {
    await selectExample(page, 'Alpha\tBravo\nCharlie\tDelta');
    await open(page);
    const region = editor(page);
    const cells = region.getByRole('gridcell');
    const points = await cells.evaluateAll((nodes) =>
      nodes.slice(0, 2).map((node) => {
        const range = document.createRange();
        range.selectNodeContents(node);
        const box = range.getBoundingClientRect();
        return { x: box.x + 1, right: box.right - 1, y: box.y + box.height / 2 };
      })
    );
    await page.mouse.move(points[0].x, points[0].y);
    await page.mouse.down();
    await page.mouse.move(points[1].right, points[1].y, { steps: 10 });
    await page.mouse.up();
    await expect(region.getByRole('button', { name: 'Select', exact: true })).toHaveAttribute(
      'aria-pressed',
      'true'
    );
    await expect(region.locator('.cell')).toHaveCount(4);
    await page.keyboard.press('Enter');
    await expect
      .poll(() => calls(page, 'use_draft'))
      .toEqual([{ cmd: 'use_draft', args: { text: 'Alpha\tBravo', mode: 'default' } }]);
  });

  test('a single empty cell has nothing to paste', async ({ page }) => {
    await selectExample(page, 'Alpha\t');
    await open(page);
    await editor(page).getByRole('gridcell').first().click();
    await expect(
      editor(page).getByRole('button', { name: 'Drag to select text to paste' })
    ).toBeDisabled();
  });

  test('drag from lines, double click, cancel, undo, and return to selected row', async ({
    page,
  }) => {
    await selectExample(page, 'Alpha Bravo\nCharlie Delta');
    await open(page);
    const region = editor(page);
    await expect(region.getByRole('button', { name: 'Lines' })).toHaveAttribute(
      'aria-pressed',
      'true'
    );
    const first = region.locator('[data-piece="0"]');
    const box = (await first.boundingBox())!;
    const y = box.y + box.height / 2;
    await page.mouse.move(box.x + 1, y);
    await page.mouse.down();
    await page.mouse.move(box.x + box.width - 1, y, { steps: 8 });
    await page.mouse.up();
    await expect(region.getByRole('button', { name: 'Select', exact: true })).toHaveAttribute(
      'aria-pressed',
      'true'
    );
    await expect(first).toHaveText('Alpha Bravo');
    await expect(first.locator('[data-number]')).toHaveAttribute('data-number', '1');
    const line = region.locator('.prose').getByText('Charlie Delta', { exact: false }).last();
    const second = await line.evaluate((el) => {
      const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
      while (walker.nextNode()) {
        const node = walker.currentNode;
        const start = node.textContent!.indexOf('Charlie');
        if (start < 0) continue;
        const range = document.createRange();
        range.setStart(node, start);
        range.setEnd(node, start + 7);
        const box = range.getBoundingClientRect();
        return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
      }
      throw Error('Missing word');
    });
    await page.mouse.dblclick(second.x, second.y);
    const word = region.locator('[data-piece="1"]');
    await expect(word).toHaveText('Charlie');
    await word.click();
    await expect(word).toHaveCount(0);
    await page.keyboard.press('Meta+z');
    await expect(word).toHaveText('Charlie');
    await page.keyboard.press('Escape');
    await expect(page.getByRole('combobox')).toHaveAttribute(
      'aria-activedescendant',
      'clip-item-split-example'
    );
    await open(page);
    await expect(region.getByRole('button', { name: 'Lines' })).toHaveAttribute(
      'aria-pressed',
      'true'
    );
  });

  for (const opposite of [false, true]) {
    test('single piece uses draft ' + (opposite ? 'opposite' : 'default'), async ({ page }) => {
      await selectExample(page, ' A \n B ');
      await open(page);
      await editor(page).locator('[data-piece="0"]').click();
      await expect(editor(page).getByRole('button', { name: 'Paste', exact: true })).toBeEnabled();
      await page.keyboard.press(opposite ? 'Control+Enter' : 'Enter');
      await expect
        .poll(() => calls(page, 'use_draft'))
        .toEqual([
          { cmd: 'use_draft', args: { text: 'B', mode: opposite ? 'opposite' : 'default' } },
        ]);
    });
  }

  test('screenshots cover split keyboard focus and skip in a grid', async ({
    page,
    browserName,
  }, info) => {
    await selectExample(page, 'First\tSecond\nThird\tFourth');
    await open(page);
    const region = editor(page);
    const grid = region.getByRole('grid');
    const cells = grid.getByRole('gridcell');
    const mode = region.getByRole('button', { name: 'Cells', exact: true });
    await expect(region.getByRole('button', { name: 'Save' })).toHaveCount(0);
    await mode.press(browserName === 'webkit' ? 'Alt+Shift+Tab' : 'Shift+Tab');
    await expect(grid).toBeFocused();
    await page.keyboard.press('ArrowRight');
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('ArrowRight');
    await expect(grid).toHaveAttribute(
      'aria-activedescendant',
      (await cells.nth(3).getAttribute('id')) as string
    );
    await expect(cells.nth(3)).toHaveCSS('outline-style', 'solid');
    await page.keyboard.press('Space');
    await expect(cells.nth(3)).toHaveAttribute('aria-selected', 'false');
    await page.screenshot({ path: info.outputPath('split-grid-focus.png') });
    await page.keyboard.press('Control+z');
    await expect(cells.nth(3)).toHaveAttribute('aria-selected', 'true');
    await page.keyboard.press('ArrowUp');
    await page.keyboard.press('ArrowLeft');
    await page.keyboard.press('Space');
    await expect(cells.first()).toHaveAttribute('aria-selected', 'false');
    await page.keyboard.press(browserName === 'webkit' ? 'Alt+Tab' : 'Tab');
    await expect(mode).toBeFocused();
    await page.keyboard.press('ArrowRight');
    await expect(region.getByRole('button', { name: 'Lines' })).toHaveAttribute(
      'aria-pressed',
      'true'
    );
  });

  test('screenshots cover keyboard selection in a text list', async ({
    page,
    browserName,
  }, info) => {
    await selectExample(page, 'First line\nSecond line\nThird line');
    await open(page);
    const region = editor(page);
    const list = region.getByRole('listbox');
    const lines = list.getByRole('option');
    const mode = region.getByRole('button', { name: 'Lines' });
    await mode.press(browserName === 'webkit' ? 'Alt+Shift+Tab' : 'Shift+Tab');
    await expect(list).toBeFocused();
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('ArrowRight');
    await page.keyboard.press('ArrowLeft');
    await page.keyboard.press('Space');
    await expect(lines.nth(1)).toHaveAttribute('aria-selected', 'false');
    await expect(lines.nth(1)).toHaveCSS('outline-style', 'solid');
    await page.screenshot({ path: info.outputPath('split-text-focus.png') });
    await page.keyboard.press(browserName === 'webkit' ? 'Alt+Tab' : 'Tab');
    await expect(mode).toBeFocused();
    await page.keyboard.press(browserName === 'webkit' ? 'Alt+Shift+Tab' : 'Shift+Tab');
    await page.keyboard.press('Enter');
    await expect
      .poll(async () => (await calls(page, 'start_fragment_sequence'))[0]?.args.fragments)
      .toEqual(['First line', 'Third line']);
  });

  test('screenshots cover split grid, narrow toolbar and manual selection', async ({
    page,
  }, info) => {
    await selectExample(page, 'First, last\tNotes; more\n0001\tA,B;C\n0002\t');
    await open(page);
    await page.setViewportSize({ width: 520, height: 420 });
    const region = editor(page);
    for (const theme of ['dark', 'light-pink']) {
      await page.evaluate(
        (value) =>
          window.dispatchEvent(new StorageEvent('storage', { key: 'theme', newValue: value })),
        theme
      );
      await expect(region.getByRole('gridcell')).toHaveCount(6);
      expect(
        await region.locator('.reader').evaluate((el) => el.scrollWidth - el.clientWidth)
      ).toBe(0);
      expect(
        await region.locator('footer').evaluate((el) => el.scrollWidth <= el.clientWidth)
      ).toBe(true);
      await page.screenshot({ path: info.outputPath('split-' + theme + '.png') });
    }
    await region.getByRole('button', { name: 'Select', exact: true }).click();
    await expect(
      region.getByRole('button', { name: 'Drag to select text to paste' })
    ).toBeDisabled();
    expect(await region.locator('footer').evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(
      true
    );
    await region
      .locator('.cell')
      .nth(2)
      .dblclick({ position: { x: 25, y: 24 } });
    await expect(region.locator('[data-number="1"]')).toHaveCount(1);
    await page.screenshot({ path: info.outputPath('split-selected.png') });
  });

  test('single-column Chinese roster is compact and cancels with the mouse', async ({
    page,
  }, info) => {
    const names = [
      '王小明',
      '李思雨',
      '陈致远',
      '周嘉宁',
      '赵子轩',
      '孙若溪',
      '吴浩然',
      '郑语桐',
      '冯景行',
      '林知夏',
      '欧阳修文',
      '黄书瑶',
      '徐明哲',
    ];
    const html = '<table>' + names.map((name) => `<tr><td>${name}</td></tr>`).join('') + '</table>';
    await page.evaluate(() => {
      const w = window as any;
      w.locale = 'zh-CN';
      w.emitTestEvent('settings-changed');
    });
    await selectExample(page, names.join('\n'), html);
    await page.getByRole('button', { name: '拆分粘贴', exact: true }).click();
    const region = page.getByRole('region', { name: '拆分粘贴' });
    const table = region.locator('.cells');
    const cells = table.getByRole('gridcell');
    await expect(cells).toHaveCount(13);
    await region.evaluate((el) =>
      Promise.all(el.getAnimations({ subtree: true }).map((animation) => animation.finished))
    );
    const metrics = await table.evaluate((el) => {
      const box = el.getBoundingClientRect();
      const scroller = el.closest('.reader')!;
      const rows = [...el.querySelectorAll('[role="row"]')].map((r) => r.getBoundingClientRect());
      return {
        tableWidth: box.width,
        scrollerWidth: scroller.clientWidth,
        scrollerHeight: scroller.clientHeight,
        allVisible: rows.every((r) => r.bottom <= scroller.getBoundingClientRect().bottom + 1),
        rowHeights: rows.map((r) => Math.round(r.height)),
      };
    });
    expect(metrics.tableWidth).toBeLessThan(metrics.scrollerWidth * 0.45);
    expect(metrics.allVisible).toBe(true);
    expect(new Set(metrics.rowHeights)).toEqual(new Set([32]));
    await expect(region.getByRole('button', { name: '撤销' })).toHaveCount(0);
    await page.screenshot({ path: info.outputPath('split-single-column-zh-light.png') });

    await region.getByRole('button', { name: '取消', exact: true }).click();
    await expect(region).toHaveCount(0);
  });

  test('skipping a header row, undo, and the narrow split footer', async ({ page }, info) => {
    await page.evaluate(() => {
      const w = window as any;
      w.locale = 'zh-CN';
      w.emitTestEvent('settings-changed');
    });
    const region = page.getByRole('region', { name: '拆分粘贴' });
    const multiTable = [
      '学号\t姓名\t学院\t备注',
      '20260001\t王小明\t计算机学院\t"已提交登记表\n周五前到前台领取"',
      '20260002\t李思雨\t设计学院\t待确认材料',
      '20260003\t陈致远\t电子工程系\t',
      '20260004\t欧阳修文\t数学科学学院\t已核验',
      '20260005\t林知夏\t人文学院\t"需补充照片\n两寸白底"',
    ].join('\n');
    await selectExample(page, multiTable);
    await expect(page.locator('aside')).toContainText('20260001');
    await page.getByRole('button', { name: '拆分粘贴', exact: true }).click();
    await page.evaluate(() =>
      window.dispatchEvent(new StorageEvent('storage', { key: 'theme', newValue: 'dark' }))
    );
    await expect(page.locator('html')).toHaveClass(/dark/);
    const headerCells = region.getByRole('gridcell');
    await expect(headerCells.nth(7)).toHaveAttribute('title', '已提交登记表\n周五前到前台领取');
    for (let i = 0; i < 4; i++) await headerCells.nth(i).click();
    await expect(headerCells.nth(4)).toHaveAttribute('data-number', '1');
    const undoBtn = region.getByRole('button', { name: '撤销' });
    await expect(undoBtn).toBeVisible();
    await page.screenshot({ path: info.outputPath('split-table-skipped-header-dark.png') });

    await undoBtn.click();
    await expect(headerCells.nth(3)).toHaveAttribute('data-number', '1');
    await headerCells.nth(3).click();

    await page.setViewportSize({ width: 390, height: 480 });
    await page.evaluate(() =>
      window.dispatchEvent(new StorageEvent('storage', { key: 'theme', newValue: 'light' }))
    );
    await expect(page.locator('html')).not.toHaveClass(/dark/);
    expect(await region.locator('footer').evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(
      true
    );
    await page.screenshot({ path: info.outputPath('split-narrow-390.png') });
    const reader = region.locator('.reader');
    await reader.hover();
    await page.mouse.wheel(160, 0);
    await expect.poll(() => reader.evaluate((el) => el.scrollLeft)).toBeGreaterThan(0);
  });

  test('10000 cells virtualize with constant scroll height and working skip/undo', async ({
    page,
    browserName,
  }) => {
    const rows = Array.from({ length: 5000 }, (_, i) => `R${i + 1}\tV${i + 1}`).join('\n');
    await selectExample(page, rows, null);
    await open(page);
    const region = editor(page);
    const reader = region.locator('.reader');
    const initialHeight = await reader.evaluate((el) => el.scrollHeight);
    expect(await region.getByRole('row').count()).toBeLessThan(80);
    await reader.evaluate((el) => (el.scrollTop = el.scrollHeight / 2));
    await expect(region.getByRole('gridcell', { name: 'R2505' })).toBeVisible();
    expect(await reader.evaluate((el) => el.scrollHeight)).toBe(initialHeight);
    await region.getByRole('gridcell', { name: 'R2505' }).click();
    await expect(region.getByRole('gridcell', { name: 'R2505' })).toHaveClass(/excluded/);
    await region.getByRole('button', { name: 'Undo' }).click();
    await expect(region.getByRole('gridcell', { name: 'R2505' })).not.toHaveClass(/excluded/);
    await reader.evaluate((el) => (el.scrollTop = el.scrollHeight));
    await expect(region.getByRole('gridcell', { name: 'V5000' })).toHaveAttribute(
      'data-number',
      '10000'
    );
    expect(await reader.evaluate((el) => el.scrollHeight)).toBe(initialHeight);
    await region
      .getByRole('button', { name: 'Cells', exact: true })
      .press(browserName === 'webkit' ? 'Alt+Shift+Tab' : 'Shift+Tab');
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('Space');
    const next = region.getByRole('gridcell', { name: 'R2506' });
    await expect(next).toBeInViewport();
    await expect(next).toHaveAttribute('aria-selected', 'false');
  });
});

for (const layout of ['row', 'column']) {
  test('paste as a ' + layout + ' previews a grid and supports opposite mode', async ({ page }) => {
    const input = page.getByRole('combobox');
    await input.press('Shift+ArrowDown');
    await input.press('Control+k');
    await page.getByPlaceholder('Search actions').fill('Paste as a ' + layout);
    await page.locator('#action-' + layout).click();
    const table = page.getByRole('table');
    await expect(table.getByRole('row')).toHaveCount(layout === 'row' ? 1 : 2);
    await expect(table.getByRole('cell')).toHaveText([/Keep common/, /developer.apple.com/]);
    if (layout === 'column') {
      const overflow = await table.evaluate((el) => {
        const parent = el.parentElement!;
        const style = getComputedStyle(parent);
        const padding = parseFloat(style.paddingLeft) + parseFloat(style.paddingRight);
        return Math.round(el.getBoundingClientRect().width) + padding - parent.clientWidth;
      });
      expect(overflow).toBeLessThanOrEqual(0);
    }
    await input.press('Control+Enter');
    await expect
      .poll(() => calls(page, 'paste_clips'))
      .toEqual([
        { cmd: 'paste_clips', args: { ids: ['clip-0', 'clip-1'], mode: 'opposite', layout } },
      ]);
  });
}

test.describe('image annotation', () => {
  const editor = (page: Page) => page.locator('section[aria-label="Annotate"]');
  const ready = async (page: Page) => {
    await expect(editor(page).locator('footer')).not.toHaveAttribute('inert');
    await expect(editor(page)).toHaveCSS('transform', 'none');
  };
  async function drag(page: Page, x = 200, y = 170, right = 400, bottom = 300) {
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(right, bottom, { steps: 5 });
    await page.mouse.up();
  }

  test.beforeEach(async ({ page }) => {
    await page.evaluate(() => (window as any).annotationImage(640, 416));
    const input = page.getByRole('combobox');
    await input.press('ArrowDown');
    await input.press('ArrowDown');
  });

  test.describe('kept open', () => {
    test.use({ userAgent: 'Macintosh' });
    test('annotation survives blur until hidden', async ({ page }) => {
      await keepQuickBarOpen(page);
      await page.locator('#quickbar-search').press('Control+e');
      await ready(page);
      await drag(page);
      await page.evaluate(() => window.dispatchEvent(new Event('blur')));
      await expect(editor(page)).toBeVisible();
      expect(await calls(page, 'save_annotation')).toHaveLength(0);
      await page.evaluate(() => (window as any).emitTestEvent('quickbar-hidden'));
      await expect(editor(page)).toHaveCount(0);
      expect((await calls(page, 'save_annotation'))[0].args.document.shapes).toHaveLength(1);
    });
  });

  test('hiding QuickBar saves and removes the editor without animation frames', async ({
    page,
  }) => {
    await page.keyboard.press('Control+e');
    await ready(page);
    await page.keyboard.press('3');
    await drag(page);
    await page.evaluate(() => ((window as any).holdAnnotation = true));
    await hideWithoutAnimation(page);
    await expect(editor(page)).toHaveAttribute('aria-busy', 'true');
    await page.evaluate(() => (window as any).finishAnnotation());
    await expect(page.locator('#clip-item-clip-2 [title="Annotated"]')).toHaveCount(1);
    const writes = await calls(page, 'save_annotation');
    expect(writes).toHaveLength(1);
    expect(writes[0].args.document.shapes).toMatchObject([{ type: 'pen' }]);
    await expectListOnReopen(page);
  });

  test('hiding QuickBar interrupts an editor exit started by blur', async ({ page }) => {
    await page.keyboard.press('Control+e');
    await ready(page);
    await hideWithoutAnimation(page);
    await expectListOnReopen(page);
  });

  test('failed hidden save keeps the drawing and error on reopen', async ({ page }) => {
    await page.keyboard.press('Control+e');
    await ready(page);
    await drag(page);
    await page.evaluate(() => ((window as any).failAnnotation = true));
    await hideWithoutAnimation(page);
    await page.evaluate(() => (window as any).emitTestEvent('quickbar-opened'));
    await expect(editor(page).getByRole('alert')).toContainText('Could not save');
    await expect(editor(page).getByRole('button', { name: 'Save', exact: true })).toBeEnabled();
  });

  test('rectangle saves before Enter takes the image', async ({ page }) => {
    await page.keyboard.press('Control+e');
    await ready(page);
    await drag(page);
    await page.keyboard.press('Enter');
    await expect(editor(page)).toHaveCount(0);
    const actions = await calls(page, 'save_annotation', 'paste_clip');
    expect(actions.map((call) => call.cmd)).toEqual(['save_annotation', 'paste_clip']);
    expect(actions[0].args).toMatchObject({
      id: 'clip-2',
      width: 640,
      height: 416,
      document: { crop: null, shapes: [{ type: 'rect', color: 'red' }] },
    });
    expect(actions[1].args).toMatchObject({ id: 'clip-2', mode: 'default' });
  });

  test('text composition, shortcuts, undo, save and restore original', async ({ page }) => {
    await page.locator('aside').getByRole('button', { name: 'Annotate' }).click();
    await ready(page);
    await page.keyboard.press('4');
    await page.mouse.click(250, 200);
    const input = editor(page).getByRole('textbox');
    await input.fill('中文');
    await input.dispatchEvent('keydown', { key: 'Enter', isComposing: true, bubbles: true });
    await expect(input).toBeVisible();
    await input.press('Shift+Enter');
    await page.keyboard.insertText('2');
    await input.press('Enter');
    await expect(input).toHaveCount(0);
    await page.keyboard.press('2');
    await expect(editor(page).getByRole('button', { name: 'Arrow' })).toHaveAttribute(
      'aria-pressed',
      'true'
    );
    await drag(page, 420, 320, 510, 380);
    await page.keyboard.press('Control+z');
    await page.keyboard.press('Control+s');
    await expect(editor(page)).toHaveCount(0);
    expect((await calls(page, 'save_annotation'))[0].args.document.shapes).toMatchObject([
      { type: 'text', text: '中文\n2' },
    ]);
    await expect(page.locator('#clip-item-clip-2')).toHaveAttribute('aria-selected', 'true');
    await page.keyboard.press('Control+k');
    await expect(page.locator('#action-restoreImage')).toBeVisible();
    await expect(page.locator('#action-compress')).toHaveCount(0);
    await page.locator('#action-restoreImage').click();
    await expect.poll(() => calls(page, 'remove_annotation')).toHaveLength(1);
    expect(await calls(page, 'get_annotation')).toHaveLength(1);
    await expect(page.locator('#clip-item-clip-2 [title="Annotated"]')).toHaveCount(0);
    expect(await calls(page, 'paste_clip')).toEqual([]);
  });

  test('saving a mask clears the previous QR code and recognized words', async ({ page }) => {
    const qr = page.locator('aside').getByRole('group', { name: 'QR code in this image' });
    await expect(qr).toBeVisible();
    const mask = async () => {
      await page.keyboard.press('Control+e');
      await ready(page);
      await page.keyboard.press('5');
      await drag(page);
      await page.keyboard.press('Control+s');
      await expect(editor(page)).toHaveCount(0);
    };
    await mask();
    await expect(qr).toHaveCount(0);
    const input = page.getByRole('combobox');
    for (let i = 2; i < 9; i++) await input.press('ArrowDown');
    const words = page.locator('aside .img-checkerboard span');
    await expect(words).toHaveCount(8);
    await mask();
    await expect(words).toHaveCount(0);
    await page.keyboard.press('Control+k');
    await expect(page.locator('#action-restoreImage')).toBeVisible();
    await expect(page.locator('#action-imageText')).toHaveCount(0);
  });

  test('failed save prevents paste and keeps the drawing for retry', async ({ page }) => {
    await page.keyboard.press('Shift+F10');
    await page.getByRole('menuitem', { name: /Annotate/ }).click();
    await ready(page);
    await drag(page);
    await page.evaluate(() => ((window as any).failAnnotation = true));
    await page.keyboard.press('Enter');
    await expect(editor(page).getByRole('alert')).toContainText('Could not save');
    expect(await calls(page, 'paste_clip')).toEqual([]);
    await page.evaluate(() => ((window as any).failAnnotation = false));
    await page.keyboard.press('Control+Enter');
    await expect.poll(() => calls(page, 'paste_clip')).toHaveLength(1);
    expect((await calls(page, 'paste_clip'))[0].args.mode).toBe('opposite');
    expect((await calls(page, 'save_annotation'))[1].args.document.shapes).toHaveLength(1);
  });

  test('hidden editor saves only cropped pixels with a fully opaque cover', async ({ page }) => {
    await page.keyboard.press('Control+k');
    await page.locator('#action-annotate').click();
    await ready(page);
    await page.keyboard.press('5');
    await drag(page, 230, 190, 370, 275);
    await page.keyboard.press('6');
    await drag(page, 150, 110, 460, 360);
    await page.keyboard.press('1');
    await page.evaluate(() => (window as any).emitTestEvent('quickbar-hidden'));
    await expect(editor(page)).toHaveCount(0);
    const { crop, shapes } = (await calls(page, 'save_annotation'))[0].args.document;
    expect(crop.width).toBeLessThan(640);
    expect(shapes[0]).toMatchObject({ type: 'mask', color: 'black' });
    const result = await page.evaluate(
      async ({ crop, rect }) => {
        const { imageUrl } = await (window as any).__TAURI_INTERNALS__.invoke('get_clip', {
          id: 'clip-2',
        });
        const image = new Image();
        image.src = imageUrl;
        await image.decode();
        const canvas = document.createElement('canvas');
        canvas.width = image.width;
        canvas.height = image.height;
        const ctx = canvas.getContext('2d')!;
        ctx.drawImage(image, 0, 0);
        const { data } = ctx.getImageData(
          rect.x - crop.x,
          rect.y - crop.y,
          rect.width,
          rect.height
        );
        return {
          width: image.width,
          height: image.height,
          opaque: data.every((v, i) => v === (i % 4 === 3 ? 255 : 23)),
        };
      },
      { crop, rect: shapes[0].rect }
    );
    expect(result).toEqual({ width: crop.width, height: crop.height, opaque: true });
    expect(await calls(page, 'paste_clip')).toEqual([]);
  });

  test('screenshots cover 4K export at original resolution without selection handles', async ({
    page,
  }, info) => {
    await page.evaluate(() => (window as any).annotationImage(3840, 2160));
    await page.keyboard.press('Control+e');
    await ready(page);
    await drag(page);
    await page.keyboard.press('4');
    await page.mouse.click(220, 210);
    await page.keyboard.insertText('Review');
    await page.keyboard.press('Enter');
    await page.keyboard.press('Control+s');
    await expect(editor(page)).toHaveCount(0);
    const image = page.locator('aside .img-checkerboard img');
    await expect
      .poll(() => image.evaluate((el: HTMLImageElement) => [el.naturalWidth, el.naturalHeight]))
      .toEqual([3840, 2160]);
    const { at } = (await calls(page, 'save_annotation'))[0].args.document.shapes[1];
    const pixel = await image.evaluate((el: HTMLImageElement, at) => {
      const ctx = document.createElement('canvas').getContext('2d')!;
      ctx.drawImage(el, -Math.round(at.x), -Math.round(at.y));
      return Array.from(ctx.getImageData(0, 0, 1, 1).data);
    }, at);
    expect(pixel).toEqual([255, 255, 255, 255]);
    await image.screenshot({ path: info.outputPath('annotation-4k.png') });
  });

  test('reopens the saved document, cancels a drag, and removes the last mark', async ({
    page,
  }) => {
    await page.keyboard.press('Control+e');
    await ready(page);
    await drag(page);
    await page.keyboard.press('Control+s');
    await expect(editor(page)).toHaveCount(0);
    await page.keyboard.press('Control+e');
    await ready(page);
    await page.mouse.move(250, 220);
    await page.mouse.down();
    await page.mouse.move(380, 260);
    await page.keyboard.press('Escape');
    await page.mouse.up();
    await expect(editor(page)).toBeVisible();
    await page.mouse.click(300, 170);
    await page.keyboard.press('Backspace');
    await page.keyboard.press('Control+s');
    await expect(editor(page)).toHaveCount(0);
    expect(await calls(page, 'remove_annotation')).toHaveLength(1);
    expect(await calls(page, 'save_annotation')).toHaveLength(1);
  });

  test('screenshots cover discard confirmation, keyboard isolation and continuing edits', async ({
    page,
  }, info) => {
    await page.keyboard.press('Control+e');
    await ready(page);
    await expect(editor(page).getByRole('button', { name: 'Undo' })).toHaveCount(1);
    await drag(page);
    const dialog = page.getByRole('alertdialog', { name: 'Discard changes?' });
    const keep = dialog.getByRole('button', { name: 'Keep Editing' });
    await page.keyboard.press('Escape');
    await expect(keep).toBeFocused();
    await page.screenshot({
      path: info.outputPath('annotation-discard.png'),
      animations: 'disabled',
    });
    for (const key of ['2', 'Delete', 'Control+z', 'Control+s', 'Meta+s', 'Control+Enter']) {
      await page.keyboard.press(key);
      await expect(keep).toBeFocused();
    }
    await page.keyboard.press('Escape');
    await expect(dialog).toHaveCount(0);
    await expect(editor(page).getByRole('button', { name: 'Rectangle' })).toHaveAttribute(
      'aria-pressed',
      'true'
    );
    await expect(editor(page).getByRole('button', { name: 'Save' })).toBeEnabled();
    await editor(page).getByRole('button', { name: 'Cancel', exact: true }).click();
    await keep.click();
    await expect(dialog).toHaveCount(0);
    await page.keyboard.press('Escape');
    await expect(keep).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(dialog).toHaveCount(0);
    await page.keyboard.press('2');
    await expect(editor(page).getByRole('button', { name: 'Arrow' })).toHaveAttribute(
      'aria-pressed',
      'true'
    );
    await page.keyboard.press('Escape');
    await dialog.getByRole('button', { name: 'Discard', exact: true }).click();
    await expect(editor(page)).toHaveCount(0);
    await expect(page.getByRole('combobox')).toBeFocused();
    expect(await calls(page, 'save_annotation', 'remove_annotation')).toEqual([]);
    expect(await calls(page, 'paste_clip')).toEqual([]);
  });

  test('unchanged Escape closes directly and blocks input until the exit animation ends', async ({
    page,
  }) => {
    await page.keyboard.press('Control+e');
    await ready(page);
    await editor(page).evaluate((panel) => {
      panel.addEventListener('outrostart', () => {
        const key = new KeyboardEvent('keydown', { key: 'Enter', cancelable: true });
        window.dispatchEvent(key);
        (window as any).blockedDuringExit = panel.hasAttribute('inert') && key.defaultPrevented;
      });
    });
    await page.keyboard.press('Escape');
    await expect(editor(page)).toHaveCount(0);
    expect(await page.evaluate(() => (window as any).blockedDuringExit)).toBe(true);
    await expect(page.getByRole('combobox')).toBeFocused();
    await page.keyboard.press('Control+e');
    await ready(page);
    await drag(page);
    await page.keyboard.press('Control+z');
    await page.keyboard.press('Escape');
    await expect(editor(page)).toHaveCount(0);
    expect(await calls(page, 'save_annotation', 'paste_clip')).toEqual([]);
  });

  test('hiding during confirmation saves pending text and dismisses the dialog', async ({
    page,
  }) => {
    await page.keyboard.press('Control+e');
    await ready(page);
    await page.keyboard.press('4');
    await page.mouse.click(270, 190);
    await editor(page).getByRole('textbox').fill('Pending');
    await editor(page).getByRole('button', { name: 'Cancel' }).click();
    await expect(page.getByRole('alertdialog')).toBeVisible();
    await page.evaluate(() => window.dispatchEvent(new Event('blur')));
    await expect(page.getByRole('alertdialog')).toHaveCount(0);
    await expect(editor(page)).toHaveCount(0);
    expect((await calls(page, 'save_annotation'))[0].args.document.shapes).toMatchObject([
      { type: 'text', text: 'Pending' },
    ]);
  });

  test('Save requires a change, keeps edits and never takes the clip', async ({ page }) => {
    await page.keyboard.press('Control+e');
    await ready(page);
    const save = editor(page).getByRole('button', { name: 'Save', exact: true });
    const actions = editor(page).locator('footer > div:last-child button');
    await expect(actions).toHaveText(['Cancel', 'Save', 'Copy', 'Paste']);
    await page.evaluate(() => {
      const w = window as any;
      w.autoPaste = false;
      w.emitTestEvent('settings-changed');
    });
    await expect(actions).toHaveText(['Cancel', 'Save', 'Paste', 'Copy']);
    await expect(save).toHaveAttribute('title', /^Save · (Ctrl\+|⌘)S$/);
    await expect(save).toBeDisabled();
    await page.keyboard.press('Control+s');
    await drag(page);
    await expect(save).toBeEnabled();
    await page.keyboard.press('Control+z');
    await expect(save).toBeDisabled();
    await page.keyboard.press('4');
    await page.mouse.click(250, 200);
    const input = editor(page).getByRole('textbox');
    await input.fill('discard');
    await input.press('Escape');
    await expect(save).toBeDisabled();
    await page.mouse.click(250, 200);
    await input.fill('keep');
    await input.dispatchEvent('keydown', {
      key: 's',
      ctrlKey: true,
      isComposing: true,
      bubbles: true,
    });
    await expect(input).toBeVisible();
    await save.click();
    await expect(editor(page)).toHaveCount(0);
    await page.keyboard.press('Control+e');
    await ready(page);
    await expect(save).toBeDisabled();
    await drag(page);
    await page.keyboard.press('Escape');
    await page.getByRole('button', { name: 'Discard', exact: true }).click();
    await expect(editor(page)).toHaveCount(0);
    const writes = await calls(page, 'save_annotation', 'remove_annotation', 'paste_clip');
    expect(writes).toHaveLength(1);
    expect(writes[0].args.document.shapes).toMatchObject([{ type: 'text', text: 'keep' }]);
  });

  test('outside drags start on the edge and outside clicks never select or add text', async ({
    page,
  }) => {
    await page.keyboard.press('Control+e');
    await ready(page);
    await drag(page, 3, 100, 190, 185);
    await page.mouse.click(3, 135);
    await page.keyboard.press('Backspace');
    await page.keyboard.press('4');
    await page.mouse.click(3, 135);
    await expect(editor(page).getByRole('textbox')).toHaveCount(0);
    for (const key of ['2', '3', '5', '6']) {
      await page.keyboard.press(key);
      await drag(page, 10, 10, 320, 250);
    }
    await page.keyboard.press('Meta+s');
    await expect(editor(page)).toHaveCount(0);
    const { crop, shapes } = (await calls(page, 'save_annotation'))[0].args.document;
    expect(crop).toMatchObject({ x: 0, y: 0 });
    expect(shapes).toHaveLength(4);
    expect(shapes[0]).toMatchObject({ type: 'rect', rect: { x: 0 } });
    expect(shapes[1].points[0]).toEqual({ x: 0, y: 0 });
    expect(shapes[2].points[0]).toEqual({ x: 0, y: 0 });
    expect(shapes[3]).toMatchObject({ type: 'mask', rect: { x: 0, y: 0 } });
  });

  test('screenshots cover the synced cover warning and save controls', async ({ page }, info) => {
    await page.keyboard.press('Control+e');
    await ready(page);
    await page.keyboard.press('5');
    await expect(editor(page).getByRole('button', { name: 'Cover' })).toHaveAttribute(
      'aria-pressed',
      'true'
    );
    await expect(
      editor(page)
        .getByRole('status')
        .filter({ hasText: /Covers/ })
    ).toHaveCount(0);
    await page.keyboard.press('Escape');
    await expect(editor(page)).toHaveCount(0);
    await page.evaluate(() => {
      const w = window as any;
      w.syncStatus.devices = [{ ...w.peer, connected: false }];
    });
    await page.keyboard.press('Control+e');
    await ready(page);
    const warning = editor(page)
      .getByRole('status')
      .filter({ hasText: /Covers/ });
    await expect(warning).toHaveCount(0);
    await page.keyboard.press('5');
    await expect(warning).toContainText('Other computers keep the original image');
    await drag(page);
    await page.screenshot({ path: info.outputPath('annotation-cover-sync.png') });
    await page.keyboard.press('1');
    await expect(warning).toHaveCount(0);
    await page.evaluate(() => window.dispatchEvent(new Event('blur')));
    await expect(editor(page)).toHaveCount(0);
    expect(await calls(page, 'save_annotation')).toHaveLength(1);
  });

  test('screenshots cover long and short arrows, moving and resizing by the tip', async ({
    page,
  }, info) => {
    await page.keyboard.press('Control+e');
    await ready(page);
    await page.keyboard.press('2');
    await drag(page, 520, 370, 320, 275);
    await drag(page, 365, 207, 330, 207);
    await page.keyboard.press('1');
    const surface = editor(page).locator('canvas').last();
    await page.mouse.move(420, 322);
    await expect(surface).toHaveCSS('cursor', 'move');
    await page.screenshot({ path: info.outputPath('annotation-arrows.png') });
    await drag(page, 420, 322, 420, 352);
    await page.mouse.move(320, 305);
    await expect(surface).toHaveCSS('cursor', 'nwse-resize');
    await page.keyboard.down('Shift');
    await drag(page, 320, 305, 350, 390);
    await page.keyboard.up('Shift');
    await page.mouse.move(350, 400);
    await expect(surface).toHaveCSS('cursor', 'ew-resize');
    await page.keyboard.press('Control+s');
    await expect(editor(page)).toHaveCount(0);
    const { shapes } = (await calls(page, 'save_annotation'))[0].args.document;
    expect(shapes).toHaveLength(2);
    for (const shape of shapes) {
      expect(shape.type).toBe('arrow');
      expect(shape.points).toHaveLength(2);
      expect(shape.points[0].y).toBeCloseTo(shape.points[1].y);
    }
    await page.keyboard.press('Control+e');
    await ready(page);
    await page.mouse.move(420, 400);
    await expect(surface).toHaveCSS('cursor', 'move');
  });

  test('resize handles, crop, text and space take precedence over the drawing cursor', async ({
    page,
  }) => {
    await page.keyboard.press('Control+e');
    await ready(page);
    await drag(page);
    const surface = editor(page).locator('canvas').last();
    const cursor = async (x: number, y: number, name: string) => {
      await page.mouse.move(x, y);
      await expect(surface).toHaveCSS('cursor', name);
    };
    await cursor(200, 170, 'nwse-resize');
    await cursor(400, 170, 'nesw-resize');
    await cursor(300, 170, 'move');
    await page.keyboard.down('Space');
    await expect(surface).toHaveCSS('cursor', 'grab');
    await page.keyboard.up('Space');
    await page.keyboard.press('4');
    await expect(surface).toHaveCSS('cursor', 'move');
    await cursor(300, 200, 'text');
    await page.keyboard.press('6');
    await cursor(300, 170, 'crosshair');
    await drag(page);
    await cursor(300, 170, 'ns-resize');
    await cursor(400, 235, 'ew-resize');
  });

  test('screenshots cover contrasting text outlines while typing and after editing', async ({
    page,
  }, info) => {
    await page.evaluate(() => (window as any).annotationImage(640, 416, true));
    await page.keyboard.press('Control+e');
    await ready(page);
    await page.keyboard.press('4');
    const input = editor(page).getByRole('textbox');
    for (const [i, color] of ['Red', 'Blue', 'Black', 'Yellow'].entries()) {
      await page.mouse.click(305, 194 + i * 45);
      await editor(page).getByRole('button', { name: color, exact: true }).click();
      await input.fill('Review the selected orders');
      await expect(input).toHaveCSS(
        '-webkit-text-stroke-color',
        color === 'Yellow' ? /^rgba\(0, 0, 0, 0\.7/ : 'rgb(255, 255, 255)'
      );
      if (color === 'Yellow')
        await page.screenshot({ path: info.outputPath('annotation-text-input.png') });
      await input.press('Enter');
    }
    await page.mouse.move(330, 205);
    await expect(editor(page).locator('canvas').last()).toHaveCSS('cursor', 'move');
    await page.screenshot({ path: info.outputPath('annotation-text-stroke.png') });
  });

  test('screenshots cover light, dark, pink and 520px toolbar', async ({ page }, info) => {
    await page.keyboard.press('Control+e');
    await ready(page);
    await drag(page, 655, 410, 780, 474);
    await page.keyboard.press('2');
    await drag(page, 530, 515, 685, 482);
    await page.keyboard.press('1');
    await expect(editor(page).getByRole('button', { name: 'Pen', exact: true })).toBeVisible();
    const icons = editor(page).locator('footer > div:first-child svg');
    await expect(icons).toHaveCount(7);
    for (const theme of ['light', 'dark', 'light-pink', 'narrow']) {
      if (theme === 'narrow') await page.setViewportSize({ width: 520, height: 420 });
      else
        await page.evaluate(
          (value) =>
            window.dispatchEvent(new StorageEvent('storage', { key: 'theme', newValue: value })),
          theme
        );
      await page.evaluate(
        () =>
          new Promise<void>((resolve) =>
            requestAnimationFrame(() => requestAnimationFrame(() => resolve()))
          )
      );
      for (const area of [editor(page), editor(page).locator('footer')]) {
        expect(await area.evaluate((el) => el.scrollWidth - el.clientWidth)).toBe(0);
      }
      expect(
        await icons.evaluateAll((nodes) =>
          nodes.every((node) => {
            const style = getComputedStyle(node);
            return style.width === '18px' && style.height === '18px' && style.strokeWidth === '2px';
          })
        )
      ).toBe(true);
      await page.screenshot({ path: info.outputPath('annotation-' + theme + '.png') });
    }
  });
});

test.describe('image text', () => {
  test.use({ deviceScaleFactor: 2 });

  async function agenda(page: Page) {
    const input = page.getByRole('combobox');
    for (let i = 0; i < 9; i++) await input.press('ArrowDown');
    await expect(input).toHaveAttribute('aria-activedescendant', 'clip-item-clip-9');
    return page.locator('aside .img-checkerboard');
  }

  test('drag copies text, then Escape restores image copy before hiding', async ({
    page,
  }, testInfo) => {
    const preview = await agenda(page);
    const words = preview.locator('span');
    await expect(words).toHaveCount(8);
    await expect(words.first()).toHaveCSS('cursor', 'text');
    await expect(preview.getByRole('img')).toHaveAccessibleName(
      'Team meeting Review design notes Review launch dates'
    );
    await words.nth(6).hover();
    await page.mouse.down();
    await words.nth(2).hover({ force: true });
    await page.mouse.up();
    await expect(preview.locator('.selected')).toHaveCount(2);
    await page.screenshot({ path: testInfo.outputPath('image-selected.png') });
    await page.keyboard.press('Meta+c');
    await expect(page.locator('aside footer')).toContainText('Copied');
    expect((await calls(page, 'copy_plain_text'))[0].args.text).toBe(
      'Review  design notes\nReview launch'
    );
    await page.keyboard.press('Escape');
    await expect(preview.locator('.selected')).toHaveCount(0);
    expect(await calls(page, 'hide_quickbar')).toEqual([]);
    await page.keyboard.press('Control+c');
    await expect
      .poll(() => calls(page, 'copy_to_system_clipboard'))
      .toEqual([{ cmd: 'copy_to_system_clipboard', args: { clipId: 'clip-9', action: 'copy' } }]);
    await page.keyboard.press('Escape');
    await expect.poll(() => calls(page, 'hide_quickbar')).toHaveLength(1);
  });

  test('search marks both lines and stays aligned in narrow detail', async ({ page }, testInfo) => {
    const input = page.getByRole('combobox');
    await input.fill('review');
    const preview = page.locator('aside .img-checkerboard');
    const matches = preview.locator('.matched');
    await expect(matches).toHaveCount(2);
    expect((await calls(page, 'get_clip')).some((c) => c.args.id === 'clip-9')).toBe(false);
    expect((await calls(page, 'get_image_text')).some((c) => c.args.id === 'clip-9')).toBe(true);
    await expect(page.locator('#clip-item-clip-9 mark')).toHaveText('Review');
    await page.screenshot({ path: testInfo.outputPath('image-matches.png') });
    await page.setViewportSize({ width: 550, height: 440 });
    await expect(preview).toHaveCount(0);
    await input.press('Control+Shift+I');
    await expect(matches).toHaveCount(2);
    const img = (await preview.locator('img').boundingBox())!;
    const match = (await matches.first().boundingBox())!;
    expect(Math.abs(match.x - img.x - (img.width * 68) / 800)).toBeLessThan(1);
    expect(Math.abs(img.height - (img.width * 520) / 800)).toBeLessThan(1);
    await preview.locator('span').nth(2).dblclick();
    await expect(preview.locator('.selected')).toHaveCount(1);
    for (const theme of ['dark', 'light-pink']) {
      await page.evaluate((newValue) => {
        window.dispatchEvent(new StorageEvent('storage', { key: 'theme', newValue }));
      }, theme);
      await expect(page.locator('html')).toHaveClass(new RegExp(theme));
      const colors = await preview
        .locator('.matched, .selected')
        .evaluateAll((nodes) => nodes.map((node) => getComputedStyle(node).backgroundColor));
      expect(new Set(colors).size).toBe(2);
    }
    await page.keyboard.press('Control+c');
    await expect
      .poll(() => calls(page, 'copy_plain_text'))
      .toEqual([{ cmd: 'copy_plain_text', args: { text: 'Review' } }]);
    await page.keyboard.press('Escape');
    await expect(preview.locator('.selected')).toHaveCount(0);
    await expect(matches).toHaveCount(2);
    await page.keyboard.press('Escape');
    await expect(preview).toHaveCount(0);
    await expect(input).toHaveValue('review');
  });

  test('recognition updates the existing preview and exposes the complete action result', async ({
    page,
  }) => {
    await page.evaluate(() => ((window as any).recognizing = true));
    const preview = await agenda(page);
    await expect
      .poll(async () => (await calls(page, 'get_clip')).some((c) => c.args.id === 'clip-9'))
      .toBe(true);
    const image = await preview.locator('img').elementHandle();
    await expect(preview.locator('span')).toHaveCount(0);
    await page.evaluate(() => {
      const w = window as any;
      w.recognizing = false;
      w.emitTestEvent('image-text-ready', 'clip-9');
    });
    await expect(preview.locator('span')).toHaveCount(8);
    await expect(page.locator('aside footer .featured button')).toHaveText([
      'Annotate',
      'Extract text',
    ]);
    expect(await image.evaluate((el) => el.isConnected)).toBe(true);
    await preview.locator('span').first().dblclick();
    await expect(preview.locator('.selected')).toHaveCount(1);
    await preview.hover({ position: { x: 6, y: 6 } });
    await page.mouse.down();
    await preview.locator('span').last().hover();
    await page.mouse.up();
    await expect(preview.locator('.selected')).toHaveCount(0);
    await page.keyboard.press('Control+k');
    await expect(page.locator('#action-imageText + #action-scan')).toHaveCount(1);
    await page.locator('#action-imageText').click();
    const text = 'Team meeting\nReview  design notes\nReview launch dates';
    await expect(page.locator('aside pre').first()).toHaveText(text);
    await page.keyboard.press('Enter');
    await expect
      .poll(() => calls(page, 'use_draft'))
      .toEqual([{ cmd: 'use_draft', args: { mode: 'default', text } }]);
  });
});

async function showTemplate(page: Page, text: string, clipboard = '') {
  await page.evaluate(
    ([text, clipboard]) => (window as any).loadTemplate(text, clipboard),
    [text, clipboard]
  );
  await page.getByRole('button', { name: /^Favorites/ }).click();
  await expect(page.locator('#clip-item-template')).toBeVisible();
  await page.locator('#quickbar-search').focus();
}

async function keepQuickBarOpen(page: Page) {
  await page.locator('[data-actions] > button').click();
  await page.getByRole('menuitem', { name: 'Keep open' }).click();
  await expect(page.getByRole('button', { name: 'Unpin window' })).toBeVisible();
}

test.describe('Keep open', () => {
  test.use({ userAgent: 'Windows NT 10.0' });

  test('menu, drag regions, unpin and action search', async ({ page }) => {
    const header = page.locator('.qb-header');
    const footer = page.locator('.qb-footer');
    const drag = 'plugin:window|start_dragging';
    await header.click({ position: { x: 24, y: 3 } });
    expect(await calls(page, drag)).toHaveLength(0);
    await keepQuickBarOpen(page);
    await header.click({ position: { x: 24, y: 3 } });
    await footer.click({ position: { x: 24, y: 3 } });
    expect(await calls(page, drag)).toHaveLength(2);
    const unpin = page.getByRole('button', { name: 'Unpin window' });
    await unpin.click();
    await expect(unpin).toHaveCount(0);
    await expect(footer).not.toContainText('PowerPoint');
    expect(await calls(page, 'hide_quickbar')).toHaveLength(0);
    const search = page.getByRole('combobox');
    await search.press('Control+k');
    await expect(page.locator('#action-keepOpen')).toHaveCount(0);
    await page.keyboard.press('Escape');
    await keepQuickBarOpen(page);
    await expect(unpin).toBeVisible();
    await page.getByRole('button', { name: 'Settings and more' }).click();
    await expect(page.locator('#action-keepOpen svg')).toHaveCount(2);
    await page.keyboard.press('Escape');
    await search.press('Escape');
    await expect(unpin).toHaveCount(0);
    await page.evaluate(() => (window as any).emitTestEvent('quickbar-opened'));
    await expect(footer).not.toContainText('PowerPoint');
    await search.press('Enter');
    await expect.poll(() => calls(page, 'paste_clip')).toHaveLength(1);
    expect((await calls(page, 'set_quickbar_keep_open')).map((c) => c.args.enabled)).toEqual([
      true,
      false,
      true,
    ]);
  });

  test('screenshots cover dark and narrow target labels, exit and copy mode', async ({
    page,
  }, info) => {
    await keepQuickBarOpen(page);
    const footer = page.locator('.qb-footer');
    await expect(footer).toContainText('Paste to PowerPoint');
    await page.evaluate(() =>
      window.dispatchEvent(new StorageEvent('storage', { key: 'theme', newValue: 'dark' }))
    );
    await expect(page.locator('html')).toHaveClass(/dark/);
    await page.screenshot({ path: info.outputPath('keep-open-dark.png') });
    const change = (target: string | null) =>
      page.evaluate((name) => {
        const w = window as any;
        w.pasteTarget = name;
        w.emitTestEvent('quickbar-target-changed');
      }, target);
    const long = 'Very long application name '.repeat(5).trim();
    await change(long);
    await page.setViewportSize({ width: 390, height: 480 });
    const label = footer.getByTitle('Paste to ' + long);
    await expect(label).toHaveCSS('text-overflow', 'ellipsis');
    expect(await label.evaluate((el) => el.scrollWidth > el.clientWidth)).toBe(true);
    expect(await footer.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
    await page.screenshot({ path: info.outputPath('keep-open-narrow.png') });
    await change(null);
    await expect(label).toHaveCount(0);
    await page.locator('#quickbar-search').press('Enter');
    await expect(footer).toContainText('Copied. Automatic paste was unavailable');
    await page.evaluate(() => {
      const w = window as any;
      w.autoPaste = false;
      w.emitTestEvent('settings-changed');
    });
    await change('Notes');
    await page.locator('#quickbar-search').press('Enter');
    await expect(footer.locator('[aria-live]')).toHaveText('Copied');
    await expect(footer).not.toContainText('Notes');
    await expect(footer).not.toContainText('Copied');
  });

  test('take preserves selection, order, scroll and search through blur and refocus', async ({
    page,
  }) => {
    await keepQuickBarOpen(page);
    const search = page.getByRole('combobox');
    const grid = page.locator('#clipboard-results');
    const reads = await calls(page, 'get_recent_clips');
    for (let i = 0; i < 20; i++) await search.press('ArrowDown');
    const scroll = await grid.evaluate((el) => el.scrollTop);
    expect(scroll).toBeGreaterThan(0);
    const order = () => grid.getByRole('row').evaluateAll((rows) => rows.map((row) => row.id));
    const before = await order();
    await search.press('Enter');
    await expect.poll(() => calls(page, 'paste_clip')).toHaveLength(1);
    await expect(search).toHaveAttribute('aria-activedescendant', 'clip-item-clip-20');
    expect(await order()).toEqual(before);
    expect(await grid.evaluate((el) => el.scrollTop)).toBe(scroll);
    expect(await calls(page, 'get_recent_clips')).toHaveLength(reads.length);
    await search.fill('many');
    await expect(grid).toHaveAttribute('aria-rowcount', '1000');
    await search.press('ArrowDown');
    const selected = await search.getAttribute('aria-activedescendant');
    await page.locator('[data-actions] > button').focus();
    await page.evaluate(() => {
      window.dispatchEvent(new Event('blur'));
      (window as any).emitTestEvent('quickbar-focus-search');
    });
    await expect(search).toBeFocused();
    await expect(search).toHaveValue('many');
    await expect(search).toHaveAttribute('aria-activedescendant', selected!);
    await search.press('Control+k');
    await page.getByPlaceholder('Search actions').fill('uppercase');
    await page.locator('#action-upper').click();
    await page.keyboard.press('Enter');
    await expect(page.locator('[data-result]')).toHaveCount(0);
    await expect(search).toHaveValue('many');
    await expect(search).toHaveAttribute('aria-activedescendant', selected!);
  });

  test('text and label drafts survive blur and opening settings', async ({ page }) => {
    await keepQuickBarOpen(page);
    await page.getByRole('combobox').press('Control+e');
    const text = page.locator('aside textarea');
    await text.fill('Still editing');
    await page.locator('.qb-footer').getByRole('button', { name: 'Settings and more' }).click();
    await page.locator('#action-settings').click();
    await page.evaluate(() => window.dispatchEvent(new Event('blur')));
    await expect(text).toHaveValue('Still editing');
    await text.press('Escape');
    const row = page.locator('#clip-item-clip-0');
    await row.hover();
    await editRowLabel(page, row);
    const label = row.getByRole('textbox');
    await label.fill('Label in progress');
    await page.evaluate(() => window.dispatchEvent(new Event('blur')));
    await expect(label).toHaveValue('Label in progress');
    expect(await calls(page, 'hide_quickbar', 'update_clip_content', 'set_clip_label')).toEqual([]);
  });

  test('mouse takes preserve rows until reopening, and a sequence dismisses the window', async ({
    page,
  }) => {
    await keepQuickBarOpen(page);
    for (const id of ['clip-1', 'clip-2']) {
      await page.locator('#clip-item-' + id + ' .clip-hit').click();
      await expect(page.locator('[data-active=true]')).toHaveId('clip-item-' + id);
      await expect(page.getByRole('row').first()).toHaveId('clip-item-clip-0');
    }
    expect((await calls(page, 'paste_clip')).map((call) => call.args.id)).toEqual([
      'clip-1',
      'clip-2',
    ]);
    const search = page.getByRole('combobox');
    await search.press('Escape');
    await page.evaluate(() => (window as any).emitTestEvent('quickbar-opened'));
    await expect(page.getByRole('row').first()).toHaveId('clip-item-clip-2');
    await keepQuickBarOpen(page);
    await search.press('Shift+ArrowDown');
    await page.getByRole('button', { name: /Paste in order/ }).click();
    await expect.poll(() => calls(page, 'start_paste_sequence')).toHaveLength(1);
    await expect(page.getByRole('button', { name: 'Unpin window' })).toHaveCount(0);
  });

  test('template fields survive blur and close after use', async ({ page }) => {
    await showTemplate(page, 'Hi {{Name}}');
    await keepQuickBarOpen(page);
    await page.locator('#quickbar-search').press('Enter');
    const field = page.getByRole('textbox', { name: 'Name' });
    await field.fill('Lee');
    await page.evaluate(() => window.dispatchEvent(new Event('blur')));
    await expect(field).toHaveValue('Lee');
    await field.press('Enter');
    await expect(field).toHaveCount(0);
    expect((await calls(page, 'paste_clip'))[0].args.templateText).toBe('Hi Lee');
    await expect(page.getByRole('button', { name: 'Unpin window' })).toBeVisible();
  });
});

test.describe('Linux', () => {
  test.use({ userAgent: 'Linux' });
  test('does not offer Keep open', async ({ page }) => {
    await page.locator('[data-actions] > button').click();
    await expect(page.getByRole('menu')).toBeVisible();
    await expect(page.getByRole('menuitem', { name: 'Keep open' })).toHaveCount(0);
    await page.keyboard.press('Escape');
    await page.getByRole('combobox').press('Control+k');
    await expect(page.locator('#action-delete')).toBeVisible();
    await expect(page.locator('#action-keepOpen')).toHaveCount(0);
  });
});

test('favorite template fields, composition, multiline, escape and dark preview', async ({
  page,
}, testInfo) => {
  await showTemplate(page, 'Hi {{ Name }},\n{{Message}}\nThanks, {{Name}}');
  await expect(page.locator('aside pre span').filter({ hasText: '{{' })).toHaveCount(3);
  await page.keyboard.press('Enter');
  const name = page.getByRole('textbox', { name: 'Name', exact: true });
  const message = page.getByRole('textbox', { name: 'Message', exact: true });
  await expect(name).toBeFocused();
  await expect(page.locator('aside textarea')).toHaveCount(2);
  for (const key of ['Enter', 'Escape']) {
    await name.dispatchEvent('keydown', { key, isComposing: true });
    await expect(name).toBeFocused();
  }
  await name.fill('小叶');
  await name.press('Tab');
  await expect(message).toBeFocused();
  await message.press('Shift+Tab');
  await expect(name).toBeFocused();
  await name.press('Tab');
  await message.fill('收到');
  await message.press('End');
  await message.press('Shift+Enter');
  await page.keyboard.insertText('明天见');
  await expect(message).toHaveValue('收到\n明天见');
  await expect(page.locator('aside p')).toHaveText('Hi 小叶,\n收到\n明天见\nThanks, 小叶');
  await page.evaluate(() =>
    window.dispatchEvent(new StorageEvent('storage', { key: 'theme', newValue: 'dark' }))
  );
  await expect(page.locator('html')).toHaveClass(/dark/);
  await page.screenshot({ path: testInfo.outputPath('template-dark.png') });
  await message.press('Escape');
  await expect(page.locator('#quickbar-search')).toBeFocused();
  await expect(page.locator('#quickbar-search')).toHaveAttribute(
    'aria-activedescendant',
    'clip-item-template'
  );
  expect(await calls(page, 'paste_clip', 'read_clipboard_text', 'hide_quickbar')).toEqual([]);
  await page.keyboard.press('Enter');
  await expect(name).toHaveValue('');
  await name.fill('Lee');
  await name.press('Control+Enter');
  await expect
    .poll(async () => (await calls(page, 'paste_clip'))[0]?.args)
    .toEqual({
      id: 'template',
      mode: 'opposite',
      plain: true,
      templateText: 'Hi Lee,\n\nThanks, Lee',
    });
});

test('automatic template reads clipboard once and skips the editor', async ({ page }) => {
  await showTemplate(page, '{{日期}} {{CLIPBOARD}} / {{剪贴板}}', 'Offer');
  await page.clock.setFixedTime(new Date(2026, 11, 17, 12));
  await page.keyboard.press('Control+1');
  await expect
    .poll(async () => (await calls(page, 'paste_clip'))[0]?.args.templateText)
    .toBe('2026年12月17日 Offer / Offer');
  expect(await calls(page, 'read_clipboard_text')).toHaveLength(1);
  await expect(page.locator('aside textarea')).toHaveCount(0);
});

test('empty clipboard opens a narrow template and accepts manual text', async ({ page }) => {
  await page.setViewportSize({ width: 520, height: 460 });
  await page.clock.setFixedTime(new Date(2026, 11, 17, 12));
  await showTemplate(page, '{{date}}: {{clipboard}}');
  await page.locator('#clip-item-template .clip-hit').first().click();
  const field = page.getByRole('textbox', { name: 'clipboard', exact: true });
  await expect(field).toBeFocused();
  await expect(field).toHaveValue('');
  await expect(page.locator('aside textarea')).toHaveCount(1);
  expect((await page.locator('aside').boundingBox())!.width).toBeGreaterThan(500);
  await field.fill('manual');
  await field.press('Enter');
  await expect
    .poll(async () => (await calls(page, 'paste_clip'))[0]?.args.templateText)
    .toBe('December 17, 2026: manual');
  expect(await calls(page, 'read_clipboard_text')).toHaveLength(1);
});

for (const entry of ['list', 'form', 'actions']) {
  test('literal template from ' + entry, async ({ page }) => {
    await showTemplate(page, '{{name}} {{clipboard}}', 'sample');
    if (entry === 'actions') {
      await page.keyboard.press('Control+k');
      await page.locator('#action-literal').click();
    } else {
      if (entry === 'form') {
        await page.keyboard.press('Enter');
        await expect(page.locator('aside textarea').first()).toBeFocused();
      }
      await page.keyboard.press('Alt+Enter');
    }
    await expect
      .poll(async () => (await calls(page, 'paste_clip'))[0]?.args)
      .toEqual({
        id: 'template',
        plain: true,
        mode: 'default',
      });
    expect(await calls(page, 'read_clipboard_text')).toHaveLength(entry === 'form' ? 1 : 0);
  });
}

for (const entry of ['preview', 'actions', 'menu']) {
  test('template copy from ' + entry, async ({ page }) => {
    await showTemplate(page, '{{Name}}');
    if (entry === 'actions') {
      await page.keyboard.press('Control+k');
      await page.locator('#action-copy').click();
    } else if (entry === 'menu') {
      await page.locator('#clip-item-template').click({ button: 'right' });
      await page.getByRole('menuitem', { name: /^Copy/ }).first().click();
    } else {
      await page.locator('aside').getByRole('button', { name: 'Copy', exact: true }).click();
    }
    const field = page.getByRole('textbox', { name: 'Name', exact: true });
    await expect(field).toBeFocused();
    await field.fill('Kim');
    await field.press('Enter');
    await expect
      .poll(async () => (await calls(page, 'paste_clip'))[0]?.args)
      .toEqual({
        id: 'template',
        plain: true,
        mode: 'opposite',
        templateText: 'Kim',
      });
  });
}

async function expectMenu(page: Page, groups: string[][]) {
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

const take = ['paste', 'copy'];
const save = ['copyFile', 'saveFile', 'sendToPhone'];
const organize = ['pin', 'edit', 'label', 'selectMultiple', 'source'];
for (const [id, groups] of [
  [0, [take, ['split', 'transform'], save, organize, ['delete']]],
  [1, [take, ['open', 'qr'], save, organize, ['delete']]],
  [
    2,
    [
      take,
      ['scan', 'compress'],
      ['copyFile', 'saveFile', 'paths', 'sendToPhone'],
      ['pin', 'annotate', 'label', 'selectMultiple', 'source'],
      ['delete'],
    ],
  ],
  [3, [[...take, 'format'], ['formatJson', 'compactJson'], save, organize, ['delete']]],
  [
    4,
    [
      take,
      ['reveal'],
      ['paths', 'sendToPhone'],
      ['pin', 'label', 'selectMultiple', 'source'],
      ['delete'],
    ],
  ],
] as [number, string[][]][]) {
  test(
    'item action groups for ' + ['multiline text', 'link', 'image', 'JSON', 'files'][id],
    async ({ page }) => {
      await page.locator('#clip-item-clip-' + id + ' .clip-hit').click({ button: 'right' });
      await expectMenu(page, groups);
      await expect(page.locator('#menu-entries button > svg:first-child')).toHaveCount(
        groups.flat().length
      );
    }
  );
}

test('pointer and keyboard share exactly one highlight without focus outlines', async ({
  page,
}) => {
  await page.locator('#clip-item-clip-0 .clip-hit').click({ button: 'right' });
  const menu = page.getByRole('menu');
  await expect(menu).toBeFocused();
  const active = menu.locator('[data-active=true]');
  await expect(active).toHaveCount(0);
  await page.locator('#action-copy').hover();
  await expect(active).toHaveId('action-copy');
  await page.keyboard.press('ArrowDown');
  await expect(active).toHaveId('action-split');
  await expect(menu).toHaveAttribute('aria-activedescendant', 'action-split');
  expect(
    await menu
      .getByRole('menuitem')
      .evaluateAll((nodes) => nodes.every((node) => getComputedStyle(node).outlineStyle === 'none'))
  ).toBe(true);
});

test('screenshots cover the text submenu with arrows, hover and diagonal movement', async ({
  page,
}, info) => {
  await page.keyboard.press('Shift+F10');
  const transform = page.locator('#action-transform');
  await transform.hover();
  const submenu = page.locator('#submenu');
  await expect(submenu).toBeVisible();
  await expect(submenu.getByRole('menuitem')).toHaveText([
    'Remove duplicate lines',
    'Sort lines',
    'Uppercase',
    'Lowercase',
    'Capitalize words',
    'Convert to filename',
  ]);
  await submenu.evaluate((node) =>
    Promise.all(node.getAnimations().map((animation) => animation.finished))
  );
  await page.screenshot({
    path: info.outputPath('quickbar-transform.png'),
    animations: 'disabled',
  });
  const target = (await page.locator('#action-filename').boundingBox())!;
  await page.mouse.move(target.x + target.width / 2, target.y + target.height / 2, { steps: 10 });
  await expect(page.locator('#action-filename')).toHaveAttribute('data-active', 'true');
  await page.keyboard.press('ArrowLeft');
  await expect(submenu).toHaveCount(0);
  await expect(transform).toHaveAttribute('data-active', 'true');
  await page.keyboard.press('ArrowRight');
  await expect(page.locator('#action-unique')).toHaveAttribute('data-active', 'true');
  await page.keyboard.press('Escape');
  await expect(transform).toHaveAttribute('data-active', 'true');
  await page.keyboard.press('Escape');
  await expect(page.getByRole('menu')).toHaveCount(0);
});

test('gear groups window commands and the count has a unit', async ({ page }) => {
  const footer = page.locator('.qb-footer');
  await expect(footer).toContainText(/\d+\+ items/);
  await expect(footer.getByRole('button', { name: 'More', exact: true })).toHaveCount(0);
  const gear = footer.getByRole('button', { name: 'Settings and more' });
  await expect(gear).toHaveAttribute('title', 'Settings and more');
  await gear.click();
  const linux = await page.evaluate(() => /linux/i.test(navigator.userAgent));
  await expectMenu(page, [
    linux ? ['newPinned', 'phone', 'pause'] : ['newPinned', 'phone', 'keepOpen', 'pause'],
    ['delete'],
    ['shortcuts'],
    ['settings'],
  ]);
  await page.locator('#action-shortcuts').click();
  await expect(page.locator('#submenu')).toContainText('More actions');
  await page.keyboard.press('Escape');
  await page.getByRole('menuitem', { name: 'Settings…' }).click();
  await expect.poll(() => calls(page, 'open_settings_window')).toHaveLength(1);
});

test('featured actions and fixed controls follow selection only with the preview hidden', async ({
  page,
}) => {
  const controls = page.locator('.row-actions');
  await page.keyboard.press('ArrowDown');
  await expect(page.locator('aside footer .featured button')).toHaveText(['Open link', 'QR code']);
  await expect(page.locator('aside footer .featured-label:visible')).toHaveCount(2);
  await expect(controls).toHaveCount(0);
  await page.keyboard.press('Control+Shift+i');
  const row = page.locator('#clip-item-clip-1');
  const buttons = row.locator('.row-actions button');
  const labels = ['Open link', 'Show QR code', 'Copy', 'Favorite', 'Delete', 'Item actions'];
  await expect(buttons).toHaveCount(labels.length);
  for (const [index, label] of labels.entries()) {
    await expect(buttons.nth(index)).toHaveAccessibleName(label);
    await expect(buttons.nth(index)).toHaveAttribute('title', label);
  }
  await expect(row.locator('.featured span').first()).toBeVisible();
  await expect(controls).toHaveCount(1);
  await expect(row.locator('.featured svg').first()).toHaveCSS('width', '14px');
  await expect(row.locator('.row-action-btn:not(.featured) svg').first()).toHaveCSS(
    'width',
    '16px'
  );
  await page.setViewportSize({ width: 560, height: 500 });
  await expect(row.locator('.featured span:visible')).toHaveCount(0);
  await expect(row.locator('.featured svg:visible')).toHaveCount(2);
  await expect(row.locator('.featured svg').first()).toHaveCSS('width', '16px');
  await page.keyboard.press('Control+Shift+i');
  await expect(controls).toHaveCount(0);
  await expect(page.locator('aside footer .featured button')).toHaveCount(2);
  await page.keyboard.press('Escape');
  await row.getByRole('button', { name: 'Copy', exact: true }).click();
  await expect(row.getByRole('button', { name: 'Copied' })).toBeVisible();
  await page.keyboard.press('ArrowDown');
  await expect(row.locator('.row-actions')).toHaveCount(0);
  await expect(page.locator('#clip-item-clip-2 .row-actions')).toBeVisible();
  await page.keyboard.press('Shift+ArrowDown');
  await expect(controls).toHaveCount(0);
});

for (const preview of [true, false]) {
  test(
    'loading details preserves fixed button positions with preview ' + preview,
    async ({ page }) => {
      if (!preview) await page.keyboard.press('Control+Shift+i');
      await page.evaluate(() => {
        const w = window as any;
        const invoke = w.__TAURI_INTERNALS__.invoke;
        w.__TAURI_INTERNALS__.invoke = async (cmd: string, args: any) => {
          if (cmd === 'get_clip' && args.id === 'clip-1')
            await new Promise<void>((resolve) => (w.releaseDetail = resolve));
          return invoke(cmd, args);
        };
      });
      await page.keyboard.press('ArrowDown');
      await page.waitForFunction(() => !!(window as any).releaseDetail);
      const bar = page.locator(preview ? 'aside footer' : '.row-actions');
      const copy = bar.getByRole('button', { name: 'Copy', exact: true });
      const qr = bar.getByRole('button', { name: 'Show QR code' });
      await expect(qr).toHaveCount(0);
      await copy.hover();
      const before = await copy.boundingBox();
      await page.evaluate(() => (window as any).releaseDetail());
      await expect(qr).toBeVisible();
      expect(await copy.boundingBox()).toEqual(before);
      await qr.click();
      await expect(page.locator('[data-result=qr]')).toBeVisible();
      await expect(page.locator('.row-actions')).toHaveCount(0);
    }
  );
}

test('copy-only mode puts Paste on the selected row', async ({ page }) => {
  await page.evaluate(() => {
    (window as any).autoPaste = false;
    (window as any).emitTestEvent('settings-changed');
  });
  await page.keyboard.press('Control+Shift+i');
  await page.locator('.row-actions').getByRole('button', { name: 'Paste', exact: true }).click();
  await expect.poll(async () => (await calls(page, 'paste_clip'))[0]?.args.mode).toBe('opposite');
});

for (const preview of [true, false]) {
  test(
    'menu tip highlights the only visible menu button with preview ' + preview,
    async ({ page }) => {
      await page.evaluate(() => localStorage.setItem('learned-firstUse', '3'));
      if (!preview) await page.keyboard.press('Control+Shift+i');
      await page.keyboard.press('ArrowDown');
      await expect(page.locator('.qb-hints')).toContainText('Right-click or click …');
      const highlighted = page.locator('.suggested[aria-haspopup=menu]');
      await expect(highlighted).toHaveCount(1);
      await expect(highlighted).toBeVisible();
      expect(await highlighted.evaluate((node) => !!node.closest('aside'))).toBe(preview);
    }
  );
}

for (const id of [2, 4]) {
  test('drag tip requires a local ' + (id === 2 ? 'image' : 'file'), async ({ page }) => {
    const now = Date.now();
    await page.clock.install({ time: now });
    await page.clock.pauseAt(now + 1000);
    await page.clock.runFor(900);
    await expect(page.locator('.qb-hints')).not.toContainText('Drag this row');
    for (let i = 0; i < id; i++) await page.keyboard.press('ArrowDown');
    await page.clock.runFor(900);
    await expect(page.locator('.qb-hints')).toContainText('Drag this row');
    await page.keyboard.press('ArrowDown');
    await expect(page.locator('.qb-hints')).not.toContainText('Drag this row');
  });
}

test('menu discovery follows the first use tip and points at the preview menu', async ({
  page,
}) => {
  await page.evaluate(() => localStorage.setItem('learned-firstUse', '0'));
  await page.reload();
  const hint = page.locator('.qb-hints');
  await expect(hint).toContainText('Click a row to paste');
  await hint.getByRole('button', { name: 'Got it' }).click();
  await page.evaluate(() => {
    const w = window as any;
    w.emitTestEvent('quickbar-hidden');
  });
  await page.evaluate(() => (window as any).emitTestEvent('quickbar-opened'));
  await expect(hint).toContainText('Right-click or click …');
  await expect(page.locator('aside header .suggested')).toHaveAccessibleName('Item actions');
  await page.locator('aside header .suggested').click();
  await expect(hint).not.toContainText('Right-click');
});

test('result closes on keyboard selection, menu and edit without changing history', async ({
  page,
}) => {
  for (const key of ['ArrowDown', 'Control+k', 'Control+e']) {
    await page.locator('#clip-item-clip-3 .clip-hit').click({ button: 'right' });
    await page.locator('#action-formatJson').click();
    await expect(page.locator('[data-result=formatJson]')).toBeVisible();
    await expect(page.locator('#clipboard-results')).toBeVisible();
    await expect(page.locator('.qb-hints button')).toHaveCount(0);
    await page.keyboard.press(key);
    await expect(page.locator('[data-result]')).toHaveCount(0);
    if (key === 'ArrowDown')
      await expect(page.locator('#clip-item-clip-4')).toHaveAttribute('data-active', 'true');
    else {
      await expect(
        page.locator(key === 'Control+k' ? '#menu-entries' : 'aside textarea')
      ).toBeVisible();
      await page.keyboard.press('Escape');
    }
  }
  expect(await calls(page, 'use_draft', 'paste_clip')).toEqual([]);
});

test('right-click opens the stored link directly with preview hidden', async ({ page }) => {
  await page.getByRole('button', { name: 'Toggle preview' }).click();
  await page.locator('#clip-item-clip-1 .clip-hit').click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Open link' }).click();
  await expect
    .poll(() => calls(page, 'open_clip_url'))
    .toEqual([{ cmd: 'open_clip_url', args: { id: 'clip-1' } }]);
  await expect(page.locator('aside, [role=menu]')).toHaveCount(0);
});

test('row and preview menus match right-click, align to the button and work from the keyboard', async ({
  page,
}) => {
  const row = page.locator('#clip-item-clip-1');
  const menu = page.getByRole('menu');
  const items = menu.getByRole('menuitem');
  await row.locator('.clip-hit').click({ button: 'right' });
  await expect(items).toHaveText([
    /^\s*Paste/,
    /^\s*Copy/,
    'Open link',
    'Show QR code',
    'Copy as file',
    'Save as file',
    'Send to phone',
    /^\s*Favorite/,
    /^\s*Edit content/,
    'Edit label',
    'Select multiple',
    /^\s*From A Very Long/,
    /^\s*Delete/,
  ]);
  await expect(menu.getByRole('separator')).toHaveCount(4);
  const commands = await items.allTextContents();
  await page.keyboard.press('Escape');
  await row.hover();
  for (const container of [page.locator('aside header'), row]) {
    if (container === row) {
      await page.keyboard.press('Control+Shift+i');
      await expect(row.getByRole('button', { name: 'Show QR code' })).toBeVisible();
      await row.evaluate((el) =>
        Promise.all(
          el
            .closest('.qb-body')!
            .getAnimations()
            .map((animation) => animation.finished)
        )
      );
    }
    const button = container.getByRole('button', { name: 'Item actions' });
    const bounds = (await button.boundingBox())!;
    await button.click();
    await expect(button).toHaveAttribute('aria-expanded', 'true');
    await expect(items).toHaveText(commands);
    await expect
      .poll(async () => {
        const box = (await menu.boundingBox())!;
        return Math.abs(box.x + box.width - bounds.x - bounds.width);
      })
      .toBeLessThan(2);
    await menu.evaluate((el) =>
      Promise.all(el.getAnimations({ subtree: true }).map((animation) => animation.finished))
    );
    const box = (await menu.boundingBox())!;
    const fitsBelow = box.y >= bounds.y + bounds.height;
    const keptInWindow = Math.abs(box.y + box.height - (page.viewportSize()!.height - 6)) < 1;
    expect(fitsBelow || keptInWindow).toBe(true);
    await page.keyboard.press('Escape');
  }
  await page.keyboard.press('Shift+F10');
  await page.keyboard.press('ArrowUp');
  await expect(menu).toHaveAttribute('aria-activedescendant', 'action-delete');
  for (let i = 0; i < 3; i++) await page.keyboard.press('ArrowDown');
  await expect(menu).toHaveAttribute('aria-activedescendant', 'action-open');
  await page.keyboard.press('Enter');
  await expect.poll(() => calls(page, 'open_clip_url')).toHaveLength(1);
});

test('QR shows only Done and JSON formatting stays beside the list', async ({ page }) => {
  const link = page.locator('#clip-item-clip-1');
  await link.click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Show QR code' }).click();
  await expect(page.locator('aside svg[role=img]')).toBeVisible();
  await expect(page.locator('aside footer button')).toHaveText([/^Done/]);
  await page.locator('aside footer button').click();
  await expect(link).toHaveAttribute('data-active', 'true');
  await expect(page.getByRole('combobox')).toBeFocused();
  await page.locator('#clip-item-clip-3').hover();
  await page.locator('aside footer').getByRole('button', { name: 'Format JSON' }).click();
  await expect(page.locator('[data-result=formatJson]')).toBeVisible();
  await expect(page.locator('aside pre').first()).toContainText('"autoPaste": true');
  expect(await calls(page, 'use_draft', 'paste_clip')).toEqual([]);
});

test('preview footer opens links, reveals files and splits multiline text directly', async ({
  page,
}) => {
  const bar = page.locator('aside footer');
  await page.locator('#clip-item-clip-1').hover();
  await bar.getByRole('button', { name: 'Open link' }).click();
  await expect
    .poll(() => calls(page, 'open_clip_url'))
    .toEqual([{ cmd: 'open_clip_url', args: { id: 'clip-1' } }]);
  await page.locator('#clip-item-clip-4').hover();
  await bar.getByRole('button', { name: /Reveal in Finder|Show in folder/ }).click();
  await expect
    .poll(() => calls(page, 'reveal_in_folder'))
    .toEqual([
      { cmd: 'reveal_in_folder', args: { paths: ['/tmp/report.pdf', '/tmp/budget.xlsx'] } },
    ]);
  await page.locator('#clip-item-clip-0').hover();
  await bar.getByRole('button', { name: 'Split paste', exact: true }).click();
  await expect(page.getByRole('region', { name: 'Split paste' })).toBeVisible();
  await expect(page.locator('#menu-entries')).toHaveCount(0);
});

test('a narrow preview keeps the featured icon and a menu near the bottom stays in bounds', async ({
  page,
}) => {
  await page.setViewportSize({ width: 620, height: 400 });
  await page.locator('#clip-item-clip-1').hover();
  const open = page.locator('aside footer').getByRole('button', { name: 'Open link' });
  await expect(open).toHaveAttribute('title', 'Open link');
  await expect(open.locator('svg')).toBeVisible();
  await expect(
    page
      .locator('aside footer')
      .getByRole('button', { name: 'Show QR code' })
      .locator('.featured-label')
  ).toBeHidden();
  await page.keyboard.press('Control+Shift+i');
  const row = page.locator('#clip-item-clip-3');
  await row.hover();
  await row.getByRole('button', { name: 'Item actions' }).click();
  const menu = page.getByRole('menu');
  await expect(menu.getByRole('menuitem', { name: 'Format JSON' })).toBeVisible();
  await expect(menu).toBeInViewport({ ratio: 1 });
});

test('only hovering the glyph shows the selection circle and footer shortcuts are plain text', async ({
  page,
}) => {
  const row = page.locator('#clip-item-clip-0');
  await row.hover();
  await expect(row.locator('.clip-check')).toBeHidden();
  await expect(row.locator('.row-actions button')).toHaveCount(0);
  await row.locator('.clip-glyph').hover();
  await expect(row.locator('.clip-check')).toBeVisible();
  const hints = page.locator('.qb-footer [aria-live]');
  await expect(hints).toContainText('More actions');
  await expect(hints.locator('button')).toHaveCount(0);
});

test('the menu starts multiple selection and the second item enables paste in order', async ({
  page,
}) => {
  const bar = page.locator('.qb-filter-bar');
  const sequence = bar.getByRole('button', { name: 'Paste in order' });
  await page.locator('#clip-item-clip-1').click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Select multiple' }).click();
  await expect(page.locator('#clip-item-clip-1')).toHaveAttribute('data-multi', 'true');
  await expect(sequence).toHaveCount(0);
  await page.locator('#clip-item-clip-0 .clip-hit').click();
  await expect(sequence).toBeVisible();
  await bar.getByRole('button', { name: 'More actions' }).click();
  await expect(page.locator('#action-row')).toBeVisible();
  await expect(page.locator('#action-column')).toBeVisible();
  await page.keyboard.press('Escape');
  await sequence.click();
  await expect
    .poll(async () => (await calls(page, 'start_paste_sequence'))[0]?.args.ids)
    .toEqual(['clip-1', 'clip-0']);
});

test.describe('phone', () => {
  async function openPhoneLink(page: Page) {
    await page.getByRole('button', { name: 'Settings and more' }).click();
    await page.getByRole('menuitem', { name: 'Connect phone' }).click();
    const dialog = page.getByRole('dialog', { name: 'Connect phone' });
    await expect(dialog.getByRole('img', { name: 'QR code to connect your phone' })).toBeVisible();
    return dialog;
  }

  function footerPhone(page: Page, name = 'iPhone') {
    return page
      .locator('.qb-footer')
      .getByRole('button', { name: `Connected to ${name}. Click to disconnect` });
  }

  function toast(page: Page, text: string) {
    return page.locator('.qb-toast-pill').filter({ hasText: text });
  }

  test('the gear menu shows a QR code and closing it cancels the code', async ({ page }) => {
    const dialog = await openPhoneLink(page);
    await expect(dialog).toContainText('Scan with your phone camera');
    await expect(dialog.getByRole('status')).toHaveText('Waiting for your phone');
    expect(await calls(page, 'start_phone_link')).toHaveLength(1);
    await page.keyboard.press('Escape');
    await expect(dialog).toHaveCount(0);
    await expect.poll(() => calls(page, 'cancel_phone_link')).toHaveLength(1);
    await expect(page.getByRole('combobox')).toBeFocused();
    await openPhoneLink(page);
    await dialog.getByRole('button', { name: 'Cancel' }).click();
    await expect(dialog).toHaveCount(0);
    await expect.poll(() => calls(page, 'cancel_phone_link')).toHaveLength(2);
    expect(await calls(page, 'start_phone_link')).toHaveLength(2);
  });

  test('hiding QuickBar closes the QR code and cancels it, also while it is created', async ({
    page,
  }) => {
    const dialog = await openPhoneLink(page);
    await page.evaluate(() => (window as any).emitTestEvent('quickbar-hidden'));
    await expect(dialog).toHaveCount(0);
    await expect.poll(() => calls(page, 'cancel_phone_link')).toHaveLength(1);
    await page.evaluate(() => (window as any).emitTestEvent('quickbar-opened'));
    await expect(page.getByRole('row').first()).toBeVisible();
    await expect(dialog).toHaveCount(0);
    await page.evaluate(() => ((window as any).holdPhoneLink = true));
    await page.getByRole('button', { name: 'Settings and more' }).click();
    await page.getByRole('menuitem', { name: 'Connect phone' }).click();
    await expect(dialog.getByRole('status')).toHaveText('Creating QR code…');
    await page.keyboard.press('Escape');
    await expect(dialog).toHaveCount(0);
    expect(await calls(page, 'cancel_phone_link')).toHaveLength(1);
    await page.evaluate(() => (window as any).releasePhoneLink());
    await expect.poll(() => calls(page, 'cancel_phone_link')).toHaveLength(2);
  });

  test('a failed QR code shows the reason and can be retried', async ({ page }) => {
    await page.evaluate(() => ((window as any).phoneLinkError = 'Relay unavailable'));
    await page.getByRole('button', { name: 'Settings and more' }).click();
    await page.getByRole('menuitem', { name: 'Connect phone' }).click();
    const dialog = page.getByRole('dialog', { name: 'Connect phone' });
    await expect(dialog.getByRole('alert')).toHaveText('Couldn’t create the QR code. Try again.');
    await expect(dialog.getByRole('img')).toHaveCount(0);
    await expect(dialog.getByRole('button', { name: 'Close' })).toBeVisible();
    await page.evaluate(() => ((window as any).phoneLinkError = null));
    await dialog.getByRole('button', { name: 'Try again' }).click();
    await expect(dialog.getByRole('img', { name: 'QR code to connect your phone' })).toBeVisible();
    await expect(dialog.getByRole('alert')).toHaveCount(0);
    await page.evaluate(() => (window as any).endPhoneLink());
    await expect(dialog.getByRole('status')).toHaveText('QR code expired');
    await expect(dialog.getByRole('img')).toHaveCount(0);
    await dialog.getByRole('button', { name: 'New QR code' }).click();
    await expect(dialog.getByRole('img', { name: 'QR code to connect your phone' })).toBeVisible();
    expect(await calls(page, 'start_phone_link')).toHaveLength(3);
  });

  test('connecting closes the QR code, shows the phone and clicking it disconnects', async ({
    page,
  }) => {
    const dialog = await openPhoneLink(page);
    await page.evaluate(() => (window as any).connectPhone('iPhone'));
    await expect(dialog).toHaveCount(0);
    await expect(toast(page, 'Connected to iPhone')).toBeVisible();
    await expect(page.getByRole('combobox')).toBeFocused();
    const phone = footerPhone(page);
    await expect(phone).toHaveAttribute('title', 'Connected to iPhone. Click to disconnect');
    expect(await calls(page, 'cancel_phone_link')).toEqual([]);
    await page.getByRole('button', { name: 'Settings and more' }).click();
    await expect(page.getByRole('menuitem', { name: 'Disconnect iPhone' })).toBeVisible();
    await expect(page.getByRole('menuitem', { name: 'Connect phone' })).toHaveCount(0);
    await page.keyboard.press('Escape');
    await phone.click();
    await expect(phone).toHaveCount(0);
    await expect(page.getByRole('alertdialog')).toHaveCount(0);
    expect(await calls(page, 'disconnect_phone')).toHaveLength(1);
    await page.getByRole('button', { name: 'Settings and more' }).click();
    await expect(page.getByRole('menuitem', { name: 'Connect phone' })).toBeVisible();
  });

  test('a phone connected elsewhere appears without a QR code or a message', async ({ page }) => {
    await page.evaluate(() => (window as any).connectPhone('Android'));
    await expect(footerPhone(page, 'Android')).toBeVisible();
    await expect(page.locator('.qb-toast-pill')).toHaveCount(0);
    await page.evaluate(() => (window as any).endPhoneLink());
    await expect(footerPhone(page, 'Android')).toHaveCount(0);
  });

  test('sending without a phone shows the QR code and sends after connecting', async ({ page }) => {
    await page.locator('#clip-item-clip-0 .clip-hit').click({ button: 'right' });
    await page.getByRole('menuitem', { name: 'Send to phone' }).click();
    const dialog = page.getByRole('dialog', { name: 'Connect phone' });
    await expect(dialog).toContainText('This item is sent once it connects.');
    await expect(dialog.getByRole('img', { name: 'QR code to connect your phone' })).toBeVisible();
    expect(await calls(page, 'send_to_phone')).toEqual([]);
    await page.evaluate(() => (window as any).connectPhone('iPhone'));
    await expect(dialog).toHaveCount(0);
    await expect
      .poll(() => calls(page, 'send_to_phone'))
      .toEqual([{ cmd: 'send_to_phone', args: { id: 'clip-0' } }]);
    await expect(toast(page, 'Sent to iPhone')).toBeVisible();
    expect(await calls(page, 'paste_clip', 'cancel_phone_link')).toEqual([]);
  });

  test('closing the QR code drops the item waiting to be sent', async ({ page }) => {
    await page.locator('#clip-item-clip-0 .clip-hit').click({ button: 'right' });
    await page.getByRole('menuitem', { name: 'Send to phone' }).click();
    const dialog = page.getByRole('dialog', { name: 'Connect phone' });
    await expect(dialog.getByRole('img')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(dialog).toHaveCount(0);
    await page.evaluate(() => (window as any).connectPhone('iPhone'));
    await expect(footerPhone(page)).toBeVisible();
    expect(await calls(page, 'send_to_phone')).toEqual([]);
  });

  test('a connected phone gets items directly, from the preview too, and failures explain why', async ({
    page,
  }) => {
    await page.evaluate(() => (window as any).connectPhone('iPhone'));
    await expect(footerPhone(page)).toBeVisible();
    const send = page.locator('aside footer').getByRole('button', { name: 'Send to phone' });
    await expect(page.locator('aside footer .featured button')).toHaveCount(2);
    await expect(send).toBeVisible();
    await page.evaluate(() => ((window as any).holdSend = true));
    await send.click();
    await expect(footerPhone(page)).toHaveCount(0);
    const sending = page
      .locator('.qb-footer')
      .getByRole('button', { name: 'Sending to iPhone. Click to disconnect' });
    await expect(sending.locator('.qb-phone-dot')).toHaveClass(/qb-pulse/);
    await page.evaluate(() => (window as any).finishSend());
    await expect(toast(page, 'Sent to iPhone')).toBeVisible();
    await expect(footerPhone(page).locator('.qb-phone-dot')).not.toHaveClass(/qb-pulse/);
    await expect(page.getByRole('dialog')).toHaveCount(0);
    await page.evaluate(() => ((window as any).holdSend = false));
    for (const [error, message] of [
      ['Phone disconnected', 'Your phone is disconnected. Connect it again.'],
      ['Too large', 'This item is too large to send to your phone.'],
      ['No files', 'This item can’t be sent to your phone.'],
      ['Phone transfer failed', 'Couldn’t send to your phone. Try again.'],
    ]) {
      await page.evaluate((value) => ((window as any).sendError = value), error);
      await page.locator('#clip-item-clip-2 .clip-hit').click({ button: 'right' });
      await page.getByRole('menuitem', { name: 'Send to phone' }).click();
      await expect(toast(page, message)).toBeVisible();
    }
    expect((await calls(page, 'send_to_phone')).map((call) => call.args.id)).toEqual([
      'clip-0',
      'clip-2',
      'clip-2',
      'clip-2',
      'clip-2',
    ]);
    await expect(page.getByRole('dialog')).toHaveCount(0);
  });

  test('records with only folders cannot be sent but single files can', async ({ page }) => {
    await page.evaluate(() => (window as any).loadFolder());
    await expect(page.locator('#clip-item-folder')).toBeVisible();
    await page.locator('#clip-item-folder .clip-hit').click({ button: 'right' });
    await expect(page.locator('#action-paths')).toBeVisible();
    await expect(page.locator('#action-sendToPhone')).toHaveCount(0);
    await page.keyboard.press('Escape');
    await page.locator('#clip-item-clip-8 .clip-hit').click({ button: 'right' });
    await expect(page.locator('#action-paths')).toBeVisible();
    await expect(page.locator('#action-sendToPhone')).toBeVisible();
    await page.keyboard.press('Escape');
    await page.evaluate(() => (window as any).connectPhone('iPhone'));
    await page.locator('#clip-item-folder').hover();
    await expect(page.locator('aside footer .featured button')).toHaveCount(1);
    await expect(
      page.locator('aside footer').getByRole('button', { name: 'Send to phone' })
    ).toHaveCount(0);
  });

  test('screenshots cover the QR code in light, dark and Chinese, and the footer phone', async ({
    page,
  }, info) => {
    const dialog = await openPhoneLink(page);
    await page.screenshot({ path: info.outputPath('phone-qr-light.png'), animations: 'disabled' });
    await page.evaluate(() => {
      localStorage.setItem('theme', 'dark');
      window.dispatchEvent(new StorageEvent('storage', { key: 'theme', newValue: 'dark' }));
    });
    await expect(page.locator('html')).toHaveClass(/dark/);
    await page.screenshot({ path: info.outputPath('phone-qr-dark.png'), animations: 'disabled' });
    await page.keyboard.press('Escape');
    await expect(dialog).toHaveCount(0);
    await page.evaluate(() => {
      localStorage.setItem('theme', 'light');
      window.dispatchEvent(new StorageEvent('storage', { key: 'theme', newValue: 'light' }));
      const w = window as any;
      w.locale = 'zh-CN';
      w.emitTestEvent('settings-changed');
    });
    await expect(page.locator('html')).not.toHaveClass(/dark/);
    await page.locator('#clip-item-clip-0 .clip-hit').click({ button: 'right' });
    await page.getByRole('menuitem', { name: '发到手机' }).click();
    const zh = page.getByRole('dialog', { name: '连接手机' });
    await expect(zh).toContainText('用手机相机扫码，连上后自动发送这条内容');
    await expect(zh.getByRole('img')).toBeVisible();
    await page.setViewportSize({ width: 420, height: 480 });
    await page.screenshot({ path: info.outputPath('phone-qr-zh.png'), animations: 'disabled' });
    await page.setViewportSize({ width: 820, height: 600 });
    await page.evaluate(() => (window as any).connectPhone('iPhone'));
    await expect(zh).toHaveCount(0);
    const phone = page
      .locator('.qb-footer')
      .getByRole('button', { name: '已连接 iPhone，点击断开' });
    await expect(phone).toBeVisible();
    await expect(page.locator('.qb-toast-pill').filter({ hasText: '已发到 iPhone' })).toBeVisible();
    await page.locator('#clip-item-clip-2').hover();
    await expect(
      page.locator('aside footer').getByRole('button', { name: '发到手机' })
    ).toBeVisible();
    await page.screenshot({ path: info.outputPath('phone-footer.png'), animations: 'disabled' });
    await phone.hover();
    await expect(phone).toHaveAttribute('title', '已连接 iPhone，点击断开');
    await page.locator('.qb-footer').screenshot({
      path: info.outputPath('phone-footer-hover.png'),
      animations: 'disabled',
    });
    await page.evaluate(() => {
      localStorage.setItem('theme', 'dark');
      window.dispatchEvent(new StorageEvent('storage', { key: 'theme', newValue: 'dark' }));
    });
    await expect(page.locator('html')).toHaveClass(/dark/);
    await page.mouse.move(10, 10);
    await page.screenshot({
      path: info.outputPath('phone-footer-dark.png'),
      animations: 'disabled',
    });
  });
});
