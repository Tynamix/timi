import { createHash, createPublicKey, verify } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { readFile, writeFile } from 'node:fs/promises';
import { basename, dirname, join, resolve } from 'node:path';

export const updateArchiveName = 'timi-mac-universal.app.tar.gz';
/** Windows architectures (Node names) and their updater platform keys. */
export const windowsPlatforms = { x64: 'windows-x86_64', arm64: 'windows-aarch64' };
export const windowsInstallerName = arch => {
  if (!windowsPlatforms[arch]) throw new Error(`Unsupported Windows architecture: ${arch}`);
  return `timi-windows-${arch}-setup.exe`;
};
export const windowsManifestName = arch => `latest-windows-${arch}.json`;
const releaseDownload = version => `https://github.com/Tynamix/timi/releases/download/v${version}`;

/** Verify the CLI's Minisign output against the public key shipped in the app.
 * This also catches CI accidentally using a different release key. Runtime
 * verification is performed independently by the official updater plugin. */
export function verifyUpdateSignature(bytes, signature, publicKey, version) {
  const keyLines = Buffer.from(publicKey, 'base64').toString('utf8').trim().split('\n');
  const lines = Buffer.from(signature, 'base64').toString('utf8').trim().split('\n');
  const key = Buffer.from(keyLines[1] ?? '', 'base64');
  const packet = Buffer.from(lines[1] ?? '', 'base64');
  const globalSignature = Buffer.from(lines[3] ?? '', 'base64');
  const comment = lines[2]?.slice('trusted comment: '.length);
  if (key.length !== 42 || packet.length !== 74 || globalSignature.length !== 64
      || packet.subarray(0, 2).toString() !== 'ED' || !packet.subarray(2, 10).equals(key.subarray(2, 10))
      || !lines[2]?.startsWith('trusted comment: ') || !comment?.split('\t').includes(`version:${version}`)) {
    throw new Error('Invalid updater signature or signed version.');
  }
  const publicObject = createPublicKey({ format: 'der', type: 'spki', key: Buffer.concat([
    Buffer.from('302a300506032b6570032100', 'hex'), key.subarray(10),
  ]) });
  if (!verify(null, createHash('blake2b512').update(bytes).digest(), publicObject, packet.subarray(10))
      || !verify(null, Buffer.concat([packet.subarray(10), Buffer.from(comment)]), publicObject, globalSignature)) {
    throw new Error('Updater signature does not match the bundled public key.');
  }
}

export function updateManifest(version, signature) {
  if (!/^\d+\.\d+\.\d+$/.test(version) || !signature.trim()) throw new Error('Invalid updater release metadata.');
  const platform = { url: `${releaseDownload(version)}/${updateArchiveName}`, signature: signature.trim() };
  return { version, platforms: { 'darwin-aarch64': platform, 'darwin-x86_64': platform } };
}

/** One Windows architecture's part of the manifest. The updater downloads the
 * NSIS installer itself. */
export function windowsUpdateManifest(version, signature, arch) {
  if (!/^\d+\.\d+\.\d+$/.test(version) || !signature.trim()) throw new Error('Invalid updater release metadata.');
  return { version, platforms: { [windowsPlatforms[arch]]: { url: `${releaseDownload(version)}/${windowsInstallerName(arch)}`, signature: signature.trim() } } };
}

/** Combine the macOS manifest and one manifest per Windows architecture. Every
 * part is re-verified against the public key shipped in the app before anything
 * is published; a release must contain every supported architecture. */
export function mergeUpdateManifests({ mac, windows, version, publicKey, artifacts }) {
  if (!Array.isArray(windows) || windows.length !== Object.keys(windowsPlatforms).length) throw new Error('Every Windows architecture needs an update manifest.');
  for (const [manifest, name] of [[mac, 'macOS'], ...windows.map(manifest => [manifest, 'Windows'])]) {
    if (manifest?.version !== version) throw new Error(`The ${name} update manifest is not for version ${version}.`);
  }
  const windowsPlatformsFound = Object.assign({}, ...windows.map(manifest => manifest.platforms));
  const expected = { ...updateManifest(version, mac.platforms['darwin-aarch64']?.signature ?? '').platforms,
    ...Object.assign({}, ...Object.entries(windowsPlatforms).map(([arch, key]) =>
      windowsUpdateManifest(version, windowsPlatformsFound[key]?.signature ?? '', arch).platforms)) };
  const platforms = { ...mac.platforms, ...windowsPlatformsFound };
  if (windows.some(manifest => Object.keys(manifest.platforms).length !== 1)) throw new Error('Unexpected updater platforms.');
  if (JSON.stringify(Object.keys(platforms).sort()) !== JSON.stringify(Object.keys(expected).sort())) throw new Error('Unexpected updater platforms.');
  for (const [key, platform] of Object.entries(expected)) {
    if (platforms[key].url !== platform.url) throw new Error(`Unexpected update URL for ${key}.`);
    const name = platform.url.slice(platform.url.lastIndexOf('/') + 1);
    verifyUpdateSignature(artifacts[name], platform.signature, publicKey, version);
  }
  return { version, platforms: expected };
}

/** Sign one update artifact with the release key and verify the result. */
export async function signUpdateArtifact({ file, version, publicKey, environment = process.env }, run = execFileSync) {
  if (!environment.TAURI_SIGNING_PRIVATE_KEY?.trim()) throw new Error('Signed releases require TAURI_SIGNING_PRIVATE_KEY.');
  // Credentials remain in the environment and are never printed or passed as arguments.
  run(process.execPath, [resolve('node_modules/@tauri-apps/cli/tauri.js'), 'signer', 'sign', '--app-version', version, file], {
    stdio: 'ignore', env: { ...environment, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: environment.TAURI_SIGNING_PRIVATE_KEY_PASSWORD ?? '' },
  });
  const signature = (await readFile(`${file}.sig`, 'utf8')).trim();
  verifyUpdateSignature(await readFile(file), signature, publicKey, version);
  return signature;
}

export async function createUpdateArchive({ appPath, directory, version, publicKey, environment = process.env }, run = execFileSync) {
  if (!environment.TAURI_SIGNING_PRIVATE_KEY?.trim()) throw new Error('Signed releases require TAURI_SIGNING_PRIVATE_KEY.');
  const archive = join(directory, updateArchiveName);
  // Archive the final Developer ID signed, notarized and stapled app, never the
  // intermediate ad-hoc Tauri bundle. COPYFILE_DISABLE avoids AppleDouble files.
  run('tar', ['-czf', archive, '-C', dirname(appPath), basename(appPath)], {
    stdio: 'inherit', env: { ...environment, COPYFILE_DISABLE: '1' },
  });
  const signature = await signUpdateArtifact({ file: archive, version, publicKey, environment }, run);
  await writeFile(join(directory, 'latest.json'), JSON.stringify(updateManifest(version, signature), null, 2) + '\n');
  return archive;
}
