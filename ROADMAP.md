# Plunk roadmap

This list tracks features from the `yoinks` fork at `1b80ef2`.

## In Plunk

- Download a whole video or a time range, extract MP3, choose a destination folder and open it after a download.
- Select browser cookies explicitly. Download up to four fragments at a time and cancel active downloads.
- Estimate peak disk usage before downloading. Keep existing files intact when a download has the same name.
- Remember the destination folder, quality preset and browser choice between launches of the Windows app.
- Confirmed on the user's PC: YouTube downloads and time cuts, and video downloads from X.

## Next

1. **Formats and sizes.** Show the resolutions available for the link and the estimated size of each choice, including the audio track and selected clip length. Retain the current CLI presets. When FFmpeg is missing, show the streams that can be saved directly and flag video without sound or audio without conversion.
2. **yt-dlp updates.** Add a manual update for the copy set up by Plunk, then port the periodic check. Keep system installations under their existing package managers.
3. **Browser sign-in.** Restore automatic browser selection, sign-in retry for links that require an account, and a signed-out retry when automatic cookies fail. Keep ordinary YouTube downloads signed out in automatic mode, as in yoinks.
4. **Clipboard and recent links.** Bring over the clipboard shortcut and recent URL history in a form that fits the Windows window.
5. **Appearance.** Let the app follow Windows and offer a light or dark override, like the theme choices in yoinks.

Verify each step on Windows, including paths with non-Latin characters and cancellation if the download or conversion is active. The browser sign-in step also needs a test with an Instagram session.
