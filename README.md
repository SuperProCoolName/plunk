# Plunk

Plunk saves a video, a timed clip or an MP3 to a folder on your computer. The Windows window and command-line program share the same Rust download code. Both use yt-dlp for site support, FFmpeg for media processing and Deno for YouTube extraction.

## Run on Windows

1. Extract the Windows x64 ZIP to a writable folder.
2. Double-click **Setup tools.cmd** while connected to the internet. This downloads checksum-verified tools into the application folder. Once setup finishes you can move the whole folder together.
3. Open **plunk.exe**. Click **Paste** to load formats for a copied link. If you type the link, press Enter or click **Show formats**. To reuse a link, open **History**, select it, and click **Use link**.
4. Choose a format and a destination. To save a clip, expand **Trim video** and enter both times. For example, enter `1:20:00` and `1:22:30` to save two minutes and thirty seconds. The fields accept seconds, minutes and seconds, or hours, minutes and seconds.
5. Click **Download**. When the file is ready, use **Open file** or **Open folder**.

The format list estimates the size of the finished file, including the audio track and any time range you entered. Clip sizes can vary because FFmpeg re-encodes the video. A format shows **Size unknown** when Plunk lacks enough information to estimate it. Without FFmpeg, the list offers individual streams and marks video without sound and audio in its original format.

In **Settings** you can choose a preferred quality, browser and theme. The preferred quality preselects a format when the list opens. **System** follows the Windows app theme as it changes. Windows High Contrast takes priority, and Windows provides the appearance of its own dialogs.

## Update Plunk

On Windows x64, open **Settings** and click **Check for Plunk updates**. If a new version is available, click **Install update**. Plunk verifies the GitHub release ZIP, updates both executables and restarts. Settings, recent links and the existing `tools` folder are kept.

To upgrade from a version before 0.1.8, close Plunk and replace the old executables with the ones from the new Windows x64 ZIP. Keep the existing `tools` folder alongside them.

## Browser cookies

The default mode is **Signed out**. Choose **Automatic** under **Browser cookies** to let Plunk pick a browser with an existing profile, starting with Firefox. In this mode, ordinary YouTube links start signed out. If automatic cookies are unreadable or the site rejects the session, Plunk can retry signed out.

If a video requires an account, sign in on the site in your browser and choose **Retry with Firefox** or the other browser offered. You can also choose a specific browser in **Settings**. A one-time retry applies to the current link. Cookie access depends on the browser and its operating-system protections.

Plunk saves the destination and preferences when you close the window. Preferences are stored in `%APPDATA%\Plunk\config\settings.json`. **History** keeps up to 50 distinct links from successful downloads in `%APPDATA%\Plunk\config\history.json`.

## Command line

From the extracted folder in PowerShell, replace the example URL with your video link.

```powershell
.\plunk-cli.exe --cut 1:20:00-1:22:30 --quality 1080 "https://example.com/video"
.\plunk-cli.exe --quality mp3 --out "D:\Music" "https://example.com/video"
.\plunk-cli.exe --cookies auto "https://example.com/video"
.\plunk-cli.exe --help
.\plunk-cli.exe --update
```

Quality choices are best available, up to 1080p, up to 720p or MP3. The video format follows the source for a single stream. When video and audio need merging, Plunk requests MP4. Clip boundaries use FFmpeg re-encoding. Transfer size and seeking depend on the site and media format. Clips require a finished recording.

## Update yt-dlp

In **Settings**, click **Update yt-dlp** or run `plunk-cli --update` to install the latest stable version for the Windows x64 copy created by **Setup tools.cmd**. The window also checks in the background when opened if the last check was at least seven days ago. Plunk verifies the downloaded ZIP's SHA-256 checksum and tests the new executable before using it. New links use the updated copy. Update tools installed through PATH with their original package manager.

## Files and disk space

Before downloading, Plunk compares free space on the destination drive with the estimated peak usage of the selected tracks, clip length and processing files. It includes a 10% margin. Size and bitrate information can be incomplete. If an estimate is unavailable, the download can proceed and the drive can still fill up. Downloads use a temporary subfolder on the destination drive. Completion, cancellation and handled errors clean it up. Existing output files are preserved.

## Build from source

Install stable Rust with Cargo and a linker for your target. On Windows, the default Rust MSVC toolchain uses the Visual Studio C++ Build Tools.

```powershell
cargo test --locked
cargo build --release --locked
.\setup-tools.ps1 -Destination .\target\release\tools
.\target\release\plunk.exe
```

On Linux the CLI can be built with `cargo build --release --locked --bin plunk-cli`. Provide yt-dlp, ffmpeg, ffprobe and Deno on PATH. The graphical interface uses native Windows controls.

To assemble the Windows package, place the two release executables, both setup scripts and README together. The install script pins tool versions and hashes. Sources and release downloads are maintained by [yt-dlp](https://github.com/yt-dlp/yt-dlp), [Gyan's FFmpeg builds](https://github.com/GyanD/codexffmpeg) and [Deno](https://github.com/denoland/deno). The Windows ZIP includes third-party notices for the Rust build.
