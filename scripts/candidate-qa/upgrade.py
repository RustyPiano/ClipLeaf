import json
import os
import shutil
import sqlite3
import subprocess
import sys
import time
from contextlib import closing, contextmanager
from pathlib import Path

source, target, mode = sys.argv[1:]
assert source in ('2.10.5', '3.0.0-beta.6')
assert target == '3.0.0-beta.7'
assert mode in ('default', 'custom')
linux = sys.platform == 'linux'
mac = sys.platform == 'darwin'
identifier = 'app.clipleaf.desktop'
if linux:
    root = Path(os.environ['QA'])
    packages = root / 'packages'
    work = root / f'check-{source}-{mode}-{time.time_ns()}'
    work.mkdir()
    for key, folder in [('HOME', 'home'), ('XDG_DATA_HOME', 'data'), ('XDG_CACHE_HOME', 'cache'), ('XDG_CONFIG_HOME', 'config')]:
        (work / folder).mkdir()
        os.environ[key] = str(work / folder)
    data = work / 'data' / identifier
    logs = data / 'logs'
else:
    assert os.getenv('GITHUB_ACTIONS') == 'true' and os.getenv('RUNNER_ENVIRONMENT') == 'github-hosted'
    work = Path(os.environ['RUNNER_TEMP']) / 'upgrade'
    packages = work / 'packages'
    if mac:
        data = Path.home() / 'Library/Application Support' / identifier
        logs = Path.home() / 'Library/Logs' / identifier
    else:
        assert os.name == 'nt'
        data = Path(os.environ['APPDATA']) / identifier
        logs = Path(os.environ['LOCALAPPDATA']) / identifier / 'logs'
assert not data.exists(), 'Refusing to use existing data'
data.mkdir(parents=True)
store = data / 'settings.json'
settings = dict(locale='en', globalShortcut='CommandOrControl+Shift+J', autoPaste=False,
                onboardingCompleted=True, maxHistoryItems=456, enableAutostart=False,
                autoCheckUpdates=False, shareUsageStats=False)
store.write_text(json.dumps({'settings': settings}), encoding='utf-8')
history = data / 'clipleaf.db'
before = 3 if source == '2.10.5' else 4
markers = ['ClipLeaf history 中文 701', 'ClipLeaf pinned 702', 'ClipLeaf after upgrade 703']
def wait_for(check, name, process, timeout=35):
    until = time.monotonic()+timeout
    while time.monotonic() < until:
        if process.poll() is not None:
            raise RuntimeError(f'Unexpected application exit {process.returncode} at {name}')
        if check():
            return
        time.sleep(.25)
    raise RuntimeError(f'Timed out waiting for {name}')

def install(version):
    folder = packages / version
    if linux:
        return folder / 'squashfs-root/AppRun'
    if mac:
        app = work / 'ClipLeaf.app'
        mount = work / 'mounted'
        subprocess.run(['hdiutil','attach','-nobrowse','-readonly','-mountpoint',str(mount),str(next(folder.glob('*.dmg')))],check=True,timeout=90)
        try:
            if app.exists():
                app.rename(work/'old.app')
            subprocess.run(['ditto',str(mount/'ClipLeaf.app'),str(app)],check=True)
        finally:
            subprocess.run(['hdiutil','detach',str(mount)],check=True)
        return app / 'Contents/MacOS/clipleaf'
    dest = work / 'ClipLeaf'
    subprocess.run([str(next(folder.glob('*.exe'))),'/S','/D='+str(dest)], check=True, timeout=180)
    return dest / 'clipleaf.exe'

def query(db, sql, args=()):
    with closing(sqlite3.connect(db.as_uri()+'?mode=ro',uri=True)) as conn:
        return conn.execute(sql,args).fetchall()

def read_log():
    return ''.join(p.read_text(encoding='utf-8', errors='replace') for p in sorted(logs.glob('*.log')))

@contextmanager
def launch(exe, version, label):
    print('Launching', version, label, flush=True)
    initial = len(read_log())
    transcript=work / (label+'.log')
    with transcript.open('w',encoding='utf-8') as output:
        proc = subprocess.Popen([str(exe)],stdout=output,stderr=subprocess.STDOUT)
        try:
            def ready():
                text=read_log()[initial:]
                return f'ClipLeaf {version} starting' in text and 'Clipboard monitoring started' in text
            wait_for(ready,'start and clipboard monitoring',proc,70)
            assert history.exists()
            time.sleep(1.5)
            yield proc
        except Exception:
            print(read_log()[initial:][-1500:])
            print(transcript.read_text(encoding='utf-8',errors='replace')[-900:])
            raise
        finally:
            if proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=20)
            time.sleep(1)

def copy(proc, value):
    if linux:
        subprocess.run(['xclip','-selection','clipboard','-in'],input=value.encode(),check=True)
    elif mac:
        subprocess.run(['pbcopy'],input=value.encode(),env=dict(os.environ,LC_ALL='en_US.UTF-8'),check=True)
    else:
        subprocess.run(['powershell','-NoProfile','-Command','Set-Clipboard -Value $env:CLIP_SAMPLE'],env=dict(os.environ,CLIP_SAMPLE=value),check=True)
    wait_for(lambda: query(history,'SELECT id FROM clips WHERE content=?',(value.encode(),)), 'clipboard capture '+value,proc)
    print('Captured',value,flush=True)

def check_shortcut(proc):
    if linux:
        offset=len(read_log())
        subprocess.run(['xdotool','key','ctrl+shift+j'], check=True)
        wait_for(lambda:'Global shortcut triggered: CommandOrControl+Shift+J' in read_log()[offset:],'custom shortcut', proc)
        subprocess.run(['xdotool','key','Escape'],check=True)
    values=json.loads(store.read_text(encoding='utf-8'))['settings']
    for key,value in settings.items():
        assert values[key]==value, (key,values[key],value)

def snapshot(db):
    return query(db,'SELECT id,content,content_hash,is_pinned,pin_order,label FROM clips WHERE content IN (?,?) ORDER BY id',tuple(v.encode() for v in markers[:2]))

def verify(db, schema):
    assert query(db,'PRAGMA integrity_check')==[('ok',)]
    assert query(db,'PRAGMA user_version')==[(schema,)]
    assert snapshot(db)==original
    assert query(db,"SELECT count(*) FROM clips_fts WHERE clip_id IN (?,?) AND search_text IS NOT NULL",tuple(row[0] for row in original))==[(2,)]

old=install(source)
with launch(old,source,'initial') as app:
    for marker in markers[:2]:
        copy(app,marker)
    check_shortcut(app)
with closing(sqlite3.connect(history)) as conn:
    with conn:
        assert conn.execute('UPDATE clips SET is_pinned=1,pin_order=1,label=? WHERE content=?',('QA 收藏',markers[1].encode())).rowcount==1
        assert conn.execute('UPDATE clips_fts SET label=? WHERE clip_id=(SELECT id FROM clips WHERE content=?)',('QA 收藏',markers[1].encode())).rowcount==1
    assert conn.execute('PRAGMA wal_checkpoint(TRUNCATE)').fetchone()[0]==0
if mode=='custom':
    folder = work / 'Custom data 中文'
    folder.mkdir()
    history = Path(shutil.move(history, folder / 'clipleaf.db'))
    settings['customDataPath']=str(folder)
    store.write_text(json.dumps({'settings':settings}),encoding='utf-8')
original=snapshot(history)
assert len(original)==2 and sum(row[3] for row in original)==1
with launch(old,source,'baseline') as app:
    verify(history,before)
    check_shortcut(app)
assert not list(history.parent.glob('clipleaf.pre-v4-*.db'))
print('Old database verified, schema',before,mode,flush=True)
if before == 3 and os.name == 'nt':
    shutil.copytree(old.parent, work / 'original')
    old = work / 'original' / old.name
new=install(target)
if before == 3 and mac:
    old = work / 'old.app/Contents/MacOS/clipleaf'
with launch(new,target,'upgrade') as app:
    verify(history,4)
    check_shortcut(app)
    copy(app,markers[2])
backups=list(history.parent.glob('clipleaf.pre-v4-*.db'))
assert len(backups)==(1 if before==3 else 0)
if backups:
    verify(backups[0],3)
    assert not query(backups[0],'SELECT id FROM clips WHERE content=?',(markers[2].encode(),))
    saved=backups[0].read_bytes()
with launch(new,target,'restart') as app:
    verify(history,4)
    check_shortcut(app)
    assert len(query(history,'SELECT id FROM clips WHERE content=?',(markers[2].encode(),)))==1
assert list(history.parent.glob('clipleaf.pre-v4-*.db'))==backups
if backups:
    assert backups[0].read_bytes()==saved
    retained = work / 'retained'
    retained.mkdir()
    for suffix in ['', '-wal', '-shm', '-journal']:
        path = history.with_name(history.name + suffix)
        if path.exists():
            shutil.move(path, retained / path.name)
    shutil.copy2(backups[0], history)
    with launch(old, source, 'restore') as app:
        verify(history, 3)
        check_shortcut(app)
        assert not query(history,'SELECT id FROM clips WHERE content=?',(markers[2].encode(),))
    print('Restored pre-v4 backup with 2.10.5')
print('PASS',sys.platform,source,'to',target,mode,'history, pin, custom settings, clipboard, FTS, integrity, restart, backup count',len(backups))
