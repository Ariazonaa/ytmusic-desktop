# Privacy policy

For YouTube Music Desktop (`ytmusic-desktop`), the unofficial desktop app from
<https://github.com/Ariazonaa/ytmusic-desktop>. Last changed: 13 December 2026.

The app is an independent project. It is not affiliated with, endorsed by or
supported by YouTube or Google.

## In short

- The maintainer collects nothing. The app has no server and no account of its
  own, and sends no statistics and no crash reports.
- What the app remembers stays on your computer until you delete it.
- The app shows `music.youtube.com`. What you do there goes to Google, as in
  any browser.
- Some optional features ask other services. They are listed below, and are
  off until you switch them on.

## YouTube Music and Google

The window is a browser showing Google's own website. Google receives what it
would receive in any browser: your IP address, what you search for and play,
and, if you sign in, your Google account. You sign in on Google's own page.
The sign-in is kept in the app's browser profile on your computer and is not
sent to the maintainer or to the services below. Google's
[privacy policy](https://policies.google.com/privacy) applies to all of this.

The browser engine is Microsoft's WebView2 on Windows, for which
[Microsoft's privacy statement](https://privacy.microsoft.com/privacystatement)
applies, and WebKitGTK on Linux.

## What the app itself sends

| Contacts | Sends | When |
| --- | --- | --- |
| `github.com` | nothing about you | at each start, to look for updates; "Look for updates at start" in the settings window switches it off |
| `api.github.com` | the app's version | with the look for updates, only if you chose to get betas |
| `github.com` | nothing about you | when you click to install an update |
| `raw.githubusercontent.com` | the app's version | when you click "Load the list" under "Find plugins" |
| the address listed for a plugin, often `github.com` | the app's version | when you install a plugin from that list |
| Google's image servers | the app's version, the address of the cover | when you save a cover, or while `now-playing` is on |

Every server you contact sees your IP address.

## What built-in plugins send

All plugins are off until you switch them on. Only these two contact anyone
besides Google:

| Plugin | Contacts | Sends | When |
| --- | --- | --- | --- |
| `sponsorblock` | `sponsor.ajay.app` | the first four characters of a hash of the video id, not the id itself | once for every track |
| `lyrics` | `lrclib.net` | title and artist of the playing song | once for every track |
| `lyrics` | `api.lyrics.ovh` | title and first artist | only if LRCLIB has no lyrics |
| `lyrics` | `api.mymemory.translated.net` | the lyrics and the language to translate them into | only if "Translate into" is set, once per track |

These requests carry no cookies and no referrer. The services see your IP
address, and what they do with a request is up to them.

`discord` hands title, artist, album, the cover's address and the track's
link to the Discord app on your computer, which shows them in your profile to
anyone who can see it there.

`themes` loads the cover of the playing song a second time from Google's image
servers when it is set to take its colors from the cover.

`now-playing` can show the playing track as a small page for streaming
software. That page is at `127.0.0.1`, so only your own computer reaches it.

The page can ask the app for the name of the device sound goes to, such as
"Headphones (WH-1000XM4)"; the equalizer uses it to remember a preset per
device. Like everything the app offers to its plugins, this is within reach of
YouTube Music's own scripts too. Nothing in the app sends it anywhere.

## Plugins from others

Such a plugin can only reach the hosts its manifest lists, which the settings
window shows, and only to fetch JSON and images. To those it can send whatever
its permissions let it read, with `music.read` what you listen to. It cannot
read cookies, your Google account or anything else on the page. What its
author does with the data is up to them.

## What is kept on your computer, and for how long

On Windows in `%APPDATA%\io.github.ariazonaa.ytmusic-desktop`, on Linux in
`~/.config/io.github.ariazonaa.ytmusic-desktop`:

| File or folder | Holds | Kept |
| --- | --- | --- |
| `settings.json` | the settings, including those of the plugins: saved equalizer presets, the names of your output devices if the equalizer remembers a preset for each, lyrics timing corrections by video id, the time SponsorBlock skipped | until you delete it |
| `stats.json` | only with the `stats` plugin: how often and how long you heard each track and artist, and the listening time per day | until you delete it, in its panel or as a file; at most 5000 tracks, 2000 artists and 400 days |
| `now-playing` | only with the `now-playing` plugin: the playing track and its cover | replaced with each track |
| `log.txt`, `log.old.txt` | errors; a line can name a plugin or a web address that failed | started over at about 500 kB, with one older file kept |
| `themes`, `equalizer` | the files you saved to share | until you delete them |
| `plugins` | the plugins from others you installed | until you remove them |
| `ipv4` | an empty file: the app reaches YouTube Music over IPv4 | until you delete it |

The browser profile is in
`%LOCALAPPDATA%\io.github.ariazonaa.ytmusic-desktop` on Windows and
`~/.local/share/io.github.ariazonaa.ytmusic-desktop` on Linux. It holds what a
browser keeps for a site, including cookies and your sign-in to Google, and
the track and position to resume from. It stays until you delete it.

Notifications with a picture put a few small cover files named
`ytmd-notification-…` in the system's folder for temporary files.

In portable mode all of this, apart from those temporary files, is in the
folder `ytmusic-desktop-data` next to the program.

## Sharing

The maintainer receives no data from the app and so has none to share or sell.
Data reaches others only in the ways listed above.

If you open an issue on GitHub, what you write and attach there is public.
Read a log before you attach it.

## Deleting your data

Uninstalling the app leaves the folders above. Close the app and delete them
to remove everything it kept, the sign-in included. What Google or another
service stored has to be deleted there; for Google that is
[myactivity.google.com](https://myactivity.google.com).

## Changes and questions

Changes to this policy are made in this file, and its
[history](https://github.com/Ariazonaa/ytmusic-desktop/commits/main/PRIVACY.md)
shows them. Questions are welcome as an
[issue](https://github.com/Ariazonaa/ytmusic-desktop/issues).
