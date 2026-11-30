import { execFileSync } from 'node:child_process';
import { copyFile, mkdir, readFile, rm, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { rustEnvironment } from './rust-environment.mjs';
import { signUpdateArtifact, windowsInstallerName, windowsManifestName, windowsUpdateManifest } from './updater.mjs';

if (process.platform !== 'win32') throw new Error('Package the Windows installer on Windows 10 or later.');
// Native builds only: x64 on x64 Windows, arm64 on Windows on ARM.
const arch = process.arch;
const installerName = windowsInstallerName(arch);
const { values: flags } = parseArgs({ options: { signed: { type: 'boolean' } } });
if (flags.signed && !process.env.TAURI_SIGNING_PRIVATE_KEY?.trim()) throw new Error('Signed releases require TAURI_SIGNING_PRIVATE_KEY.');
if (!flags.signed) console.warn('Local development installer: no updater signature. Do not publish this build.');
const metadata = JSON.parse(await readFile('package.json', 'utf8'));
const configuration = JSON.parse(await readFile('src-tauri/tauri.conf.json', 'utf8'));

console.log(`[package] Building the Windows ${arch} installer for ${metadata.version}...`);
const targetDirectory = resolve(process.env.CARGO_TARGET_DIR || 'src-tauri/target');
const bundleDirectory = join(targetDirectory, 'release', 'bundle', 'nsis');
await rm(bundleDirectory, { recursive: true, force: true });
// This pipeline signs the updater artifact itself, with the same verification
// as the macOS archive; keep Tauri from producing a second, unverified one.
execFileSync(process.execPath, [
  resolve('node_modules/@tauri-apps/cli/tauri.js'), 'build', '--bundles', 'nsis', '--config',
  JSON.stringify({ version: metadata.version, bundle: { createUpdaterArtifacts: false } }),
], { stdio: 'inherit', env: { ...rustEnvironment().env, CARGO_TARGET_DIR: targetDirectory } });

const built = join(bundleDirectory, `${configuration.productName}_${metadata.version}_${arch}-setup.exe`);
const installer = resolve('release', installerName);
await mkdir('release', { recursive: true });
await copyFile(built, installer);
const bytes = await readFile(installer);
if (bytes.subarray(0, 2).toString('latin1') !== 'MZ') throw new Error('The NSIS bundle is not a Windows executable.');

if (flags.signed) {
  const signature = await signUpdateArtifact({ file: installer, version: metadata.version, publicKey: configuration.plugins.updater.pubkey });
  await writeFile(resolve('release', windowsManifestName(arch)), JSON.stringify(windowsUpdateManifest(metadata.version, signature, arch), null, 2) + '\n');
}
console.log(installer);
