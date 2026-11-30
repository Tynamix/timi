import { spawnSync } from 'node:child_process';

const windows = process.platform === 'win32';
if (process.platform !== 'darwin' && !windows) throw new Error('Native checks require macOS 13 or later with Xcode Command Line Tools, or Windows 10 or later.');
for (const [command, args] of windows ? [
  // The portable engine runs the same engine suite; CI also switches time zones.
  [process.execPath, ['src/native/test-engine.mjs']],
  [process.execPath, ['scripts/cargo.mjs', 'test', '--manifest-path', 'src-tauri/Cargo.toml', '--workspace']],
] : [
  [process.execPath, ['src/native/test-engine.mjs']],
  [process.execPath, ['src/native/test-platform.mjs']],
  [process.execPath, ['scripts/cargo.mjs', 'test', '--manifest-path', 'src-tauri/Cargo.toml']],
]) {
  const result = spawnSync(command, args, { stdio: 'inherit', env: process.env });
  if (result.error) throw result.error;
  if (result.status !== 0) process.exit(result.status ?? 1);
}
console.log(windows ? 'Portable engine/SQLite and Windows Rust checks completed.' : 'Native JavaScriptCore/SQLite, macOS platform/WebKit integration and Rust checks completed.');
console.log('These checks do not automate the full timi UI. Verify tray, focus, sleep/lock, notifications and login manually; see docs/guide.md.');
