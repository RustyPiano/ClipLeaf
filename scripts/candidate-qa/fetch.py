import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

target = '3.0.0-beta.7'
repo = 'RustyPiano/ClipLeaf'
base = f'repos/{repo}/releases/'
if sys.platform == 'linux':
    directory = Path(os.environ['QA']) / 'packages'
    suffixes = ['amd64.AppImage', 'amd64.AppImage.sig']
    versions = ['2.10.5','3.0.0-beta.6',target] if os.environ.get('GITHUB_ACTIONS') else [target]
else:
    assert os.environ['GITHUB_REPOSITORY'] == repo
    assert os.environ['RUNNER_ENVIRONMENT'] == 'github-hosted'
    directory = Path(os.environ['RUNNER_TEMP']) / 'upgrade' / 'packages'
    suffixes = [{'mac-arm': 'aarch64.dmg', 'mac-intel': 'x64.dmg', 'windows': 'x64-setup.exe'}[sys.argv[1]]]
    versions = [sys.argv[2], target]
    assert versions[0] in ('2.10.5', '3.0.0-beta.6')
for version in versions:
    endpoint = '501602461' if version == target else 'tags/v' + version
    release = json.loads(subprocess.check_output(['gh','api',base+endpoint]))
    assert release['tag_name'] == 'v'+version and release['draft'] == (version == target)
    assert release['prerelease'] == ('-beta.' in version)
    folder = directory / version
    folder.mkdir(parents=True,exist_ok=True)
    for suffix in suffixes:
        name = f'ClipLeaf_{version}_{suffix}'
        asset, = [item for item in release['assets'] if item['name']==name and item['state']=='uploaded']
        path = folder / name
        with path.open('wb') as out:
            subprocess.run(['gh','api',base+'assets/'+str(asset['id']),'-H','Accept: application/octet-stream'],stdout=out,check=True)
        assert path.stat().st_size == asset['size'] > 0
        assert 'sha256:' + hashlib.sha256(path.read_bytes()).hexdigest() == asset['digest']
        print('Verified',name,asset['digest'],flush=True)
