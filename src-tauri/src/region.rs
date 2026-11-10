//! A way around "YouTube Music is not available in your area" where it is
//! not true.
//!
//! Over some VPNs (seen with Mullvad, server in Germany) YouTube answers with
//! that page to everything that comes from the VPN's IPv6 address, while the
//! IPv4 address of the same server gets the normal page. The browser takes
//! IPv6 when there is one and has no switch against it. So when that page
//! shows, the app looks up the IPv4 address of YouTube Music, tells the
//! browser to use it and starts again, once. A file `ipv4` in the settings
//! folder remembers it: with it, the app uses IPv4 from the start. Deleting
//! the file brings IPv6 back.
//!
//! Windows only: WebKitGTK has no such argument.

use std::net::{IpAddr, Ipv4Addr, ToSocketAddrs};
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

const HOST: &str = "music.youtube.com";
/// The file in the settings folder that says: IPv4 from the start.
const MARKER: &str = "ipv4";
/// The address for the start after the region page showed. Set, it also says
/// that this start is that one, so the app does not start again and again.
const VARIABLE: &str = "YTMUSIC_IPV4";
/// How long the start waits for the address. Without one the app starts as usual.
const AT_START: Duration = Duration::from_secs(2);
#[cfg(windows)]
const AFTER_THE_PAGE: Duration = Duration::from_secs(10);

/// True on the region page. It has no words to go by that are the same in
/// every language, so this goes by what it is made of: the logo and one
/// message, no app, and no script, which sets it apart from the page for
/// browsers that are too old.
#[cfg(windows)]
const IS_REGION_PAGE: &str = r#"location.hostname === "music.youtube.com"
  && !document.querySelector("ytmusic-app")
  && !document.querySelector("script[src]")
  && !!document.querySelector("body > div.content > img.logo")
  && !!document.querySelector("body > div.content > div.message")"#;

/// An address the browser can be sent to: not one a DNS block answers with.
fn usable(ip: Ipv4Addr) -> bool {
    !(ip.is_unspecified() || ip.is_loopback() || ip.is_broadcast())
}

/// The first usable IPv4 address among `addresses`.
fn first_ipv4(addresses: impl IntoIterator<Item = IpAddr>) -> Option<Ipv4Addr> {
    addresses.into_iter().find_map(|address| match address {
        IpAddr::V4(ip) if usable(ip) => Some(ip),
        _ => None,
    })
}

/// The IPv4 address of YouTube Music, asked from the system. None if there
/// is none or the answer takes longer than `patience`.
fn look_up(patience: Duration) -> Option<Ipv4Addr> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let found = (HOST, 443)
            .to_socket_addrs()
            .ok()
            .and_then(|addresses| first_ipv4(addresses.map(|address| address.ip())));
        let _ = sender.send(found);
    });
    receiver.recv_timeout(patience).ok().flatten()
}

/// The address a restart handed over, if it is one.
fn handed_over(value: Option<&str>) -> Option<Ipv4Addr> {
    value?.trim().parse().ok().filter(|ip| usable(*ip))
}

/// The browser argument that sends YouTube Music to `ip`.
fn argument(ip: Ipv4Addr) -> String {
    format!("--host-resolver-rules=\"MAP {HOST} {ip}\"")
}

/// The browser argument for this start, if YouTube Music is to be reached
/// over IPv4: after the region page showed, or because the file says so.
pub fn browser_argument(config_dir: &Path) -> Option<String> {
    let handed = std::env::var(VARIABLE).ok();
    let ip = handed_over(handed.as_deref()).or_else(|| {
        config_dir
            .join(MARKER)
            .is_file()
            .then(|| look_up(AT_START))
            .flatten()
    })?;
    Some(argument(ip))
}

/// Watches for the region page in the main window. `over_ipv4` says whether
/// the browser was already started with `browser_argument`.
#[cfg(windows)]
pub fn watch(window: &tauri::WebviewWindow, over_ipv4: bool) {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use tauri::Manager;
    use webview2_com::{ExecuteScriptCompletedHandler, NavigationCompletedEventHandler};
    use windows_core::{BOOL, HSTRING};

    let app = window.app_handle().clone();
    // Acted on once: the page may load several times before the app is gone.
    let seen = Arc::new(AtomicBool::new(false));
    let result = window.with_webview(move |webview| {
        let handler = NavigationCompletedEventHandler::create(Box::new(move |sender, args| {
            let (Some(sender), Some(args)) = (sender, args) else {
                return Ok(());
            };
            let mut success = BOOL::default();
            // SAFETY: a COM call on the arguments of a live event, with a
            // valid place for the result, on the thread that raised it.
            unsafe { args.IsSuccess(&mut success)? };
            if !success.as_bool() {
                return Ok(());
            }
            let app = app.clone();
            let seen = Arc::clone(&seen);
            let on_answer =
                ExecuteScriptCompletedHandler::create(Box::new(move |outcome, answer| {
                    outcome?;
                    if answer == "true" && !seen.swap(true, Ordering::AcqRel) {
                        found(&app, over_ipv4);
                    }
                    Ok(())
                }));
            // SAFETY: a COM call on the webview that raised the event.
            unsafe { sender.ExecuteScript(&HSTRING::from(IS_REGION_PAGE), &on_answer) }
        }));
        let mut token = 0i64;
        // SAFETY: a COM call on the controller of a live webview, made on the
        // thread that owns it, which is where `with_webview` runs this.
        let registered = unsafe {
            webview
                .controller()
                .CoreWebView2()
                .and_then(|core| core.add_NavigationCompleted(&handler, &mut token))
        };
        if let Err(err) = registered {
            log_error!("cannot watch for the region page: {err}");
        }
    });
    if let Err(err) = result {
        log_error!("cannot reach the webview: {err}");
    }
}

/// The region page showed: over IPv4 already, it is YouTube's last word.
/// Otherwise the app starts again over IPv4, unless this start is already
/// the one after the page.
#[cfg(windows)]
fn found(app: &tauri::AppHandle, over_ipv4: bool) {
    if over_ipv4 {
        log_error!("YouTube Music says it is not available in this region, over IPv4 too");
        return;
    }
    if std::env::var_os(VARIABLE).is_some() {
        log_error!("YouTube Music says it is not available in this region; IPv4 could not be set");
        return;
    }
    let app = app.clone();
    // Not on the thread of the window: the answer may take a while.
    std::thread::spawn(move || {
        let Some(ip) = look_up(AFTER_THE_PAGE) else {
            log_error!(
                "YouTube Music says it is not available in this region; it has no IPv4 address to try"
            );
            return;
        };
        log_error!(
            "YouTube Music says it is not available in this region; starting again over IPv4"
        );
        match crate::portable::config_dir(&app) {
            Ok(dir) => {
                if let Err(err) = std::fs::write(dir.join(MARKER), "") {
                    log_error!("cannot remember to use IPv4: {err}");
                }
            }
            Err(err) => log_error!("cannot remember to use IPv4: {err}"),
        }
        // The new start inherits it.
        std::env::set_var(VARIABLE, ip.to_string());
        app.request_restart();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv6Addr;

    #[test]
    fn takes_the_first_ipv4_address_and_no_ipv6() {
        let v6 = IpAddr::V6(Ipv6Addr::new(0x2001, 0x4860, 0x482d, 0x400, 0, 0, 0, 0));
        let first = Ipv4Addr::new(142, 251, 157, 4);
        let second = Ipv4Addr::new(142, 251, 156, 4);
        assert_eq!(
            first_ipv4([v6, IpAddr::V4(first), IpAddr::V4(second)]),
            Some(first)
        );
        assert_eq!(first_ipv4([v6]), None);
        assert_eq!(first_ipv4([]), None);
    }

    #[test]
    fn passes_over_what_a_dns_block_answers() {
        let real = Ipv4Addr::new(142, 251, 157, 4);
        let blocked = [
            Ipv4Addr::UNSPECIFIED,
            Ipv4Addr::LOCALHOST,
            Ipv4Addr::BROADCAST,
        ];
        for ip in blocked {
            assert_eq!(first_ipv4([IpAddr::V4(ip)]), None);
            assert_eq!(first_ipv4([IpAddr::V4(ip), IpAddr::V4(real)]), Some(real));
        }
    }

    #[test]
    fn the_argument_sends_only_youtube_music_to_the_address() {
        assert_eq!(
            argument(Ipv4Addr::new(142, 251, 157, 4)),
            r#"--host-resolver-rules="MAP music.youtube.com 142.251.157.4""#
        );
    }

    #[test]
    fn takes_a_handed_over_address_only_if_it_is_one() {
        assert_eq!(
            handed_over(Some("142.251.157.4")),
            Some(Ipv4Addr::new(142, 251, 157, 4))
        );
        assert_eq!(
            handed_over(Some(" 142.251.157.4\n")),
            Some(Ipv4Addr::new(142, 251, 157, 4))
        );
        // Nothing but an address gets into the browser's arguments.
        for not_one in [
            "",
            "1",
            "example.com",
            "::1",
            "1.2.3.4 --no-sandbox",
            "0.0.0.0",
            "127.0.0.1",
        ] {
            assert_eq!(handed_over(Some(not_one)), None, "{not_one}");
        }
        assert_eq!(handed_over(None), None);
    }

    #[test]
    fn no_argument_without_the_file() {
        // The variable is not set in tests, and an empty folder has no file.
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(browser_argument(dir.path()), None);
        // A folder of that name is not the file.
        std::fs::create_dir(dir.path().join(MARKER)).unwrap();
        assert_eq!(browser_argument(dir.path()), None);
    }
}
