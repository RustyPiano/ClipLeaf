import { afterEach, expect, test } from 'bun:test';
import { YAML } from 'bun';
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';

const project = fileURLToPath(new URL('..', import.meta.url));
const temporaryRoot = join(project, 'src-tauri/target');
const gitIntegrationTimeout = 20_000;
const workspaces = [];
const workflow = YAML.parse(
  readFileSync(join(project, '.github/workflows/prepare-release.yml'), 'utf8')
);
const commitStep = workflow.jobs.prepare.steps.find(
  (step) => step.name === 'commit and publish tag after CI'
).run;

function command(cwd, args, version = '1.2.4') {
  const result = spawnSync(args[0], args.slice(1), {
    cwd,
    timeout: 10_000,
    encoding: 'utf8',
    env: {
      ...process.env,
      TMPDIR: cwd,
      PATH: join(cwd, '..', 'bin') + ':' + process.env.PATH,
      GIT_CONFIG_NOSYSTEM: '1',
      GIT_CONFIG_GLOBAL: '/dev/null',
      GIT_TERMINAL_PROMPT: '0',
      VERSION: version,
    },
  });
  if (result.error) throw result.error;
  if (result.signal) throw new Error(`${args.join(' ')} stopped by ${result.signal}`);
  return result;
}

function succeeds(cwd, args, version) {
  const result = command(cwd, args, version);
  expect(result.status, result.stderr || result.stdout).toBe(0);
  return result.stdout.trim();
}

function fixture(version = '1.2.3') {
  mkdirSync(temporaryRoot, { recursive: true });
  const root = mkdtempSync(join(temporaryRoot, 'release-prepare-'));
  workspaces.push(root);
  const repository = join(root, 'repository');
  mkdirSync(join(repository, 'scripts'), { recursive: true });
  mkdirSync(join(repository, 'src-tauri'));
  for (const script of [
    'release.sh',
    'check-versions.sh',
    'version-utils.sh',
    'push-release.sh',
    'require-ci.sh',
  ]) {
    cpSync(join(project, 'scripts', script), join(repository, 'scripts', script));
  }
  for (const file of ['package.json', 'src-tauri/tauri.conf.json']) {
    writeFileSync(
      join(repository, file),
      JSON.stringify({ name: 'clipleaf', version }, null, 2) + '\n'
    );
  }
  writeFileSync(
    join(repository, 'src-tauri/Cargo.toml'),
    `[package]\nname = "clipleaf"\nversion = "${version}"\n`
  );
  writeFileSync(
    join(repository, 'src-tauri/Cargo.lock'),
    `[[package]]\nname = "clipleaf"\nversion = "${version}"\n`
  );
  for (const file of ['README.md', 'README_ZH.md']) {
    writeFileSync(join(repository, file), `ClipLeaf_${version}_aarch64.dmg\n`);
  }
  mkdirSync(join(repository, '.github/release-notes'), { recursive: true });
  writeFileSync(join(repository, '.github/release-notes/1.2.4.md'), '## 修复\n\n- 保存富文本。\n');
  succeeds(repository, ['git', 'init', '-b', 'main']);
  succeeds(repository, ['git', 'config', 'user.name', 'Release Test']);
  succeeds(repository, ['git', 'config', 'user.email', 'release-test@example.invalid']);
  succeeds(repository, ['git', 'add', '.']);
  succeeds(repository, ['git', 'commit', '-m', 'initial']);
  return { root, repository };
}

function remoteFor(root, repository) {
  mkdirSync(join(root, 'bin'));
  writeFileSync(
    join(root, 'bin', 'gh'),
    `#!/usr/bin/env bash
set -eu
[[ "$1" == api && "$2" == *"/actions/workflows/ci.yml/runs?event=push&head_sha=$(git rev-parse HEAD)" ]]
if [[ -f ../ci.json ]]; then
  cat ../ci.json
else
  echo '{"workflow_runs":[{"id":1,"event":"push","head_sha":"'"$(git rev-parse HEAD)"'","head_branch":"main","repository":{"full_name":"test/repo"},"head_repository":{"full_name":"test/repo"},"status":"completed","conclusion":"success","html_url":"https://example.invalid/run"}]}'
fi
`,
    { mode: 0o755 }
  );
  const remote = join(root, 'remote.git');
  succeeds(root, ['git', 'init', '--bare', remote]);
  succeeds(repository, ['git', 'remote', 'add', 'origin', remote]);
  succeeds(repository, ['git', 'push', 'origin', 'main']);
  return remote;
}

afterEach(() => {
  for (const workspace of workspaces.splice(0)) rmSync(workspace, { recursive: true, force: true });
});

test('invalid, older and existing-tag versions leave release files unchanged', () => {
  const { repository } = fixture();
  succeeds(repository, ['git', 'tag', 'v1.2.4']);
  for (const version of [
    '01.2.4',
    '1.02.4',
    '1.2.04',
    'v1.2.4',
    '1.2',
    '1.2.4\n1.2.5',
    '1.2.2',
    '1.1.9',
    '0.99.99',
    '1.2.4',
  ]) {
    const result = command(repository, ['bash', 'scripts/release.sh', version]);
    expect(result.status).not.toBe(0);
    expect(succeeds(repository, ['git', 'status', '--porcelain'])).toBe('');
  }
  expect(command(repository, ['bash', 'scripts/release.sh', '1.2.4']).stderr).toContain(
    'Release 工作流'
  );
});

test('valid same-version reruns preserve notes and manifest consistency', () => {
  const { repository } = fixture();
  succeeds(repository, ['bash', 'scripts/release.sh', '1.2.4']);
  const firstDiff = succeeds(repository, ['git', 'diff']);
  succeeds(repository, ['bash', 'scripts/release.sh', '1.2.4']);
  expect(succeeds(repository, ['git', 'diff'])).toBe(firstDiff);
  expect(readFileSync(join(repository, '.github/release-notes/1.2.4.md'), 'utf8')).toBe(
    '## 修复\n\n- 保存富文本。\n'
  );
  succeeds(repository, ['bash', 'scripts/check-versions.sh', 'v1.2.4']);
  succeeds(repository, ['bash', 'scripts/release.sh', '1.10.0']);
  succeeds(repository, ['bash', 'scripts/check-versions.sh', '1.10.0']);
  for (const file of ['README.md', 'README_ZH.md']) {
    expect(readFileSync(join(repository, file), 'utf8')).toBe('ClipLeaf_1.10.0_aarch64.dmg\n');
  }
});

test('equal malformed manifest versions still fail validation', () => {
  const { repository } = fixture('01.2.3');
  expect(command(repository, ['bash', 'scripts/check-versions.sh']).status).not.toBe(0);
});

test('prepare pushes one release commit and tag without staging unrelated files', () => {
  const { root, repository } = fixture();
  const remote = remoteFor(root, repository);
  succeeds(repository, ['bash', 'scripts/release.sh', '1.2.4']);
  writeFileSync(join(repository, 'unrelated.txt'), '保留本地文件\n');
  succeeds(repository, ['bash', '-euo', 'pipefail', '-c', commitStep]);
  const head = succeeds(repository, ['git', 'rev-parse', 'HEAD']);
  expect(succeeds(remote, ['git', 'rev-parse', 'refs/heads/main'])).toBe(head);
  expect(succeeds(remote, ['git', 'rev-parse', 'refs/tags/v1.2.4'])).toBe(head);
  expect(succeeds(repository, ['git', 'status', '--porcelain'])).toBe('?? unrelated.txt');
  expect(command(repository, ['bash', 'scripts/release.sh', '1.2.4']).status).not.toBe(0);
  expect(workflow.concurrency).toEqual({ group: 'prepare-release', 'cancel-in-progress': false });
}, gitIntegrationTimeout);

test('a competing remote tag prevents the release commit from being pushed', () => {
  const { root, repository } = fixture();
  const remote = remoteFor(root, repository);
  const original = succeeds(remote, ['git', 'rev-parse', 'refs/heads/main']);
  succeeds(repository, ['bash', 'scripts/release.sh', '1.2.4']);
  succeeds(remote, ['git', 'tag', 'v1.2.4', original]);
  expect(command(repository, ['bash', '-euo', 'pipefail', '-c', commitStep]).status).not.toBe(0);
  expect(succeeds(remote, ['git', 'rev-parse', 'refs/heads/main'])).toBe(original);
  expect(succeeds(remote, ['git', 'rev-parse', 'refs/tags/v1.2.4'])).toBe(original);
});

function reportCI(root, sha, change) {
  const run = {
    id: 2,
    event: 'push',
    head_sha: sha,
    head_branch: 'main',
    repository: { full_name: 'test/repo' },
    head_repository: { full_name: 'test/repo' },
    status: 'completed',
    conclusion: 'success',
    html_url: 'https://example.invalid/run',
    ...change,
  };
  writeFileSync(join(root, 'ci.json'), JSON.stringify({ workflow_runs: [run] }));
}

test('release requires completed push CI for the exact commit and a trusted branch', () => {
  const { root, repository } = fixture();
  remoteFor(root, repository);
  const sha = succeeds(repository, ['git', 'rev-parse', 'HEAD']);
  for (const change of [
    { head_sha: 'different' },
    { event: 'pull_request' },
    { head_branch: 'feature' },
    { head_repository: { full_name: 'fork/repo' } },
    { status: 'in_progress', conclusion: null },
  ]) {
    reportCI(root, sha, change);
    expect(command(repository, ['bash', 'scripts/require-ci.sh', sha]).status).toBe(1);
  }
});

for (const conclusion of ['failure', 'cancelled']) {
  test(`CI ${conclusion} blocks the tag until this commit passes`, () => {
    const { root, repository } = fixture();
    const remote = remoteFor(root, repository);
    succeeds(repository, ['bash', 'scripts/release.sh', '1.2.4']);
    succeeds(repository, ['git', 'commit', '-am', 'release']);
    const sha = succeeds(repository, ['git', 'rev-parse', 'HEAD']);
    reportCI(root, sha, { conclusion });
    const push = ['bash', 'scripts/push-release.sh', '1.2.4'];
    const rejected = command(repository, push);
    expect(rejected.status).toBe(1);
    expect(rejected.stdout).toContain(`CI ${conclusion}`);
    expect(succeeds(remote, ['git', 'rev-parse', 'refs/heads/main'])).toBe(sha);
    expect(succeeds(remote, ['git', 'tag'])).toBe('');
    expect(succeeds(repository, ['git', 'tag'])).toBe('');
    reportCI(root, sha, { conclusion: 'success' });
    succeeds(repository, push);
    expect(succeeds(remote, ['git', 'rev-parse', 'refs/tags/v1.2.4'])).toBe(sha);
  }, gitIntegrationTimeout);
}
