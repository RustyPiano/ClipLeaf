#!/usr/bin/env python3
"""Native smoke test of an already-built app.clipleaf.nativeqa app (macOS only).
Usage: python3 scripts/native-qa/run.py '/absolute/path/ClipLeaf QA.app'
Requires Accessibility permission for the terminal and QA app. See CONTRIBUTING.md.
"""
import json
import os
from pathlib import Path
import plistlib
import sqlite3
import subprocess
import sys
import tempfile
import time

QA = 'app.clipleaf.nativeqa'
TARGET = 'com.apple.TextEdit'

def main():
    if sys.platform != 'darwin': raise RuntimeError('This test requires macOS')
    if len(sys.argv) < 2: raise SystemExit(__doc__)
    storage_only = '--storage-only' in sys.argv
    bundle = Path(sys.argv[1]).resolve()
    info = plistlib.loads((bundle / 'Contents/Info.plist').read_bytes())
    if info.get('CFBundleIdentifier') != QA: raise RuntimeError('Refusing to use the daily ClipLeaf database')
    output = Path(__file__).resolve().parents[2] / 'src-tauri/target/native-qa'
    output.mkdir(parents=True, exist_ok=True)
    work = Path(tempfile.mkdtemp(prefix='run-', dir=output))
    control = work / 'control'
    subprocess.run(['swiftc', str(Path(__file__).resolve().with_name('control.swift')), '-o', str(control)],
                   cwd=work, env={**os.environ, 'TMPDIR': '.'}, check=True)

    def ctl(*args):
        return subprocess.check_output([str(control), *map(str, args)], text=True)

    def wait(check, message):
        until = time.monotonic() + 5
        while time.monotonic() < until:
            if check():
                return
            time.sleep(.05)
        raise AssertionError(message)

    def front(app):
        return 'front=' + app + '\n' in ctl('state')

    def open_quickbar_over(target):
        ctl('key', target, 9, 'cmd', 'shift')
        wait(lambda: ctl('panel', QA).strip() == 'true', 'Global shortcut did not open QuickBar')

    state = ctl('state')
    if 'AX=true' not in state: raise RuntimeError('Grant the terminal Accessibility permission first')
    if any(line.startswith('app ') and not line.startswith(f'app {TARGET} ') for line in state.splitlines()):
        raise RuntimeError('Quit every ClipLeaf instance before running native QA')
    app_data = Path.home() / 'Library/Application Support' / QA
    settings_file = app_data / 'settings.json'
    database = app_data / 'clipleaf.db'
    if app_data.is_symlink(): raise RuntimeError('QA data directory must not be a symlink')
    if settings_file.exists():
        saved = json.loads(settings_file.read_text())
        configured = saved.get('settings', saved)
        if configured.get('customDataPath') or configured.get('custom_data_path'):
            raise RuntimeError('QA must use its default data directory; customDataPath is not allowed')
    receiver = work / f'receiver-{work.name}.rtf'
    os.environ['CLIPLEAF_QA_RECEIVER'] = receiver.name
    receiver.write_text(r'{\rtf1\ansi ClipLeaf native QA target}')
    backup = work / 'clipboard.plist'
    ctl('backup', backup)
    print('Test evidence:', work, flush=True)
    results = []
    started = False
    try:
        ctl('copy', 'CLIPLEAF_QA_START_' + work.name)
        if not storage_only:
            subprocess.run(['open', '-a', 'TextEdit', str(receiver)], check=True)
        subprocess.run(['open', str(bundle)], check=True)
        started = True
        wait(lambda: f'app {QA} ' in ctl('state'), 'QA app did not start')
        wait(database.exists, 'QA database was not created')
        pause_labels = ['Pause Recording', '暂停记录']
        resume_labels = ['Resume Recording', '恢复记录']
        def menu_action(labels):
            items = ctl('tree', QA).splitlines()
            return next((label for label in labels if label in items), None)
        wait(lambda: menu_action(pause_labels + resume_labels), 'Native tray menu did not initialize')
        settings = json.loads(settings_file.read_text())['settings'] if settings_file.exists() else {}
        if not settings.get('onboardingCompleted', True):
            wait(lambda: any(ctl('press', QA, label).strip() == 'true' for label in ['Get started', '开始使用']), 'Onboarding button not found')
            wait(lambda: json.loads(settings_file.read_text())['settings']['onboardingCompleted'], 'Onboarding did not finish')
        if not storage_only and not settings.get('autoPaste', True): raise RuntimeError('QA settings must enable auto-paste')
        if not storage_only and settings.get('globalShortcut', 'CommandOrControl+Shift+V') != 'CommandOrControl+Shift+V': raise RuntimeError('QA shortcut must use the default')
        if settings.get('capturePaused'):
            if ctl('press', QA, menu_action(resume_labels)).strip() != 'true': raise RuntimeError('Resume menu item not found')
            wait(lambda: not json.loads(settings_file.read_text())['settings']['capturePaused'], 'Capture did not resume')
        if not storage_only:
            ctl('focus', TARGET)
            wait(lambda: front(TARGET), 'TextEdit did not become foreground')

        def captured(value):
            with sqlite3.connect(f'file:{database}?mode=ro', uri=True) as conn:
                return conn.execute('SELECT count(*) FROM clips WHERE content=?', (value.encode(),)).fetchone()[0] > 0

        wait(lambda: menu_action(pause_labels), 'Capture was not enabled')
        pause_label = menu_action(pause_labels)
        marker = 'CLIPLEAF_QA_' + work.name
        ctl('copy', marker)
        wait(lambda: captured(marker), 'Initial synthetic text was not captured')
        for index in range(0 if storage_only else 8):
            value = f'CLIPLEAF_QA_{work.name}_MATCH_{index}_中文'
            ctl('copy', value)
            wait(lambda: captured(value), 'Synthetic clipboard text was not captured')
            if index % 2:
                distractor = f'CLIPLEAF_QA_{work.name}_DISTRACTOR_{index}'
                ctl('copy', distractor)
                wait(lambda: captured(distractor), 'Distractor was not captured')
            ctl('focus', TARGET)
            wait(lambda: front(TARGET), 'Wrong target foreground')
            ctl('key', TARGET, 0, 'cmd')
            open_quickbar_over(TARGET)
            if index % 2:
                ctl('search-enter', QA, f'{work.name}_MATCH_{index}')
            else:
                ctl('key', QA, 36)
            wait(lambda: ctl('read-receiver', receiver.name) == value,
                 'TextEdit content mismatch; verify QA Accessibility permission and visible dialogs')
            wait(lambda: front(TARGET), 'Paste did not restore TextEdit focus')
            results.append({'iteration': index, 'search': bool(index % 2), 'passed': True})
            print(results[-1], flush=True)

        if not storage_only:
            series = [f'{marker}_sequence_{n}' for n in [1, 2]]
            for value in reversed(series):
                ctl('copy', value)
                wait(lambda: captured(value), 'Sequence item missing')
            ctl('key', TARGET, 0, 'cmd')
            open_quickbar_over(TARGET)
            ctl('key', QA, 125, 'shift')
            label = '连续粘贴' if settings.get('locale') == 'zh-CN' else 'Paste in order'
            wait(lambda: ctl('press', QA, label).strip() == 'true', 'Sequence action missing')
            wait(lambda: front(TARGET), 'Sequence did not restore TextEdit')
            for value in series:
                ctl('key', TARGET, 9, 'cmd')
                wait(lambda: ctl('read-receiver', receiver.name) == value, 'Sequence order mismatch')
                ctl('key', TARGET, 0, 'cmd')
            ordinary = f'{marker}_ordinary_paste'
            ctl('copy', ordinary)
            wait(lambda: captured(ordinary), 'Ordinary clip missing')
            ctl('key', TARGET, 9, 'cmd')
            wait(lambda: ctl('read-receiver', receiver.name) == ordinary,
                 'Ordinary paste did not resume after the sequence')
            results.append({'pasteSequence': True, 'ordinaryPasteRestored': True})

            modifiers = [] if settings.get('pasteFormat', 'original') == 'original' else ['alt']
            for index, sample in enumerate(('Rich Bold 789', '第一行\nRich Bold 789', 'Rich Bold 789\n')):
                rich = f'{marker}_{index} {sample}'
                ctl('copy-rtf', rich)
                wait(lambda: captured(rich), 'RTF text was not captured')
                distractor = f'{marker}_after_rtf_{index}'
                ctl('copy', distractor)
                wait(lambda: captured(distractor), 'RTF test distractor missing')
                ctl('key', TARGET, 0, 'cmd')
                open_quickbar_over(TARGET)
                ctl('key', QA, 125)
                ctl('key', QA, 36, *modifiers)
                wait(lambda: front(TARGET), 'RTF paste did not restore TextEdit focus')
                wait(lambda: ctl('read-receiver', receiver.name) == rich, f'RTF text changed for {sample!r}')
                ctl('key', TARGET, 1, 'cmd')
                wait(lambda: ctl('check-rtf', receiver, rich).strip() == 'true', f'Bold range lost for {sample!r}')
                results.append({'richTextPaste': True, 'sample': sample})

        for index in range(0 if storage_only else 4):
            paths = [work / f'文件 {index}.txt', work / f'item-{index}.txt']
            for path in paths:
                path.write_text(marker)
            expected = [str(path) for path in paths]
            if ctl('copyfiles', *paths).strip() != 'true':
                raise RuntimeError('Could not write test files')
            wait(lambda: captured(json.dumps(expected, ensure_ascii=False, separators=(',', ':'))), 'File list not captured')
            distractor = f'{marker}_file_test_{index}'
            ctl('copy', distractor)
            wait(lambda: captured(distractor), 'File test distractor missing')
            open_quickbar_over(TARGET)
            ctl('key', QA, 125)
            ctl('key', QA, 36, 'cmd')
            wait(lambda: sorted(json.loads(ctl('readfiles'))) == sorted(expected), 'Restored file paths differ')
            wait(lambda: front(TARGET), 'File copy did not restore target focus')
            results.append({'fileCopy': index, 'passed': True})

        ctl('copyimage')
        def small_image():
            with sqlite3.connect(f'file:{database}?mode=ro', uri=True) as conn:
                return conn.execute("SELECT content = thumbnail FROM clips WHERE content_type='image' ORDER BY timestamp DESC LIMIT 1").fetchone() == (1,)
        wait(small_image, 'Small image thumbnail differs from original PNG')
        results.append({'smallImageReusesOriginal': True})
        before = {line for line in ctl('tree', QA).splitlines() if 'CLIPLEAF_QA_' in line}
        if not before:
            raise RuntimeError('QA entries were not visible in the native menu tree')
        with sqlite3.connect(database) as conn:
            conn.execute('ALTER TABLE clips RENAME TO qa_hidden_clips')
        try:
            if ctl('press', QA, pause_label).strip() != 'true':
                raise RuntimeError('Pause menu item was not available')
            wait(lambda: json.loads(settings_file.read_text())['settings']['capturePaused'], 'Pause did not complete')
            time.sleep(.2)
            after = set(ctl('tree', QA).splitlines())
            if not before <= after:
                raise RuntimeError('Failed DB read replaced the previous tray entries')
        finally:
            with sqlite3.connect(database) as conn:
                conn.execute('ALTER TABLE qa_hidden_clips RENAME TO clips')
        results.append({'trayReadFailurePreservesMenu': True})
        print('PASS:', results, flush=True)
    except Exception as error:
        (work / 'failure.txt').write_text(str(error) + '\n' + ctl('state'))
        raise
    finally:
        (work / 'results.json').write_text(json.dumps(results, ensure_ascii=False, indent=2))
        if started and f'app {QA} ' in ctl('state'):
            ctl('quit', QA)
            wait(lambda: f'app {QA} ' not in ctl('state'), 'QA app still running; clipboard backup retained')
        ctl('restore', backup)
        backup.unlink()
        if not storage_only and front(TARGET):
            ctl('key', TARGET, 1, 'cmd')
            ctl('key', TARGET, 13, 'cmd')
        print('Original clipboard restored; QA app stopped. Evidence:', work, flush=True)

if __name__ == '__main__':
    main()
