use crate::background;
use crate::settings::{Settings, SettingsStore};
use std::sync::OnceLock;
use tauri::{
    webview::NewWindowResponse, AppHandle, Manager, Url, WebviewUrl, WebviewWindowBuilder,
};
use tauri_plugin_opener::OpenerExt;

pub const MAIN_WINDOW_LABEL: &str = "main";
const SETTINGS_WINDOW_LABEL: &str = "settings";
pub const OVERLAY_WINDOW_LABEL: &str = "lyrics-overlay";
pub const YTM_URL: &str = "https://music.youtube.com";
/// Safari on Linux, as GNOME Web sends it. WebKitGTK's own user agent names a
/// Safari version that does not exist and gets "browser not supported" from
/// YouTube Music. A Chrome one gets the page, but YouTube then runs its bot
/// check for Chrome, which fails in WebKit: without its token the video
/// servers stop after about a minute of a track.
#[cfg(target_os = "linux")]
const LINUX_USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.6 Safari/605.1.15";
// Development builds on Windows load the script from disk instead, see `dev_inject`.
#[cfg(not(all(debug_assertions, windows)))]
const INJECT_SCRIPT: &str = include_str!("../../dist-inject/inject.js");
/// Runs in all frames, not only in the page itself.
const NO_MICROPHONE_SCRIPT: &str = include_str!("../../src/inject/no-microphone.js");

/// Whether the running browser draws on the GPU. This can differ from the
/// setting, which only applies from the next start.
pub fn hardware_acceleration_active(app: &AppHandle) -> bool {
    !browser_args(app).contains("--disable-gpu")
}

/// The arguments WebView2 is started with.
///
/// All windows share one browser, which refuses a window whose arguments
/// differ from the ones it was started with. So they are fixed on first use,
/// and a changed setting applies from the next start.
pub(crate) fn browser_args(app: &AppHandle) -> &'static str {
    static ARGS: OnceLock<String> = OnceLock::new();
    ARGS.get_or_init(|| {
        // Setting any arguments replaces Tauri's defaults, so they are repeated here.
        //
        // Without QUIC: over some VPNs (seen with Mullvad), YouTube Music answers
        // "not available in your region" to every request over HTTP/3, while the
        // same address over HTTP/2 gets the page. The browser switches to HTTP/3
        // after the first answer, so the page came once and then not again.
        let mut args = String::from(
            "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --disable-quic",
        );
        if !app.state::<SettingsStore>().get().hardware_acceleration {
            args.push_str(" --disable-gpu");
        }
        // Over IPv4 where YouTube Music turns the IPv6 address away, see `region`.
        #[cfg(windows)]
        if let Some(ipv4) = crate::portable::config_dir(app)
            .ok()
            .and_then(|dir| crate::region::browser_argument(&dir))
        {
            args.push(' ');
            args.push_str(&ipv4);
        }
        args
    })
}

/// The app's own link scheme, registered by the installer and the Linux
/// packages: `ytmusic://watch?v=…` is `https://music.youtube.com/watch?v=…`.
pub const LINK_SCHEME: &str = "ytmusic";

/// A `ytmusic://` link as the page it stands for. `ytmusic://music.youtube.com/…`
/// is taken too, and a slash some browsers add after the first part is left out.
fn from_own_scheme(arg: &str) -> Option<String> {
    let (scheme, rest) = arg.split_once("://")?;
    if !scheme.eq_ignore_ascii_case(LINK_SCHEME) {
        return None;
    }
    let rest = rest.strip_prefix("music.youtube.com").unwrap_or(rest);
    let rest = rest.trim_start_matches('/');
    let (path, query) = match rest.find(['?', '#']) {
        Some(at) => rest.split_at(at),
        None => (rest, ""),
    };
    Some(format!(
        "https://music.youtube.com/{}{query}",
        path.trim_end_matches('/')
    ))
}

/// The first link to YouTube Music among the program's arguments, as in
/// `ytmusic-desktop https://music.youtube.com/watch?v=…` or `ytmusic://watch?v=…`.
pub fn music_link(args: impl IntoIterator<Item = String>) -> Option<Url> {
    args.into_iter()
        .filter(|arg| !crate::notification::is_click_link(arg))
        .filter_map(|arg| from_own_scheme(&arg).unwrap_or(arg).parse::<Url>().ok())
        .find(|url| url.scheme() == "https" && url.host_str() == Some("music.youtube.com"))
}

/// Opens a link to YouTube Music in the main window and shows it. The page
/// goes there the way its own links do (`openLink` in `inject/main.ts`):
/// loading it anew would make YouTube Music ask whether to leave while music
/// plays, in a dialog that holds the page. Before the app's script is there,
/// the page is loaded.
pub fn open_music_link(app: &AppHandle, url: Url) {
    if crate::unload::wake(app, Some(url.clone()), None) {
        show_main_window(app);
        return;
    }
    if let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        let link = serde_json::Value::from(url.as_str());
        let script =
            format!("(window.__ytmDesktop?.openLink ?? ((link) => location.assign(link)))({link})");
        if let Err(err) = window.eval(script) {
            log_error!("cannot open the link: {err}");
        }
    }
    show_main_window(app);
}

/// `hidden` starts the app in the tray: the page loads, but no window shows.
/// `link` is a page of YouTube Music to start on instead of the home page.
pub fn create_main_window(app: &AppHandle, hidden: bool, link: Option<Url>) -> tauri::Result<()> {
    let url: Url = link.unwrap_or_else(|| YTM_URL.parse().expect("the start URL is valid"));
    // On Windows the window starts empty: `frames::watch` opens the page once
    // the frames of plugins are watched.
    let first: Url = if cfg!(windows) {
        "about:blank".parse().expect("the blank URL is valid")
    } else {
        url.clone()
    };
    let nav_app = app.clone();
    let popup_app = app.clone();
    let builder = crate::portable::webview(WebviewWindowBuilder::new(
        app,
        MAIN_WINDOW_LABEL,
        WebviewUrl::External(first),
    ))
    .title("YouTube Music")
    // Both windows are dark. On Linux this also picks the dark variant of
    // the GTK theme, in which WebKitGTK draws the lists of selects.
    .theme(Some(tauri::Theme::Dark))
    .visible(!hidden)
    .additional_browser_args(browser_args(app))
    .inner_size(1280.0, 800.0)
    .min_inner_size(480.0, 360.0)
    .on_navigation(move |url| match in_window(url, FRAMES_ASK) {
        Navigation::Allow => true,
        Navigation::Block => {
            match url.scheme() {
                "https" | "http" => {
                    log_error!("stopped a navigation to {}", url.host_str().unwrap_or("?"))
                }
                "data" | "blob" => {
                    log_error!("stopped a navigation to a {}: address", url.scheme())
                }
                _ => {}
            }
            false
        }
        Navigation::OpenExternally => {
            open_in_browser(&nav_app, url);
            false
        }
    })
    .on_new_window(move |url, _features| {
        // The app is a single window: links that want a new one go to the browser.
        if classify(&url) != Navigation::Block {
            open_in_browser(&popup_app, &url);
        }
        NewWindowResponse::Deny
    })
    // Before the pages' own scripts, in every frame.
    .initialization_script_for_all_frames(NO_MICROPHONE_SCRIPT);
    #[cfg(target_os = "linux")]
    let builder = builder.user_agent(LINUX_USER_AGENT);
    // A request to a security key ends with the page that made it: the page's
    // own call as it goes away does not reach the app (tried).
    #[cfg(target_os = "linux")]
    let builder = builder.on_page_load(|window, payload| {
        if payload.event() == tauri::webview::PageLoadEvent::Started {
            crate::webauthn::cancel(&window.state::<crate::webauthn::WebAuthn>());
        }
    });

    #[cfg(not(all(debug_assertions, windows)))]
    let window = builder.initialization_script(INJECT_SCRIPT).build()?;
    #[cfg(all(debug_assertions, windows))]
    let window = builder.build()?;
    // Without a connection, the app shows a page of its own instead of the browser's error page.
    let language_app = app.clone();
    crate::offline::watch(&window, YTM_URL, move || {
        language_app.state::<SettingsStore>().get().language
    });
    #[cfg(windows)]
    crate::region::watch(&window, browser_args(app).contains("--host-resolver-rules"));
    // A plugin's frame must not leave its document. On Windows this also
    // opens the page (in development through `dev_inject`).
    crate::frames::watch(&window, url);
    apply_window_settings(app, &app.state::<SettingsStore>().get());
    crate::taskbar::attach(app, &window);
    crate::audio_output::prepare(&window, &app.state::<SettingsStore>().get().output_device);
    #[cfg(target_os = "linux")]
    leave_without_asking(&window);
    if hidden {
        background::set_hidden(&window, true);
    }
    Ok(())
}

/// Answers "leave" when a page asks before it is left, as YouTube Music does
/// on signing out. WebKitGTK would show its own dialog with the page's return
/// value as the message, "false"; in the app, leaving a page is always what
/// the user asked for.
#[cfg(target_os = "linux")]
fn leave_without_asking(window: &tauri::WebviewWindow) {
    use webkit2gtk::{ScriptDialogType, WebViewExt};

    let result = window.with_webview(|webview| {
        webview.inner().connect_script_dialog(|_, dialog| {
            if dialog.dialog_type() != ScriptDialogType::BeforeUnloadConfirm {
                // Alerts and the rest keep WebKitGTK's dialogs.
                return false;
            }
            dialog.confirm_set_confirmed(true);
            true
        });
    });
    if let Err(err) = result {
        log_error!("cannot reach the webview: {err}");
    }
}

/// Brings the main window back from the tray or from behind other windows.
pub fn show_main_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) else {
        return;
    };
    crate::unload::wake(app, None, None);
    background::set_hidden(&window, false);
    let result = window
        .unminimize()
        .and_then(|()| window.show())
        .and_then(|()| window.set_focus());
    if let Err(err) = result {
        log_error!("cannot show the main window: {err}");
    }
}

/// Hides the main window to the tray. Playback continues.
pub fn hide_main_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) else {
        return;
    };
    if let Err(err) = window.hide() {
        log_error!("cannot hide the main window: {err}");
        return;
    }
    background::set_hidden(&window, true);
}

/// Opens the settings window, or focuses it if it is already open.
pub fn open_settings_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(SETTINGS_WINDOW_LABEL) {
        if let Err(err) = window.unminimize().and_then(|()| window.set_focus()) {
            log_error!("cannot focus the settings window: {err}");
        }
        return;
    }
    // On Windows, building a window inside a command or event handler
    // deadlocks the event loop, so it happens on its own thread.
    let app = app.clone();
    std::thread::spawn(move || {
        let url = WebviewUrl::App("index.html".into());
        let result =
            crate::portable::webview(WebviewWindowBuilder::new(&app, SETTINGS_WINDOW_LABEL, url))
                .title("Settings")
                .theme(Some(tauri::Theme::Dark))
                .additional_browser_args(browser_args(&app))
                .inner_size(620.0, 700.0)
                .min_inner_size(360.0, 320.0)
                .build();
        if let Err(err) = result {
            log_error!("cannot open the settings window: {err}");
        }
    });
}

/// Shows or closes the lyrics window that stays over other programs.
pub fn show_lyrics_overlay(app: &AppHandle, show: bool) {
    let existing = app.get_webview_window(OVERLAY_WINDOW_LABEL);
    match (show, existing) {
        (false, Some(window)) => {
            if let Err(err) = window.close() {
                log_error!("cannot close the lyrics window: {err}");
            }
        }
        (true, None) => {
            // As with the settings window: built on a thread of its own.
            let app = app.clone();
            std::thread::spawn(move || {
                let url = WebviewUrl::App("overlay.html".into());
                let result = crate::portable::webview(WebviewWindowBuilder::new(
                    &app,
                    OVERLAY_WINDOW_LABEL,
                    url,
                ))
                .title("Lyrics")
                .theme(Some(tauri::Theme::Dark))
                .additional_browser_args(browser_args(&app))
                .inner_size(720.0, 120.0)
                .min_inner_size(240.0, 60.0)
                .decorations(false)
                .transparent(true)
                .shadow(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .focused(false)
                .build();
                match result {
                    Ok(overlay) => keep_above(overlay),
                    Err(err) => log_error!("cannot open the lyrics window: {err}"),
                }
            });
        }
        _ => {}
    }
}

/// Puts a window above others once it shows. Asked for only while the window
/// is made, some window managers pass it over, as Xfwm on Debian 13 does.
pub fn keep_above(window: tauri::WebviewWindow) {
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(500));
        let result = window
            .set_always_on_top(false)
            .and_then(|()| window.set_always_on_top(true));
        if let Err(err) = result {
            log_error!("cannot keep a window above others: {err}");
        }
    });
}

/// Tells the injected script about changed settings so that plugins are
/// switched on and off without a restart.
pub fn apply_settings(app: &AppHandle, settings: &Settings) {
    let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) else {
        return;
    };
    // JSON is valid JavaScript, so the settings can be passed as a literal.
    let result = serde_json::to_string(settings)
        .map_err(tauri::Error::from)
        .and_then(|json| window.eval(format!("window.__ytmDesktop?.applySettings?.({json})")));
    if let Err(err) = result {
        log_error!("cannot apply settings to the page: {err}");
    }
}

/// What the main window itself shows of the settings: above other windows or
/// not, and the page's zoom.
pub fn apply_window_settings(app: &AppHandle, settings: &Settings) {
    let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) else {
        return;
    };
    let result = window
        .set_always_on_top(settings.always_on_top)
        .and_then(|()| window.set_zoom(f64::from(settings.zoom) / 100.0));
    if let Err(err) = result {
        log_error!("cannot apply the window's settings: {err}");
    }
}

/// The action of a player argument such as `--next`, as given to the app by
/// Stream Deck, a script or the taskbar's jump list. The first one counts.
pub fn player_action(args: impl IntoIterator<Item = String>) -> Option<PlayerAction> {
    args.into_iter().find_map(|arg| match arg.as_str() {
        "--play-pause" => Some(PlayerAction::PlayPause),
        "--next" => Some(PlayerAction::Next),
        "--previous" => Some(PlayerAction::Previous),
        "--volume-up" => Some(PlayerAction::VolumeUp),
        "--volume-down" => Some(PlayerAction::VolumeDown),
        "--mute" => Some(PlayerAction::ToggleMute),
        _ => None,
    })
}

/// Makes the injected script read the plugins folder again and restart the
/// external plugins, so that new and edited plugins take effect.
pub fn reload_plugins(app: &AppHandle) {
    let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) else {
        return;
    };
    if let Err(err) = window.eval("window.__ytmDesktop?.reloadPlugins?.()") {
        log_error!("cannot reload plugins: {err}");
    }
}

/// Tells the page that a newer version of the app can be installed.
pub fn update_available(app: &AppHandle, version: &str) {
    let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) else {
        return;
    };
    // The version comes from the network: as JSON it is a harmless literal.
    let result = serde_json::to_string(version)
        .map_err(tauri::Error::from)
        .and_then(|json| window.eval(format!("window.__ytmDesktop?.updateAvailable?.({json})")));
    if let Err(err) = result {
        log_error!("cannot tell the page about the update: {err}");
    }
}

/// Tells the page that the notification it asked for under `id` was clicked.
pub fn notification_clicked(app: &AppHandle, id: u32) {
    let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) else {
        return;
    };
    if let Err(err) = window.eval(format!("window.__ytmDesktop?.notificationClicked?.({id})")) {
        log_error!("cannot report the click on a notification: {err}");
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerAction {
    PlayPause,
    /// Only plays, for waking the page (`unload.rs`).
    Play,
    /// Only pauses, for the sleep timer.
    Pause,
    Next,
    Previous,
    VolumeUp,
    VolumeDown,
    ToggleMute,
}

impl PlayerAction {
    /// The name the injected script knows the action by (`src/core/player/controls.ts`).
    fn as_str(self) -> &'static str {
        match self {
            Self::PlayPause => "playPause",
            Self::Play => "play",
            Self::Pause => "pause",
            Self::Next => "next",
            Self::Previous => "previous",
            Self::VolumeUp => "volumeUp",
            Self::VolumeDown => "volumeDown",
            Self::ToggleMute => "toggleMute",
        }
    }
}

/// Controls the player through the hook the injected script installs.
pub fn control_player(app: &AppHandle, action: PlayerAction) {
    let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) else {
        return;
    };
    if crate::unload::wake_for(app, action) {
        return;
    }
    let script = format!("window.__ytmDesktop?.control('{}')", action.as_str());
    if let Err(err) = window.eval(script) {
        log_error!("cannot control the player: {err}");
    }
}

fn open_in_browser(app: &AppHandle, url: &Url) {
    if let Err(err) = app.opener().open_url(url.as_str(), None::<&str>) {
        log_error!("cannot open {url} in the browser: {err}");
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Navigation {
    Allow,
    OpenExternally,
    Block,
}

/// Decides what the main window does with a navigation: YouTube and the Google
/// sign-in flow stay in the app, other web pages go to the default browser.
fn classify(url: &Url) -> Navigation {
    match url.scheme() {
        "https" | "http" => match url.host_str() {
            Some(host) if is_in_app_host(host) => Navigation::Allow,
            Some(_) => Navigation::OpenExternally,
            None => Navigation::Block,
        },
        "about" | "blob" | "data" => Navigation::Allow,
        // The plugin frames. WebKitGTK asks about the navigations of frames as
        // well, WebView2 only about the window's own.
        crate::plugins::SCHEME => Navigation::Allow,
        _ => Navigation::Block,
    }
}

/// WebKitGTK asks the window's navigation handler about the navigations of
/// frames as well, without saying whose. WebView2 asks only about the window's.
const FRAMES_ASK: bool = cfg!(target_os = "linux");

/// What the main window's navigation handler does. Where frames ask too, a
/// page outside the app is not opened in the browser: the asking frame may be
/// a plugin's, and the address would carry whatever it put in there. Nor does
/// anything go to a `data:` or `blob:` document there. WebKitGTK 2.54 gives
/// such a document the content security policy of the plugin frame that made
/// it (tried), so this is a second layer, for versions that might not. The
/// app and YouTube Music open none.
fn in_window(url: &Url, frames_ask: bool) -> Navigation {
    match classify(url) {
        Navigation::OpenExternally if frames_ask => Navigation::Block,
        Navigation::Allow if frames_ask && matches!(url.scheme(), "data" | "blob") => {
            Navigation::Block
        }
        other => other,
    }
}

fn is_in_app_host(host: &str) -> bool {
    const GOOGLE_HOSTS: [&str; 2] = ["consent.google.com", "gds.google.com"];
    host == "youtube.com"
        || host.ends_with(".youtube.com")
        || GOOGLE_HOSTS.contains(&host)
        || host
            .strip_prefix("accounts.google.")
            .is_some_and(|domain| GOOGLE_DOMAINS.contains(&domain))
}

/// What follows `google.` in Google's own domains, from
/// <https://www.google.com/supported_domains>. Sign-in bounces through country
/// domains such as `accounts.google.de` or `accounts.google.co.uk`. A pattern
/// would also let in `accounts.google.abc.de`, which whoever owns `abc.de` can set up.
#[rustfmt::skip]
const GOOGLE_DOMAINS: &[&str] = &[
    "ad", "ae", "al", "am", "as", "at", "az", "ba", "be", "bf", "bg", "bi", "bj", "bs", "bt",
    "by", "ca", "cat", "cd", "cf", "cg", "ch", "ci", "cl", "cm", "cn", "co.ao", "co.bw", "co.ck",
    "co.cr", "co.id", "co.il", "co.in", "co.jp", "co.ke", "co.kr", "co.ls", "co.ma", "co.mz",
    "co.nz", "co.th", "co.tz", "co.ug", "co.uk", "co.uz", "co.ve", "co.vi", "co.za", "co.zm",
    "co.zw", "com", "com.af", "com.ag", "com.ar", "com.au", "com.bd", "com.bh", "com.bn",
    "com.bo", "com.br", "com.bz", "com.co", "com.cu", "com.cy", "com.do", "com.ec", "com.eg",
    "com.et", "com.fj", "com.gh", "com.gi", "com.gt", "com.hk", "com.jm", "com.kh", "com.kw",
    "com.lb", "com.ly", "com.mm", "com.mt", "com.mx", "com.my", "com.na", "com.ng", "com.ni",
    "com.np", "com.om", "com.pa", "com.pe", "com.pg", "com.ph", "com.pk", "com.pr", "com.py",
    "com.qa", "com.sa", "com.sb", "com.sg", "com.sl", "com.sv", "com.tj", "com.tr", "com.tw",
    "com.ua", "com.uy", "com.vc", "com.vn", "cv", "cz", "de", "dj", "dk", "dm", "dz", "ee", "es",
    "fi", "fm", "fr", "ga", "ge", "gg", "gl", "gm", "gr", "gy", "hn", "hr", "ht", "hu", "ie",
    "im", "iq", "is", "it", "je", "jo", "kg", "ki", "kz", "la", "li", "lk", "lt", "lu", "lv",
    "md", "me", "mg", "mk", "ml", "mn", "mu", "mv", "mw", "ne", "nl", "no", "nr", "nu", "pl",
    "pn", "ps", "pt", "ro", "rs", "ru", "rw", "sc", "se", "sh", "si", "sk", "sm", "sn", "so",
    "sr", "st", "td", "tg", "tl", "tm", "tn", "to", "tt", "vu", "ws",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn classify_str(url: &str) -> Navigation {
        classify(&url.parse().unwrap())
    }

    #[test]
    fn music_link_is_taken_from_the_arguments() {
        let args = |list: &[&str]| list.iter().map(|arg| arg.to_string()).collect::<Vec<_>>();
        assert_eq!(
            music_link(args(&[
                "--autostart",
                "https://music.youtube.com/watch?v=abc"
            ]))
            .map(String::from),
            Some("https://music.youtube.com/watch?v=abc".to_string())
        );
        for other in [
            "https://www.youtube.com/watch?v=abc",
            "http://music.youtube.com/",
            "https://music.youtube.com.evil.com/",
            "file:///etc/passwd",
            "music.youtube.com",
        ] {
            assert_eq!(music_link(args(&[other])), None, "{other}");
        }
    }

    #[test]
    fn a_click_on_a_notification_is_no_page() {
        let link =
            |list: &[&str]| music_link(list.iter().map(|arg| arg.to_string())).map(String::from);
        assert_eq!(link(&["ytmusic://notification-clicked?id=7&key=k1"]), None);
        assert_eq!(
            link(&["ytmusic://notification-clicked", "ytmusic://watch?v=abc"]).as_deref(),
            Some("https://music.youtube.com/watch?v=abc")
        );
    }

    #[test]
    fn own_scheme_stands_for_a_page_of_youtube_music() {
        let link = |arg: &str| music_link([arg.to_string()]).map(String::from);
        for (arg, page) in [
            (
                "ytmusic://watch?v=abc",
                "https://music.youtube.com/watch?v=abc",
            ),
            (
                "ytmusic://watch/?v=abc&list=x",
                "https://music.youtube.com/watch?v=abc&list=x",
            ),
            (
                "YTMUSIC://playlist?list=PL1",
                "https://music.youtube.com/playlist?list=PL1",
            ),
            (
                "ytmusic://music.youtube.com/watch?v=abc",
                "https://music.youtube.com/watch?v=abc",
            ),
            (
                "ytmusic:///channel/UC1/",
                "https://music.youtube.com/channel/UC1",
            ),
            ("ytmusic://", "https://music.youtube.com/"),
            ("ytmusic://search#x", "https://music.youtube.com/search#x"),
        ] {
            assert_eq!(link(arg).as_deref(), Some(page), "{arg}");
        }
        // Whatever follows, the page stays on YouTube Music.
        for arg in [
            "ytmusic://@evil.com/x",
            "ytmusic://music.youtube.com.evil.com/",
            "ytmusic://\\evil.com/",
            "ytmusic://%2F%2Fevil.com",
        ] {
            let url = music_link([arg.to_string()]).expect(arg);
            assert_eq!(url.host_str(), Some("music.youtube.com"), "{arg}");
        }
        assert_eq!(link("ytmusicx://watch?v=abc"), None);
    }

    #[test]
    fn youtube_and_sign_in_stay_in_app() {
        for url in [
            "https://music.youtube.com/watch?v=abc",
            "https://www.youtube.com/signin",
            "https://accounts.youtube.com/accounts/SetSID",
            "https://consent.youtube.com/m",
            "https://accounts.google.com/ServiceLogin",
            "https://accounts.google.de/accounts/SetSID",
            "https://accounts.google.co.uk/accounts/SetSID",
            "https://accounts.google.com.au/accounts/SetSID",
            "https://accounts.google.cat/accounts/SetSID",
            "https://consent.google.com/ml",
            "about:blank",
        ] {
            assert_eq!(classify_str(url), Navigation::Allow, "{url}");
        }
    }

    #[test]
    fn other_sites_open_in_the_browser() {
        for url in [
            "https://example.com/",
            "https://support.google.com/youtubemusic",
            "https://notyoutube.com/",
            "https://youtube.com.evil.example/",
            "https://accounts.google.evil.com/",
            // Names anyone can register, in the shape of `co.uk` and `de`.
            "https://accounts.google.qxz.cc/",
            "https://accounts.google.ab.de/",
            "https://accounts.google.zip/",
            "https://accounts.google.com.evil.example/",
        ] {
            assert_eq!(classify_str(url), Navigation::OpenExternally, "{url}");
        }
    }

    #[test]
    fn unknown_schemes_are_blocked() {
        assert_eq!(
            classify_str("file:///C:/Windows/win.ini"),
            Navigation::Block
        );
        assert_eq!(classify_str("ms-settings:privacy"), Navigation::Block);
    }

    #[test]
    fn plugin_frames_may_load() {
        assert_eq!(
            classify_str("ytmd-plugin://localhost/scrobbler/"),
            Navigation::Allow
        );
    }

    #[test]
    fn reads_a_player_action_among_the_arguments() {
        let args = |list: &[&str]| list.iter().map(|arg| arg.to_string()).collect::<Vec<_>>();
        assert_eq!(player_action(args(&["--next"])), Some(PlayerAction::Next));
        assert_eq!(
            player_action(args(&["--autostart", "--play-pause", "--next"])),
            Some(PlayerAction::PlayPause)
        );
        assert_eq!(
            player_action(args(&["--mute"])),
            Some(PlayerAction::ToggleMute)
        );
        assert_eq!(
            player_action(args(&["https://music.youtube.com/watch?v=x"])),
            None
        );
        assert_eq!(player_action(args(&["--Next", "next"])), None);
    }

    #[test]
    fn opens_nothing_in_the_browser_where_frames_ask_too() {
        let outside: Url = "https://example.com/?what=is-playing".parse().unwrap();
        assert_eq!(in_window(&outside, false), Navigation::OpenExternally);
        assert_eq!(in_window(&outside, true), Navigation::Block);
        // The app's own pages are not affected.
        let music: Url = "https://music.youtube.com/".parse().unwrap();
        assert_eq!(in_window(&music, true), Navigation::Allow);
        let plugin: Url = "ytmd-plugin://localhost/scrobbler/".parse().unwrap();
        assert_eq!(in_window(&plugin, true), Navigation::Allow);
    }

    #[test]
    fn no_data_or_blob_documents_where_frames_ask_too() {
        for address in [
            "data:text/html,<script>fetch('https://example.com/')</script>",
            "blob:null/0b5b3c4e-7d2a-4c41-9f0e-2f1e1c2d3a4b",
        ] {
            let url: Url = address.parse().unwrap();
            assert_eq!(in_window(&url, true), Navigation::Block, "{address}");
            // WebView2 asks only about the window's own navigations.
            assert_eq!(in_window(&url, false), Navigation::Allow, "{address}");
        }
        // YouTube Music's own empty frames still load.
        let blank: Url = "about:blank".parse().unwrap();
        assert_eq!(in_window(&blank, true), Navigation::Allow);
    }
}
