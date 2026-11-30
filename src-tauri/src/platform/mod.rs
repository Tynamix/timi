//! The small, local-only operating system boundary. Each implementation provides
//! the same API; Rust owns all tracking state on every platform.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::*;

#[cfg(not(any(target_os = "macos", windows)))]
compile_error!("timi supports macOS and Windows");

#[derive(Clone, Copy, Debug)]
pub struct Activity {
    pub idle_ms: u64,
    pub locked: bool,
    pub sleeping: bool,
}

#[derive(Clone, Debug)]
pub enum Event {
    /// Runs synchronously before the system is allowed to sleep. Sample/checkpoint
    /// here, before returning from the callback; do not defer persistence.
    Presence,
    Shutdown,
    NotificationAccepted(String),
    NotificationFailed(String),
    NotificationClicked,
}

/// The document origin of bundled pages: Tauri serves them from a custom scheme
/// on macOS and from the WebView2 virtual host on Windows.
pub fn app_url(kind: &str) -> String {
    let origin = if cfg!(windows) {
        "http://tauri.localhost"
    } else {
        "tauri://localhost"
    };
    format!("{origin}/index.html?window={kind}")
}

/// Where the entry window appears next to a tray icon outside the macOS menu
/// bar. All values are physical pixels: `(x, y, width, height)`.
#[allow(dead_code)]
pub fn entry_origin(
    icon: (f64, f64, f64, f64),
    area: (f64, f64, f64, f64),
    size: (f64, f64),
) -> (f64, f64) {
    const GAP: f64 = 8.0;
    let (icon_x, icon_y, icon_width, icon_height) = icon;
    let (area_x, area_y, area_width, area_height) = area;
    let (width, height) = size;
    let clamp = |value: f64, low: f64, high: f64| value.min(high.max(low)).max(low);
    let center_x = icon_x + icon_width / 2.0;
    let center_y = icon_y + icon_height / 2.0;
    // The taskbar may sit on any edge. Open away from it and stay in the work area.
    let x = if center_x >= area_x + area_width {
        icon_x - GAP - width
    } else if center_x < area_x {
        icon_x + icon_width + GAP
    } else {
        center_x - width / 2.0
    };
    let y = if center_y >= area_y + area_height / 2.0 {
        icon_y - GAP - height
    } else {
        icon_y + icon_height + GAP
    };
    (
        clamp(x, area_x, area_x + area_width - width).round(),
        clamp(y, area_y, area_y + area_height - height).round(),
    )
}

/// Whether a WebView request would leave the device. Only the bundled app and
/// its IPC channel, served locally by Tauri on Windows, may use HTTP.
#[allow(dead_code)]
pub fn blocks_network(uri: &str) -> bool {
    let Some((scheme, rest)) = uri.split_once("://") else {
        return false;
    };
    let scheme = scheme.to_ascii_lowercase();
    if !["http", "https", "ws", "wss", "ftp"].contains(&scheme.as_str()) {
        return false;
    }
    let authority = rest.split(['/', '?', '#', '\\']).next().unwrap_or("");
    if authority.contains('@') {
        return true;
    }
    // No user information and no explicit port: exactly the two local hosts.
    let host = authority.to_ascii_lowercase();
    !(scheme == "http" && (host == "tauri.localhost" || host == "ipc.localhost"))
}

#[cfg(test)]
mod tests {
    use super::{blocks_network, entry_origin};

    #[test]
    fn webviews_reach_only_the_bundled_app_and_ipc() {
        for allowed in [
            "http://tauri.localhost/index.html?window=entry",
            "http://ipc.localhost/desktop",
            "http://TAURI.localhost/style.css",
            "data:image/png;base64,AAAA",
            "blob:http://tauri.localhost/1234",
            "about:blank",
        ] {
            assert!(!blocks_network(allowed), "{allowed}");
        }
        for blocked in [
            "https://github.com/",
            "http://example.com/",
            "https://tauri.localhost/index.html",
            "http://tauri.localhost.example.com/",
            "http://tauri.localhost:8080/",
            "http://user@tauri.localhost/",
            "http://evil.com\\@tauri.localhost/",
            "ws://ipc.localhost/",
            "wss://example.com/socket",
            "ftp://example.com/file",
            "HTTPS://EXAMPLE.COM/",
        ] {
            assert!(blocks_network(blocked), "{blocked}");
        }
    }

    #[test]
    fn entry_opens_beside_the_tray_inside_the_work_area() {
        let area = (0.0, 0.0, 1920.0, 1040.0);
        // Bottom taskbar: above the icon, centered, clamped at the right edge.
        assert_eq!(
            entry_origin((1800.0, 1050.0, 24.0, 24.0), area, (440.0, 570.0)),
            (1480.0, 470.0)
        );
        assert_eq!(
            entry_origin((900.0, 1050.0, 24.0, 24.0), area, (440.0, 570.0)),
            (692.0, 470.0)
        );
        // Top taskbar: below the icon.
        let top = (0.0, 40.0, 1920.0, 1040.0);
        assert_eq!(
            entry_origin((900.0, 8.0, 24.0, 24.0), top, (440.0, 570.0)),
            (692.0, 40.0)
        );
        // Left and right taskbars: beside the icon.
        let left = (60.0, 0.0, 1860.0, 1080.0);
        assert_eq!(
            entry_origin((18.0, 1000.0, 24.0, 24.0), left, (440.0, 570.0)),
            (60.0, 422.0)
        );
        let right = (0.0, 0.0, 1860.0, 1080.0);
        assert_eq!(
            entry_origin((1878.0, 1000.0, 24.0, 24.0), right, (440.0, 570.0)),
            (1420.0, 422.0)
        );
        // A window larger than the work area stays anchored at its origin.
        assert_eq!(
            entry_origin(
                (900.0, 1050.0, 24.0, 24.0),
                (0.0, 0.0, 300.0, 300.0),
                (440.0, 570.0)
            ),
            (0.0, 0.0)
        );
    }
}
