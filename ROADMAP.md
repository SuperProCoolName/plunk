# Plunk roadmap

This list tracks features from the `yoinks` fork at `1b80ef2`.

## In Plunk

- Download a whole video or a time range, extract MP3, choose a destination folder and open it after a download.
- Use a selected browser or let Plunk find one automatically. Offer a retry with a browser when a video needs sign-in and fall back to signed-out mode when automatic cookies fail.
- Download up to four fragments at a time and cancel active downloads.
- Estimate peak disk usage before downloading. Keep existing files intact when a download has the same name.
- Remember the destination folder, quality preset and browser choice between launches of the Windows app.
- Show available resolutions and estimated sizes, including audio and the selected time range. Offer individual video and audio streams when FFmpeg is unavailable.
- Update the yt-dlp copy managed by Plunk on demand or through a weekly background check.
- Confirmed on the user's PC: YouTube downloads and time cuts, and video downloads from X.

## Next

1. **Clipboard and recent links.** Bring over the clipboard shortcut and recent URL history in a form that fits the Windows window.
2. **Appearance.** Let the app follow Windows and offer a light or dark override, like the theme choices in yoinks.

Verify each step on Windows, including paths with non-Latin characters and cancellation if the download or conversion is active. Browser sign-in still needs a test with a real Instagram session.
