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

test('both Windows installers are signed for their version and merged into one verified manifest with the Mac update', async t => {
  const directory = await mkdtemp(join(tmpdir(), 'timi-updater-windows-'));
  t.after(() => rm(directory, { recursive: true, force: true }));
  const keyPath = join(directory, 'test.key');
  execFileSync(process.execPath, [resolve('node_modules/@tauri-apps/cli/tauri.js'), 'signer', 'generate', '--ci', '--password', '', '--write-keys', keyPath], { stdio: 'ignore' });
  const publicKey = (await readFile(`${keyPath}.pub`, 'utf8')).trim();
  const environment = { ...process.env, TAURI_SIGNING_PRIVATE_KEY: await readFile(keyPath, 'utf8'), TAURI_SIGNING_PRIVATE_KEY_PASSWORD: '' };
  const x64 = windowsInstallerName('x64');
  const arm64 = windowsInstallerName('arm64');
  assert.equal(x64, 'timi-windows-x64-setup.exe');
  assert.equal(arm64, 'timi-windows-arm64-setup.exe');
  assert.throws(() => windowsInstallerName('ia32'), /Unsupported Windows architecture/);
  const artifacts = { [updateArchiveName]: Buffer.from('mac update'), [x64]: Buffer.from('MZ x64 installer'), [arm64]: Buffer.from('MZ arm64 installer') };
  const signatures = {};
  for (const [name, bytes] of Object.entries(artifacts)) {
    await writeFile(join(directory, name), bytes);
    signatures[name] = await signUpdateArtifact({ file: join(directory, name), version: '1.2.3', publicKey, environment });
  }
  const mac = updateManifest('1.2.3', signatures[updateArchiveName]);
  const intel = windowsUpdateManifest('1.2.3', signatures[x64], 'x64');
  const arm = windowsUpdateManifest('1.2.3', signatures[arm64], 'arm64');
  assert.deepEqual(intel.platforms['windows-x86_64'], { url: `https://github.com/Tynamix/timi/releases/download/v1.2.3/${x64}`, signature: signatures[x64] });
  assert.deepEqual(arm.platforms['windows-aarch64'], { url: `https://github.com/Tynamix/timi/releases/download/v1.2.3/${arm64}`, signature: signatures[arm64] });
  const windows = [intel, arm];
  const merged = mergeUpdateManifests({ mac, windows, version: '1.2.3', publicKey, artifacts });
  assert.deepEqual(Object.keys(merged.platforms), ['darwin-aarch64', 'darwin-x86_64', 'windows-x86_64', 'windows-aarch64']);
  assert.deepEqual(merged, { version: '1.2.3', platforms: { ...mac.platforms, ...intel.platforms, ...arm.platforms } });
  assert.throws(() => mergeUpdateManifests({ mac, windows: [intel], version: '1.2.3', publicKey, artifacts }), /Every Windows architecture/);
  assert.throws(() => mergeUpdateManifests({ mac, windows: [intel, intel], version: '1.2.3', publicKey, artifacts }), /Invalid updater release metadata/);

  // Every half is checked: version, URL, signature and the exact published bytes.
  assert.throws(() => mergeUpdateManifests({ mac, windows: [intel, { ...arm, version: '1.2.2' }], version: '1.2.3', publicKey, artifacts }), /Windows update manifest/);
  assert.throws(() => mergeUpdateManifests({ mac, windows, version: '1.2.3', publicKey, artifacts: { ...artifacts, [arm64]: Buffer.from('MZ tampered') } }), /signature/);
  // An x64 installer signature cannot stand in for the arm64 installer.
  const swapped = windowsUpdateManifest('1.2.3', signatures[x64], 'arm64');
  assert.throws(() => mergeUpdateManifests({ mac, windows: [intel, swapped], version: '1.2.3', publicKey, artifacts }), /signature/);
  const redirected = { ...intel, platforms: { 'windows-x86_64': { ...intel.platforms['windows-x86_64'], url: 'https://example.org/timi.exe' } } };
  assert.throws(() => mergeUpdateManifests({ mac, windows: [redirected, arm], version: '1.2.3', publicKey, artifacts }), /Unexpected update URL/);
  const extra = { ...intel, platforms: { ...intel.platforms, 'windows-i686': intel.platforms['windows-x86_64'] } };
  assert.throws(() => mergeUpdateManifests({ mac, windows: [extra, arm], version: '1.2.3', publicKey, artifacts }), /Unexpected updater platforms/);
  await assert.rejects(signUpdateArtifact({ file: join(directory, x64), version: '1.2.3', publicKey, environment: {} }), /TAURI_SIGNING_PRIVATE_KEY/);
});
