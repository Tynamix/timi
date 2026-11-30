import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdir, mkdtemp, readFile, readdir, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { analyzeCommits } from '@semantic-release/commit-analyzer';
import { generateNotes } from '@semantic-release/release-notes-generator';
import releaseConfig from '../release.config.mjs';

const logger = { log() {} };

test('VS Code builds the Tauri app before launching LLDB with isolated data', async () => {
  const launch = JSON.parse(await readFile(new URL('../.vscode/launch.json', import.meta.url), 'utf8'));
  const tasks = JSON.parse(await readFile(new URL('../.vscode/tasks.json', import.meta.url), 'utf8'));
  const native = launch.configurations.find(config => config.type === 'lldb' && config.request === 'launch');
  const build = tasks.tasks.find(task => task.label === native.preLaunchTask);
  assert.equal(build.type, 'npm');
  assert.equal(build.script, 'build:native');
  const metadata = JSON.parse(await readFile(new URL('../package.json', import.meta.url), 'utf8'));
  assert.equal(metadata.scripts['build:native'], 'node scripts/cargo.mjs build --manifest-path src-tauri/Cargo.toml');
  assert.equal(tasks.tasks.find(task => build.dependsOn.includes(task.label)).script, 'build');
  assert.equal(native.program, '${workspaceFolder}/src-tauri/target/debug/timi');
  assert.deepEqual(native.args, ['--data-directory=${workspaceFolder}/.cache/vscode-debug']);
});

test('development uses bundled local assets and forwards application arguments through Tauri and Cargo', async () => {
  const script = await readFile(new URL('../scripts/start.mjs', import.meta.url), 'utf8');
  assert.match(script, /'dev', '--no-dev-server', '--no-watch', '--', '--', \.\.\.process\.argv\.slice\(2\)/);
  const metadata = JSON.parse(await readFile(new URL('../package.json', import.meta.url), 'utf8'));
  assert.equal(metadata.scripts.start, 'node scripts/start.mjs');
  assert.ok(metadata.devDependencies['@tauri-apps/cli']);
  assert.ok(metadata.dependencies['@tauri-apps/api']);
  assert.equal(metadata.devDependencies.electron, undefined);
  assert.equal(metadata.devDependencies['@electron/packager'], undefined);
});

test('macOS CI verifies native Rust and JavaScriptCore and installs both release architectures', async () => {
  const workflow = await readFile(new URL('../.github/workflows/verify-and-release.yml', import.meta.url), 'utf8');
  assert.match(workflow, /name: Verify native Tauri and JavaScriptCore integration\n\s+if: runner\.os == 'macOS'\n\s+run: npm run test:native/);
  assert.match(workflow, /targets: aarch64-apple-darwin,x86_64-apple-darwin/);
});

test('releases publish the universal DMG, the Windows installer, both update signatures, manifest and final checksums', () => {
  const [, exec] = releaseConfig.plugins.find(plugin => plugin[0] === '@semantic-release/exec');
  const [, github] = releaseConfig.plugins.find(plugin => plugin[0] === '@semantic-release/github');
  assert.equal(exec.prepareCmd, 'node scripts/prepare-release.mjs');
  assert.deepEqual(github.assets.map(asset => asset.path), ['release/timi-mac-universal.dmg', 'release/timi-mac-universal.app.tar.gz', 'release/timi-mac-universal.app.tar.gz.sig',
    'release/timi-windows-x64-setup.exe', 'release/timi-windows-x64-setup.exe.sig', 'release/timi-windows-arm64-setup.exe', 'release/timi-windows-arm64-setup.exe.sig',
    'release/latest.json', 'release/SHA256SUMS']);
  assert.match(github.releaseBodyTemplate, /timi-mac-universal\.dmg/);
  assert.match(github.releaseBodyTemplate, /notarized by Apple/);
  assert.match(github.releaseBodyTemplate, /timi-windows-x64-setup\.exe/);
  assert.match(github.releaseBodyTemplate, /timi-windows-arm64-setup\.exe/);
  assert.match(github.releaseBodyTemplate, /--ignore-missing -c SHA256SUMS/);
  assert.doesNotMatch(github.releaseBodyTemplate, /\.zip|Open Anyway|ad-hoc/);
});

test('CI verifies Windows and builds the signed installer for the planned version before one combined release', async () => {
  const workflow = await readFile(new URL('../.github/workflows/verify-and-release.yml', import.meta.url), 'utf8');
  const section = name => {
    const start = workflow.indexOf(`\n  ${name}:\n`);
    assert.notEqual(start, -1, name);
    const next = workflow.slice(start + 1).search(/\n  [a-z]+:\n/);
    return workflow.slice(start, next < 0 ? undefined : start + 1 + next);
  };
  assert.match(section('verify'), /os: \[ubuntu-24\.04, macos-15, windows-2025\]/);
  assert.match(section('verify'), /name: Verify the portable engine and Windows integration\n\s+if: runner\.os == 'Windows'\n\s+run: npm run test:native/);
  assert.match(section('plan'), /needs: verify/);
  assert.match(section('plan'), /fetch-depth: 0/);
  assert.match(section('plan'), /run: node scripts\/next-version\.mjs/);
  const windows = section('windows');
  assert.match(windows, /if: needs\.plan\.outputs\.version != ''/);
  assert.match(windows, /VERSION: \$\{\{ needs\.plan\.outputs\.version \}\}\n\s+run: npm version "\$VERSION" --no-git-tag-version --allow-same-version/);
  assert.match(windows, /run: node scripts\/package-windows\.mjs --signed\n\s+env:\n\s+TAURI_SIGNING_PRIVATE_KEY: \$\{\{ secrets\.TAURI_SIGNING_PRIVATE_KEY \}\}/);
  assert.match(windows, /if-no-files-found: error/);
  assert.match(windows, /name: Provide clang for ARM64\n\s+if: matrix\.arch == 'arm64'\n\s+shell: bash/);
  const clang = /name: Provide clang for ARM64[\s\S]*?run: \|\n((?: {10}.*\n)+)/.exec(windows)[1].replace(/^ {10}/gm, '');
  assert.equal(spawnSync('bash', ['-n'], { input: clang, encoding: 'utf8' }).status, 0);
  assert.match(windows, /- \{ arch: x64, runner: windows-2025 \}\n\s+- \{ arch: arm64, runner: windows-11-arm \}/);
  for (const file of ['timi-windows-${{ matrix.arch }}-setup.exe', 'timi-windows-${{ matrix.arch }}-setup.exe.sig', 'latest-windows-${{ matrix.arch }}.json']) assert.ok(windows.includes(`release/${file}\n`), file);
  assert.match(windows, /name: timi-windows-\$\{\{ matrix\.arch \}\}\n/);
  const release = section('release');
  assert.match(release, /needs: \[plan, windows\]/);
  assert.match(release, /uses: actions\/download-artifact@v8\n\s+with:\n\s+pattern: timi-windows-\*\n\s+merge-multiple: true\n\s+path: release\n/);
  assert.ok(release.indexOf('download-artifact') < release.indexOf('run: npm run release'));
});

test('the release planner predicts semantic-release versions from tags and conventional commits', async () => {
  const { nextVersion } = await import('../scripts/next-version.mjs');
  const git = (tags, log) => (...args) => args[0] === 'tag' ? tags.join('\n') : (assert.deepEqual(args.slice(2), tags.length ? ['v1.10.0..HEAD'] : ['HEAD']), log);
  const entry = (hash, message) => `${hash}\x1f${message}\x1e`;
  const tags = ['v1.2.0', 'v1.10.0', 'v1.9.3', 'not-a-version', 'v2.0.0-beta.1'];
  assert.equal(await nextVersion({ git: git(tags, entry('a', 'fix: keep data') + entry('b', 'docs: guide')) }), '1.10.1');
  assert.equal(await nextVersion({ git: git(tags, entry('a', 'feat: windows build') + entry('b', 'Merge pull request #1 from x/y')) }), '1.11.0');
  assert.equal(await nextVersion({ git: git(tags, entry('a', 'fix: storage\n\nBREAKING CHANGE: migrate')) }), '2.0.0');
  assert.equal(await nextVersion({ git: git(tags, entry('a', 'ci: pipeline') + entry('b', 'chore: tidy')) }), '');
  assert.equal(await nextVersion({ git: git(tags, '') }), '');
  assert.equal(await nextVersion({ git: git([], entry('a', 'feat: first')) }), '1.0.0');
});

test('preparing a release refuses to start without the signed Windows installer for the same version', async t => {
  const directory = await mkdtemp(join(tmpdir(), 'timi-prepare-release-'));
  t.after(() => rm(directory, { recursive: true, force: true }));
  const script = new URL('../scripts/prepare-release.mjs', import.meta.url).pathname;
  await writeFile(join(directory, 'package.json'), JSON.stringify({ version: '1.2.3' }));
  const missing = spawnSync(process.execPath, [script], { cwd: directory, encoding: 'utf8' });
  assert.notEqual(missing.status, 0);
  assert.match(missing.stderr, /signed Windows x64 installer is missing/);
  await mkdir(join(directory, 'release'));
  await writeFile(join(directory, 'release', 'latest-windows-x64.json'), JSON.stringify({ version: '1.2.3', platforms: {} }));
  const noArm = spawnSync(process.execPath, [script], { cwd: directory, encoding: 'utf8' });
  assert.notEqual(noArm.status, 0);
  assert.match(noArm.stderr, /signed Windows arm64 installer is missing/);
  await writeFile(join(directory, 'release', 'latest-windows-arm64.json'), JSON.stringify({ version: '1.2.2', platforms: {} }));
  const stale = spawnSync(process.execPath, [script], { cwd: directory, encoding: 'utf8' });
  assert.notEqual(stale.status, 0);
  assert.match(stale.stderr, /Windows arm64 installer is for 1\.2\.2, but this release is 1\.2\.3/);
  assert.deepEqual((await readdir(join(directory, 'release'))).sort(), ['latest-windows-arm64.json', 'latest-windows-x64.json']);
});

test('CI signing validates every secret, delegates keychain setup to the import action and cleans up certificate files', async t => {
  const workflow = await readFile(new URL('../.github/workflows/verify-and-release.yml', import.meta.url), 'utf8');
  const scripts = [...workflow.slice(workflow.indexOf('\n  release:\n')).matchAll(/        run: \|\n((?:          .*(?:\n|$))+)/g)]
    .map(match => match[1].replace(/^          /gm, ''));
  assert.equal(scripts.length, 3);
  assert.match(workflow, /  release:\n[\s\S]*?timeout-minutes: 150\n/);
  for (const script of scripts) {
    const result = spawnSync('bash', ['-n'], { input: script, encoding: 'utf8' });
    assert.equal(result.status, 0, result.stderr);
  }
  assert.match(workflow, /name: Remove signing files\n\s+if: always\(\)/);
  assert.match(workflow, /uses: apple-actions\/import-codesign-certs@v6/);
  assert.match(workflow, /keychain: \$\{\{ runner\.temp \}\}\/timi-signing\n/);
  assert.match(workflow, /keychain-password: \$\{\{ steps\.signing-inputs\.outputs\.keychain-password \}\}/);
  assert.match(workflow, /p12-filepath: \$\{\{ runner\.temp \}\}\/timi-signing\.p12/);
  assert.equal([...workflow.matchAll(/MACOS_SIGNING_KEYCHAIN: \$\{\{ runner\.temp \}\}\/timi-signing\.keychain\n/g)].length, 2);
  assert.match(scripts[0], /openssl rand -base64 32/);
  assert.match(scripts[0], /::add-mask::\$keychain_password/);
  assert.doesNotMatch(scripts.join('\n'), /create-keychain|unlock-keychain|set-key-partition-list|default-keychain|add-trusted-cert|delete-keychain/);
  assert.match(scripts[1], /--keychain "\$keychain"/);
  assert.ok(scripts[1].indexOf('node scripts/signing-check.mjs') < scripts[1].indexOf('notarytool store-credentials'));
  assert.match(scripts[1], /node scripts\/signing-check\.mjs/);
  assert.match(scripts[2], /rm -f "\$RUNNER_TEMP\/timi-signing\.p12" "\$RUNNER_TEMP\/timi-developer-id-g2\.cer"/);
  assert.ok(workflow.indexOf('uses: apple-actions/import-codesign-certs@v6') < workflow.indexOf('node scripts/signing-check.mjs'));
  assert.ok(workflow.indexOf('node scripts/signing-check.mjs') < workflow.indexOf('run: npm run release'));
  const directory = await mkdtemp(join(tmpdir(), 'timi-ci-signing-'));
  t.after(() => rm(directory, { recursive: true, force: true }));
  const secrets = {
    MACOS_CERTIFICATE_P12_BASE64: 'test-certificate',
    MACOS_CERTIFICATE_PASSWORD: 'test-export-password',
    APPLE_ID: 'test@example.invalid',
    APPLE_TEAM_ID: 'A123456789',
    APPLE_APP_SPECIFIC_PASSWORD: 'test-app-password',
    TAURI_SIGNING_PRIVATE_KEY: 'test-update-key',
  };
  for (const missing of Object.keys(secrets)) {
    const environment = { PATH: process.env.PATH, RUNNER_TEMP: directory, ...secrets };
    delete environment[missing];
    const result = spawnSync('bash', ['-c', scripts[0]], { env: environment, encoding: 'utf8' });
    assert.notEqual(result.status, 0, missing);
    assert.match(result.stderr, new RegExp(`Missing ${missing} secret`));
    assert.deepEqual(await readdir(directory), []);
  }
});

test('CI imports the G2 intermediate only when absent and stops before notarization on errors', async () => {
  const workflow = await readFile(new URL('../.github/workflows/verify-and-release.yml', import.meta.url), 'utf8');
  const script = [...workflow.matchAll(/        run: \|\n((?:          .*(?:\n|$))+)/g)]
    .map(match => match[1].replace(/^          /gm, ''))
    .find(script => script.includes('DeveloperIDG2CA.cer'));
  const fingerprint = 'AB'.repeat(32);
  // Run the actual workflow shell with fake external tools; no keychain or Apple service is touched.
  const tools = `
    curl() { return "$FETCH_STATUS"; }
    openssl() {
      printf 'sha256 Fingerprint=%s\\n' '${fingerprint.match(/../g).join(':')}';
      return "$FINGERPRINT_STATUS";
    }
    security() {
      case "$1" in
        find-certificate)
          [[ "$2" == '-a' && "$3" == '-Z' && "$4" == "$MACOS_SIGNING_KEYCHAIN" ]] || return 90
          printf 'SHA-256 hash: %s\\n' "$EXISTING_FINGERPRINT"
          return "$LOOKUP_STATUS"
          ;;
        import)
          [[ "$2" == "$RUNNER_TEMP/timi-developer-id-g2.cer" && "$3" == '-k' && "$4" == "$MACOS_SIGNING_KEYCHAIN" ]] || return 91
          echo import-attempted
          return "$IMPORT_STATUS"
          ;;
        *) return 92 ;;
      esac
    }
    node() { echo signing-checked; }
    xcrun() { echo notarization-prepared; }
  `;
  for (const scenario of [
    { name: 'identical certificate exists', existing: fingerprint, imported: false, status: 0 },
    { name: 'certificate missing', existing: '', imported: true, status: 0 },
    { name: 'different certificate exists', existing: 'CD'.repeat(32), imported: true, status: 0 },
    { name: 'import fails', imported: true, importStatus: 1, status: 1 },
    { name: 'keychain lookup fails', lookupStatus: 1, imported: false, status: 1 },
    { name: 'certificate download fails', fetchStatus: 22, imported: false, status: 22 },
    { name: 'certificate cannot be parsed', fingerprintStatus: 1, imported: false, status: 1 },
  ]) {
    const result = spawnSync('bash', ['-c', `${tools}\n${script}`], {
      env: {
        PATH: process.env.PATH,
        RUNNER_TEMP: '/tmp/timi signing test', MACOS_SIGNING_KEYCHAIN: '/tmp/timi signing test/timi-signing.keychain',
        APPLE_ID: 'test@example.invalid', APPLE_TEAM_ID: 'A123456789', APPLE_APP_SPECIFIC_PASSWORD: 'test-password',
        EXISTING_FINGERPRINT: scenario.existing ?? '', IMPORT_STATUS: String(scenario.importStatus ?? 0),
        LOOKUP_STATUS: String(scenario.lookupStatus ?? 0), FETCH_STATUS: String(scenario.fetchStatus ?? 0),
        FINGERPRINT_STATUS: String(scenario.fingerprintStatus ?? 0),
      },
      encoding: 'utf8',
    });
    assert.equal(result.status, scenario.status, `${scenario.name}: ${result.stderr}`);
    assert.equal(result.stdout.includes('import-attempted'), scenario.imported, scenario.name);
    assert.equal(result.stdout.includes('signing-checked'), scenario.status === 0, scenario.name);
    assert.equal(result.stdout.includes('notarization-prepared'), scenario.status === 0, scenario.name);
  }
});

test('the configured release analyzer handles patch, feature, breaking and non-release commits', async () => {
  const [, config] = releaseConfig.plugins.find(plugin => plugin[0] === '@semantic-release/commit-analyzer');
  for (const [message, expected] of [
    ['fix: preserve paused project', 'patch'],
    ['feat: add weekly overview', 'minor'],
    ['feat!: change storage format', 'major'],
    ['fix: change schema\n\nBREAKING CHANGE: migrate existing storage', 'major'],
    ['docs: describe install', null],
    ['ci: add automation', null],
  ]) {
    assert.equal(await analyzeCommits(config, { cwd: process.cwd(), commits: [{ hash: 'abc', message }], logger }), expected, message);
  }
});

test('release notes include changes and breaking migrations', async () => {
  const [, config] = releaseConfig.plugins.find(plugin => plugin[0] === '@semantic-release/release-notes-generator');
  const notes = await generateNotes(config, {
    cwd: process.cwd(), options: releaseConfig, logger,
    commits: [{ hash: 'a'.repeat(40), message: 'feat!: change storage format\n\nBREAKING CHANGE: migrate existing storage' }],
    lastRelease: { version: '1.0.0', gitTag: 'v1.0.0' },
    nextRelease: { version: '2.0.0', gitTag: 'v2.0.0' },
  });
  assert.match(notes, /change storage format/);
  assert.match(notes, /migrate existing storage/);
});
