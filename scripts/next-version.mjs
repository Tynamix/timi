import { execFileSync } from 'node:child_process';
import { appendFile } from 'node:fs/promises';
import { pathToFileURL } from 'node:url';
import { analyzeCommits } from '@semantic-release/commit-analyzer';
import releaseConfig from '../release.config.mjs';

/** The version semantic-release will publish from HEAD, or '' for no release.
 * The Windows installer is built for this version before the macOS release job
 * runs semantic-release; prepare-release.mjs refuses any mismatch. */
export async function nextVersion({ cwd = process.cwd(), git = (...args) => execFileSync('git', args, { cwd, encoding: 'utf8' }) } = {}) {
  const released = git('tag', '--merged', 'HEAD', '--list', 'v*').split('\n')
    .map(tag => /^v(\d+)\.(\d+)\.(\d+)$/.exec(tag.trim())).filter(Boolean)
    .map(match => ({ tag: match[0], parts: match.slice(1).map(Number) }))
    .sort((a, b) => a.parts[0] - b.parts[0] || a.parts[1] - b.parts[1] || a.parts[2] - b.parts[2]);
  const last = released.at(-1);
  const log = git('log', '--format=%H%x1f%B%x1e', ...(last ? [`${last.tag}..HEAD`] : ['HEAD']));
  const commits = log.split('\x1e').map(entry => entry.trim()).filter(Boolean).map(entry => {
    const [hash, message = ''] = entry.split('\x1f');
    return { hash: hash.trim(), message: message.trim() };
  });
  const [, config] = releaseConfig.plugins.find(plugin => plugin[0] === '@semantic-release/commit-analyzer');
  const type = await analyzeCommits(config, { cwd, commits, logger: { log() {} } });
  if (!type) return '';
  if (!last) return '1.0.0';
  const [major, minor, patch] = last.parts;
  return { major: `${major + 1}.0.0`, minor: `${major}.${minor + 1}.0`, patch: `${major}.${minor}.${patch + 1}` }[type];
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const version = await nextVersion();
  console.log(version ? `Next release: ${version}` : 'No release will be published.');
  if (process.env.GITHUB_OUTPUT) await appendFile(process.env.GITHUB_OUTPUT, `version=${version}\n`);
}
