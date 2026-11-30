import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdir, mkdtemp, readFile, rm, stat, symlink, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import test from 'node:test';
import { createUpdateArchive, mergeUpdateManifests, signUpdateArtifact, updateArchiveName, updateManifest, verifyUpdateSignature, windowsInstallerName, windowsUpdateManifest } from '../scripts/updater.mjs';

test('the final stapled app is archived, signed for its version and published for both Mac architectures', async t => {
  const directory = await mkdtemp(join(tmpdir(), 'timi-updater-'));
  t.after(() => rm(directory, { recursive: true, force: true }));
  const keyPath = join(directory, 'test.key');
  const cli = resolve('node_modules/.bin/tauri');
  execFileSync(cli, ['signer', 'generate', '--ci', '--password', '', '--write-keys', keyPath], { stdio: 'ignore' });
  const publicKey = (await readFile(`${keyPath}.pub`, 'utf8')).trim();
  const appPath = join(directory, 'timi.app');
  await mkdir(join(appPath, 'Contents', 'MacOS'), { recursive: true });
  await writeFile(join(appPath, 'Contents', 'MacOS', 'timi'), 'signed application', { mode: 0o755 });
  await writeFile(join(appPath, 'Contents', 'stapled-ticket'), 'offline notarization');
  await symlink('MacOS/timi', join(appPath, 'Contents', 'executable-link'));
  const environment = { ...process.env, TAURI_SIGNING_PRIVATE_KEY: await readFile(keyPath, 'utf8'), TAURI_SIGNING_PRIVATE_KEY_PASSWORD: '' };
  const archive = await createUpdateArchive({ appPath, directory, version: '1.2.3', publicKey, environment });
  assert.equal(archive, join(directory, updateArchiveName));
  const manifest = JSON.parse(await readFile(join(directory, 'latest.json'), 'utf8'));
  const signature = (await readFile(`${archive}.sig`, 'utf8')).trim();
  assert.deepEqual(manifest, updateManifest('1.2.3', signature));
  assert.deepEqual(Object.keys(manifest.platforms), ['darwin-aarch64', 'darwin-x86_64']);
  assert.equal(manifest.platforms['darwin-aarch64'].url, `https://github.com/Tynamix/timi/releases/download/v1.2.3/${updateArchiveName}`);
  const extracted = join(directory, 'extracted'); await mkdir(extracted);
  execFileSync('tar', ['-xzf', archive, '-C', extracted]);
  assert.equal(await readFile(join(extracted, 'timi.app/Contents/stapled-ticket'), 'utf8'), 'offline notarization');
  assert.equal((await stat(join(extracted, 'timi.app/Contents/MacOS/timi'))).mode & 0o777, 0o755);
  assert.equal(await readFile(join(extracted, 'timi.app/Contents/executable-link'), 'utf8'), 'signed application');

  const bytes = await readFile(archive);
  assert.doesNotThrow(() => verifyUpdateSignature(bytes, signature, publicKey, '1.2.3'));
  assert.throws(() => verifyUpdateSignature(Buffer.from('tampered app'), signature, publicKey, '1.2.3'), /signature/);
  assert.throws(() => verifyUpdateSignature(bytes, signature, publicKey, '1.2.4'), /signed version/);
  const commentTampered = Buffer.from(Buffer.from(signature, 'base64').toString().replace('version:1.2.3', 'version:1.2.4')).toString('base64');
  assert.throws(() => verifyUpdateSignature(bytes, commentTampered, publicKey, '1.2.4'), /signature/);
  const otherKey = join(directory, 'other.key');
  execFileSync(cli, ['signer', 'generate', '--ci', '--password', '', '--write-keys', otherKey], { stdio: 'ignore' });
  const otherPublicKey = await readFile(`${otherKey}.pub`, 'utf8');
  assert.throws(() => verifyUpdateSignature(bytes, signature, otherPublicKey, '1.2.3'), /signature/);
  await assert.rejects(createUpdateArchive({ appPath, directory, version: '1.2.3', publicKey, environment: {} }), /TAURI_SIGNING_PRIVATE_KEY/);
});

test('the Windows installer is signed for its version and merged into one verified manifest with the Mac update', async t => {
  const directory = await mkdtemp(join(tmpdir(), 'timi-updater-windows-'));
  t.after(() => rm(directory, { recursive: true, force: true }));
  const keyPath = join(directory, 'test.key');
  execFileSync(process.execPath, [resolve('node_modules/@tauri-apps/cli/tauri.js'), 'signer', 'generate', '--ci', '--password', '', '--write-keys', keyPath], { stdio: 'ignore' });
  const publicKey = (await readFile(`${keyPath}.pub`, 'utf8')).trim();
  const environment = { ...process.env, TAURI_SIGNING_PRIVATE_KEY: await readFile(keyPath, 'utf8'), TAURI_SIGNING_PRIVATE_KEY_PASSWORD: '' };
  const artifacts = { [updateArchiveName]: Buffer.from('mac update'), [windowsInstallerName]: Buffer.from('MZ windows installer') };
  const signatures = {};
  for (const [name, bytes] of Object.entries(artifacts)) {
    await writeFile(join(directory, name), bytes);
    signatures[name] = await signUpdateArtifact({ file: join(directory, name), version: '1.2.3', publicKey, environment });
  }
  const mac = updateManifest('1.2.3', signatures[updateArchiveName]);
  const windows = windowsUpdateManifest('1.2.3', signatures[windowsInstallerName]);
  assert.deepEqual(windows.platforms['windows-x86_64'], {
    url: `https://github.com/Tynamix/timi/releases/download/v1.2.3/${windowsInstallerName}`, signature: signatures[windowsInstallerName],
  });
  const merged = mergeUpdateManifests({ mac, windows, version: '1.2.3', publicKey, artifacts });
  assert.deepEqual(Object.keys(merged.platforms), ['darwin-aarch64', 'darwin-x86_64', 'windows-x86_64']);
  assert.deepEqual(merged, { version: '1.2.3', platforms: { ...mac.platforms, ...windows.platforms } });

  // Every half is checked: version, URL, signature and the exact published bytes.
  assert.throws(() => mergeUpdateManifests({ mac, windows: { ...windows, version: '1.2.2' }, version: '1.2.3', publicKey, artifacts }), /Windows update manifest/);
  assert.throws(() => mergeUpdateManifests({ mac, windows, version: '1.2.3', publicKey, artifacts: { ...artifacts, [windowsInstallerName]: Buffer.from('MZ tampered') } }), /signature/);
  const swapped = windowsUpdateManifest('1.2.3', signatures[updateArchiveName]);
  assert.throws(() => mergeUpdateManifests({ mac, windows: swapped, version: '1.2.3', publicKey, artifacts }), /signature/);
  const redirected = { ...windows, platforms: { 'windows-x86_64': { ...windows.platforms['windows-x86_64'], url: 'https://example.org/timi.exe' } } };
  assert.throws(() => mergeUpdateManifests({ mac, windows: redirected, version: '1.2.3', publicKey, artifacts }), /Unexpected update URL/);
  const extra = { ...windows, platforms: { ...windows.platforms, 'windows-aarch64': windows.platforms['windows-x86_64'] } };
  assert.throws(() => mergeUpdateManifests({ mac, windows: extra, version: '1.2.3', publicKey, artifacts }), /Unexpected updater platforms/);
  await assert.rejects(signUpdateArtifact({ file: join(directory, windowsInstallerName), version: '1.2.3', publicKey, environment: {} }), /TAURI_SIGNING_PRIVATE_KEY/);
});
