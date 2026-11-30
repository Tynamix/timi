export default {
  branches: ['main'],
  repositoryUrl: 'https://github.com/Tynamix/timi.git',
  tagFormat: 'v${version}',
  plugins: [
    ['@semantic-release/commit-analyzer', { preset: 'conventionalcommits' }],
    ['@semantic-release/release-notes-generator', { preset: 'conventionalcommits' }],
    // Update package.json and the lockfile in CI before packaging, without
    // publishing to npm or committing generated versions back to main.
    ['@semantic-release/npm', { npmPublish: false }],
    ['@semantic-release/exec', {
      prepareCmd: 'node scripts/prepare-release.mjs',
    }],
    ['@semantic-release/github', {
      assets: [
        { path: 'release/timi-mac-universal.dmg', label: 'timi for macOS (Apple Silicon + Intel)' },
        { path: 'release/timi-mac-universal.app.tar.gz', label: 'Signed in-app update (Apple Silicon + Intel)' },
        { path: 'release/timi-mac-universal.app.tar.gz.sig', label: 'Update signature' },
        { path: 'release/timi-windows-x64-setup.exe', label: 'timi for Windows (x64 installer)' },
        { path: 'release/timi-windows-x64-setup.exe.sig', label: 'Windows x64 update signature' },
        { path: 'release/timi-windows-arm64-setup.exe', label: 'timi for Windows on ARM (arm64 installer)' },
        { path: 'release/timi-windows-arm64-setup.exe.sig', label: 'Windows arm64 update signature' },
        { path: 'release/latest.json', label: 'Update manifest' },
        { path: 'release/SHA256SUMS', label: 'SHA-256 checksums' },
      ],
      releaseBodyTemplate: '<%= nextRelease.notes %>\n\n## Download and install\n### macOS\nDownload **timi-mac-universal.dmg** below, open it and drag **timi** to **Applications**. Eject the disk image and launch timi from Applications. Requires macOS 13 or later; supports Apple Silicon and Intel.\n\nThe app and disk image are Developer ID signed and notarized by Apple, with notarization tickets attached for offline verification. macOS may still ask you to confirm opening an app downloaded from the internet.\n\n### Windows\nDownload **timi-windows-x64-setup.exe** below (or **timi-windows-arm64-setup.exe** for Windows on ARM devices such as Snapdragon laptops) and run it. timi installs for your user account without administrator rights and starts in the notification area of the taskbar. Requires Windows 10 or later (x64) or Windows 11 on ARM.\n\nThe Windows installer is not yet code-signed, so Microsoft Defender SmartScreen may warn about an unrecognized app: choose **More info** → **Run anyway**. In-app updates are verified with timi\'s own update signature on both platforms.\n\nVerify downloads with `shasum -a 256 --ignore-missing -c SHA256SUMS` (macOS) or compare the output of `Get-FileHash` on the installer (PowerShell) with **SHA256SUMS**.',
      successCommentCondition: false,
      failCommentCondition: false,
      releasedLabels: false,
    }],
  ],
};
