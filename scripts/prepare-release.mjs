import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { readFile, writeFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { mergeUpdateManifests, updateArchiveName, windowsInstallerName, windowsManifestName, windowsPlatforms } from './updater.mjs';

// semantic-release has already written the next version to package.json. The
// Windows jobs built and signed one installer per architecture for the same
// version earlier in this workflow; refuse to publish a release without all of
// them, before the long Mac build.
const version = JSON.parse(await readFile('package.json', 'utf8')).version;
const architectures = Object.keys(windowsPlatforms);
const windows = [];
for (const arch of architectures) {
  let manifest;
  try { manifest = JSON.parse(await readFile(`release/${windowsManifestName(arch)}`, 'utf8')); }
  catch { throw new Error(`The signed Windows ${arch} installer is missing. Build it with scripts/package-windows.mjs --signed first.`); }
  if (manifest.version !== version) throw new Error(`The Windows ${arch} installer is for ${manifest.version}, but this release is ${version}.`);
  windows.push(manifest);
}

execFileSync(process.execPath, [fileURLToPath(new URL('package.mjs', import.meta.url)), '--universal', '--signed'], { stdio: 'inherit' });

const configuration = JSON.parse(await readFile('src-tauri/tauri.conf.json', 'utf8'));
const manifest = mergeUpdateManifests({
  mac: JSON.parse(await readFile('release/latest.json', 'utf8')), windows, version,
  publicKey: configuration.plugins.updater.pubkey,
  artifacts: Object.fromEntries(await Promise.all([updateArchiveName, ...architectures.map(windowsInstallerName)]
    .map(async name => [name, await readFile(`release/${name}`)]))),
});
await writeFile('release/latest.json', JSON.stringify(manifest, null, 2) + '\n');
const names = ['timi-mac-universal.dmg', ...architectures.map(windowsInstallerName)];
const sums = await Promise.all(names.map(async name => `${createHash('sha256').update(await readFile(`release/${name}`)).digest('hex')}  ${name}\n`));
await writeFile('release/SHA256SUMS', sums.join(''));
