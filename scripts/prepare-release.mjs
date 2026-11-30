import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { readFile, writeFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { mergeUpdateManifests, updateArchiveName, windowsInstallerName } from './updater.mjs';

// semantic-release has already written the next version to package.json. The
// Windows job built and signed its installer for the same version earlier in
// this workflow; refuse to publish a release without it, before the long Mac build.
const version = JSON.parse(await readFile('package.json', 'utf8')).version;
let windows;
try { windows = JSON.parse(await readFile('release/latest-windows.json', 'utf8')); }
catch { throw new Error('The signed Windows installer is missing. Build it with scripts/package-windows.mjs --signed first.'); }
if (windows.version !== version) throw new Error(`The Windows installer is for ${windows.version}, but this release is ${version}.`);

execFileSync(process.execPath, [fileURLToPath(new URL('package.mjs', import.meta.url)), '--universal', '--signed'], { stdio: 'inherit' });

const configuration = JSON.parse(await readFile('src-tauri/tauri.conf.json', 'utf8'));
const manifest = mergeUpdateManifests({
  mac: JSON.parse(await readFile('release/latest.json', 'utf8')), windows, version,
  publicKey: configuration.plugins.updater.pubkey,
  artifacts: Object.fromEntries(await Promise.all([updateArchiveName, windowsInstallerName]
    .map(async name => [name, await readFile(`release/${name}`)]))),
});
await writeFile('release/latest.json', JSON.stringify(manifest, null, 2) + '\n');
const names = ['timi-mac-universal.dmg', windowsInstallerName];
const sums = await Promise.all(names.map(async name => `${createHash('sha256').update(await readFile(`release/${name}`)).digest('hex')}  ${name}\n`));
await writeFile('release/SHA256SUMS', sums.join(''));
