# Plunk

Download a full video, save just the part you want, or extract an MP3.

**[Download for Windows x64](https://github.com/SuperProCoolName/plunk/releases/latest)**

![Plunk in dark mode, with controls for pasting a video link, choosing a format, trimming, and selecting a destination](docs/plunk-dark.png)

## Get started

1. **Extract the ZIP** to a folder you can write to.
2. **Run `Setup tools.cmd`** while online. It downloads yt-dlp, FFmpeg and Deno into the `tools` folder next to Plunk.
3. **Open `plunk.exe` and click Paste** to load formats from the copied link. If you type the link, press Enter or click **Show formats**.
4. Choose a format and a destination, then click **Download**. Use **Open file** or **Open folder** when it finishes.

## Common tasks

| To… | In Plunk |
| --- | --- |
| Save a clip | Expand **Trim video**. For a 30-second clip, try `1:20` to `1:50`. Times can be seconds, `M:SS` or `H:MM:SS`. |
| Save audio | Choose **Audio · MP3** from the format list. |
| Download from a recent link | Open **History**, select a link and click **Use link**. Plunk remembers up to 50 distinct links from successful downloads. |
| Set a default quality or theme | Open **Settings**. **Preferred quality** preselects a format when available. Choose **System**, **Light** or **Dark** under **Theme**. |

## Updates

- **Plunk**. In **Settings**, click **Check for Plunk updates**, then **Install update** when a new release is available. Plunk verifies the ZIP and restarts. Settings, history and the `tools` folder are kept.
- **yt-dlp**. Click **Update yt-dlp** in **Settings** to update the copy installed by Plunk. Plunk also checks at startup if at least seven days have passed since its last check.

**Upgrading from 0.1.7 or earlier?** Close Plunk and replace the old EXE files with the ones from the new Windows ZIP. Keep your existing `tools` folder.

## More help

<details>
<summary>Browser sign-in</summary>

- **Signed out** is the default.
- For a video that needs an account, sign in on the video site in your browser and choose **Retry with Firefox** or the browser Plunk offers. The retry applies to that link.
- Under **Settings → Browser cookies**, choose a specific browser or **Automatic**. Automatic mode prefers an existing Firefox profile and starts signed out for ordinary YouTube links. If cookies fail, Plunk can retry signed out.

</details>

<details>
<summary>File sizes, formats and storage</summary>

- The format list estimates the finished file size with audio and the selected time range. Clip sizes can vary because FFmpeg re-encodes the video. Clips require a finished recording.
- FFmpeg handles audio and video merging and MP3 conversion. Without it, you can select the available individual streams.
- Plunk checks available disk space when it can estimate the peak usage. Existing files are preserved. Temporary download files are cleaned up after completion, cancellation or a handled error.
- Preferences and recent links live in `%APPDATA%\Plunk\config`.

</details>

<details>
<summary>Command line</summary>

From the extracted folder in PowerShell, replace the example URL with your video link.

```powershell
# Save a clip at up to 1080p
.\plunk-cli.exe --cut 1:20:00-1:22:30 --quality 1080 "https://example.com/video"

# Save as MP3 in a specific folder
.\plunk-cli.exe --quality mp3 --out "D:\Music" "https://example.com/video"

# Let Plunk choose a browser profile when needed
.\plunk-cli.exe --cookies auto "https://example.com/video"

.\plunk-cli.exe --help
.\plunk-cli.exe --update
```

`--update` updates the Plunk-managed copy of yt-dlp on Windows x64. If you installed yt-dlp through PATH, update it using its original package manager.

</details>

<details>
<summary>Build from source</summary>

Install stable Rust with Cargo and a linker. On Windows, the default Rust MSVC toolchain uses the Visual Studio C++ Build Tools.

```powershell
cargo test --locked
cargo build --release --locked
.\setup-tools.ps1 -Destination .\target\release\tools
.\target\release\plunk.exe
```

On Linux, build the CLI with `cargo build --release --locked --bin plunk-cli`. Put yt-dlp, ffmpeg, ffprobe and Deno on PATH.

To package the Windows build, keep both release executables, both setup scripts, this README, its screenshot under `docs/` and third-party notices together.

Plunk uses [yt-dlp](https://github.com/yt-dlp/yt-dlp), [Gyan's FFmpeg builds](https://github.com/GyanD/codexffmpeg) and [Deno](https://github.com/denoland/deno).

</details>
