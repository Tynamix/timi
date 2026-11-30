<div align="center">

<img src="assets/timi.png" alt="timi app icon" width="104" height="104">

# timi

### Your time. Your Mac. Your business.

A private time tracker for the macOS menu bar and the Windows taskbar. Set your working hours, see what's left today, and decide how time away should count.

**No account. No subscription. No cloud. Just your time.**

[![macOS 13+](https://img.shields.io/badge/macOS-13%2B-214f45?style=flat-square)](https://github.com/Tynamix/timi/releases/latest)
[![Apple Silicon & Intel](https://img.shields.io/badge/Apple_Silicon_%26_Intel-universal-214f45?style=flat-square)](https://github.com/Tynamix/timi/releases/latest)
[![Windows 10+](https://img.shields.io/badge/Windows-10%2B_x64_%26_ARM-214f45?style=flat-square)](https://github.com/Tynamix/timi/releases/latest)
[![MIT license](https://img.shields.io/badge/license-MIT-214f45?style=flat-square)](LICENSE)

**[Download for macOS](https://github.com/Tynamix/timi/releases/latest/download/timi-mac-universal.dmg)** · **[Download for Windows](https://github.com/Tynamix/timi/releases/latest/download/timi-windows-x64-setup.exe)** · [Why timi?](#why-timi) · [Working time targets](#a-working-week-that-fits-you) · [Get started](#get-started) · [Contribute](#contribute)

</div>

<p align="center">
  <img src="docs/images/hero.png" alt="timi showing a project running in the compact tracking window alongside a weekly overview with daily project totals" width="100%">
</p>

timi helps you keep track through the interruptions of a real working day. When you're working without a timer, it reminds you to choose a project. When you step away, lock your Mac, or put it to sleep, it sets that time aside for you to review on return. A meeting can still count as work; a coffee break can stay a break. You decide, and your week stays easy to understand.

## Why timi?

**Step away. Come back. Decide.** During project tracking, timi notices inactivity, screen locking, and sleep. When you return, one question lets you record the time as work on your previous project, record it as a break, or discard it. The question stays above other windows, even when you click elsewhere, until you answer. For inactivity, this covers the entire interval since your last activity. The interval continues until you decide, then your previous project resumes unless you stopped tracking. Time away stays out of your working total until you've classified it.

**A reminder when you forget to start.** It's easy to get straight into work and forget the timer. After 10 minutes of active use without tracking, timi offers to start a project, remind you later, or begin a break. Tracking starts from your choice; missing time can be added separately. You can adjust the reminder and inactivity thresholds independently, and manual breaks suppress both reminders.

**Private by design.** Your records stay on your Mac, and the installed app works entirely offline. There are no accounts, analytics, or synchronization services. To detect inactivity, timi reads how long your Mac has been idle; it never reads what you type or which apps you use.

**Updates when you choose.** Release builds check GitHub for a newer version after startup and every six hours. An **↑** beside the menu-bar timer signals an available update. Choose **Update and restart** directly in the tracking window, weekly overview or menu-bar menu; Settings also offers manual checks. Updates are signed and verified; timi saves your time records before restarting and starts untracked. Tracking works without internet. Versions without the updater need one manual installation first.

**Your working week, on your terms.** Set a different target for each weekday, including shorter days and days off. See time worked or time remaining in the menu bar, and optionally get a macOS notification when your daily or weekly target is reached. Reaching a target keeps the timer running; you choose when to stop.

**Small enough to stay out of your way.** Your daily timer sits in the menu bar, with no permanent Dock icon. Type a project and press Enter to start or switch. Pause for a break, Play to continue, Stop when you're done. Every launch starts untracked, so opening the app never starts the clock for you.

**Room to fix a real day.** Add missing time, reassign an entry to the right project, or split it between tasks. Work and breaks stay separate in your weekly overview. Rename or archive projects without losing their history.

## A closer look

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/images/tracking.png" alt="Tracking Development with 5 hours 40 minutes worked toward a 6-hour daily target, project suggestions, and Pause and Stop controls" width="100%">
      <br><strong>Pick a project. Get back to work.</strong><br>
      Keyboard-friendly entry, project suggestions, and today's progress toward your target in one compact window.
    </td>
    <td width="50%" valign="top">
      <img src="docs/images/idle.png" alt="An 18-minute absence awaiting a choice: record as work, record as a break, or discard" width="100%">
      <br><strong>Back from a meeting or a coffee break?</strong><br>
      After inactivity, screen lock, or sleep, choose work, break, or discard for the whole interval.
    </td>
  </tr>
</table>

### Your week, at a glance

Daily totals by project, breaks shown separately, and individual records when you want the detail. The current week shows your working time alongside your weekly target. Browse previous weeks and keep archived projects in your history.

![Weekly overview with 31 hours 40 minutes worked toward a 38-hour target across Brand design, Development, and Writing, plus separate break totals](docs/images/overview.png)

### A working week that fits you

Eight-hour weekdays, a shorter Friday, or weekend work: enter your own hours for Monday through Sunday in **Settings → Working time targets**. Use `0` for a day off. Decimal points and commas both work: `7.6` or `7,6` means **7 hours 36 minutes**. The weekly target is calculated from all seven days; targets are optional and start at zero.

![Settings with a 38-hour weekly target, an 8-hour Monday through Thursday, a 6-hour Friday, weekends off, and switches for remaining time and target notifications](docs/images/settings.png)

Enable **Show remaining working time** to count down to today's target in the menu bar. For a six-hour day:

| Time worked | Menu-bar timer | Meaning |
| :--- | :--- | :--- |
| 5:40 | `0:20` | Twenty minutes left |
| 6:00 | `0:00` | Daily target reached |
| 6:15 | `−0:15` | Fifteen minutes overtime |

Leave the switch off to show time worked. On days without a target, timi also shows worked time. The preference survives restarts, and hovering over the timer always shows today's worked total. A remaining partial minute rounds up so the countdown doesn't reach zero early.

**A nudge when you've done your hours.** Enable daily and weekly target notifications separately. Only confirmed work counts; breaks and unresolved time away are excluded. Notifications are recorded so they don't repeat in the same local day or week after restarting, changing a target, or correcting an entry. Clicking one opens the weekly overview. Allow timi in **System Settings → Notifications**; macOS notification settings and Focus control how it appears.

**One window for your week and preferences.** Open **Settings** from the overview, then use **Week overview** to go back. Both views share a resizable window and preserve your selected week and unsaved preferences while you switch. Settings from the tracker or menu bar opens the same window directly.

<details>
<summary><strong>Made a mistake? Edit, split, or add time.</strong></summary>

Adjust start and end times, change project assignments, split a period, or delete an entry. Overlapping breaks and time from the same project are adjusted automatically. Replacing another project's time requires confirmation showing the affected intervals, including ongoing work. Only the overlapping parts are replaced; the remaining sections are kept, and ongoing tracking continues after the replaced interval. This also applies when adding missing time.

To change the start of ongoing work, click its start time in the tracker or **Edit start time** on the running entry in the week overview. Moving the start earlier replaces overlapping breaks and fills untracked gaps automatically. Time from another project is listed for confirmation before it is overwritten; the rest of its record is kept. Moving the start later leaves the removed time untracked. Tracking continues throughout the edit.

![The time correction editor splitting a Brand design record into two editable intervals](docs/images/corrections.png)

</details>

<sub>App interface screenshots with fictional project names and sample records. The header image arranges two app captures on a presentation background.</sub>

## Get started

1. **[Download timi for macOS](https://github.com/Tynamix/timi/releases/latest/download/timi-mac-universal.dmg)** — one universal app for Apple Silicon and Intel, macOS 13 or later.
2. Open the DMG and drag **timi** onto **Applications** inside the disk-image window.
3. Eject the disk image, open timi from Applications, click its menu-bar clock, type a project name, and press **Enter**.

Official releases are Developer ID signed and notarized by Apple. Notarization tickets are attached to the app and DMG for offline verification. macOS may still ask you to confirm opening an app downloaded from the internet. Releases include `SHA256SUMS` for download verification; see the [installation guide](docs/guide.md#install-and-run).

**On Windows 10 or later:** [download the x64 installer](https://github.com/Tynamix/timi/releases/latest/download/timi-windows-x64-setup.exe) — or the [ARM64 installer](https://github.com/Tynamix/timi/releases/latest/download/timi-windows-arm64-setup.exe) for Windows on ARM devices such as Snapdragon laptops — and run it. timi installs for your user account without administrator rights and appears in the notification area of the taskbar; click its icon to choose a project. The Windows installer is not code-signed yet, so SmartScreen may ask you to confirm (**More info → Run anyway**). In-app updates are verified with timi's own update signature.

### A few things that make the day easier

| When you… | timi… |
| :--- | :--- |
| Forget to start | Offers a reminder after 10 minutes of active use without tracking. Nothing is backfilled. |
| Step away | Sets aside the whole interval since your last activity after 5 minutes of inactivity by default, then asks how it should count when you return. |
| Lock your Mac or put it to sleep | Sets time aside immediately and asks you to classify it after your Mac is awake and unlocked. |
| Switch tasks | Starts the selected project and ends the previous interval at that instant. |
| Need a break | Records a separate, projectless break. Play resumes your previous project. |
| Have different hours on different days | Saves a target for each weekday and calculates your weekly target. Use zero for days off. |
| Want to know what's left today | Counts down to your daily target in the menu bar and shows overtime with a minus sign. |
| Reach your daily or weekly target | Can send one macOS notification per day or week; tracking continues until you stop. |
| Want your own rhythm | Lets you configure idle and reminder thresholds independently. Manual breaks suppress both reminders. |
| Prefer German | Follows the macOS per-app language setting, with English and German included. |
| Want timi ready at login | Offers optional launch at login in the packaged app, always starting untracked. |

The menu bar also makes the tracking state visible: `■` means untracked, `Ⅱ` means a break, and `!` means time needs clarification or an error needs attention. During work, it shows the timer without a status prefix.

## Your records stay yours

Your data lives at:

```text
~/Library/Application Support/timi/tracking.sqlite   (macOS)
%LOCALAPPDATA%\work.timi.app\tracking.sqlite          (Windows)
```

To back up, quit timi and copy the whole data directory.

SQLite transactions and durable checkpoints keep changes consistent. If a write fails, timi preserves the previous state and lets you retry; a failed quit leaves the app open. After a crash, recovery stops at the latest durable checkpoint. It never invents working time while the app was closed or resumes tracking on its own.

The interface runs in Tauri’s isolated webviews (WebKit on macOS, WebView2 on Windows) with a narrow, validated IPC interface and blocked renderer network access. Only the native updater contacts GitHub to check and download releases; time records are never sent. The TypeScript tracking core runs separately: in system JavaScriptCore with system SQLite on macOS, and in an embedded JavaScript engine with bundled SQLite on Windows.

[Data, recovery, and migration details →](docs/guide.md#data-and-recovery)

## Run from source

You'll need **Node.js 22.14+** and **stable Rust** (installed with rustup), plus **Xcode Command Line Tools** on macOS or the **Visual Studio C++ Build Tools** on Windows 10/11 (WebView2 is preinstalled). Dependency installation and packaging require internet access; the installed app works offline.

```sh
git clone https://github.com/Tynamix/timi.git
cd timi
npm ci
npm start
```

For a separate development database:

```sh
npm start -- --data-directory=/tmp/timi-sandbox
```

Built with **Tauri 2 · Rust · TypeScript · WebKit/WebView2 · plain HTML/CSS · SQLite**.

```sh
npm run check              # Type checking, core tests, and build
npm run test:native        # Native engine/WebKit integration and Rust tests
rustup target add aarch64-apple-darwin x86_64-apple-darwin
npm run package:universal  # Local development DMG for Apple Silicon and Intel
npm run package:windows    # On Windows: local development installer (x64 or arm64, matching the host)
```

See the [build guide](docs/guide.md#build-and-verify) for host-architecture builds, packaged-app checks and native testing limits.

## Contribute

Bug reports, thoughtful feature ideas, and pull requests are welcome. For a bug, include your operating system and timi versions, steps to reproduce, and what you expected to happen. Please keep personal time records out of public reports.

timi's focus is simple, private project time tracking. It currently has no invoices, integrations, project hierarchies, or CSV export. Changes should preserve its offline behavior, accurate accounting, and safe storage.

Run `npm run check` before opening a pull request. Use a Conventional Commit PR title such as `fix: …`, `feat: …`, or `docs: …`; releases are automated after checks pass on `main`.

- [User and developer guide](docs/guide.md)
- [Releases and signing](docs/guide.md#release-signing)
- [Code review rules](AGENTS.md)
- [Refresh the README screenshots](docs/screenshots.md)

## License

[MIT](LICENSE). Free to use, inspect, change, and share.
