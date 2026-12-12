use crate::Clip;
use serde_json::Value;
use std::collections::BTreeMap;

const MP3_BYTES_PER_SECOND: f64 = 30_625.0;

#[derive(Clone)]
pub struct FormatChoice {
    pub label: String,
    pub height: Option<u64>,
    pub audio_only: bool,
    pub(crate) selector: String,
    pub(crate) merge: bool,
    pub(crate) mp3: bool,
    pub(crate) disk_bytes: Option<u64>,
}

struct Stream<'a> {
    info: &'a Value,
    id: &'a str,
    video: bool,
    audio: bool,
    segmented: bool,
}

impl<'a> Stream<'a> {
    fn new(info: &'a Value, can_convert: bool) -> Option<Self> {
        let id = info["format_id"].as_str()?;
        if id.is_empty()
            || id.contains(['\'', '"', '\\', '[', ']', '\r', '\n'])
            || info["has_drm"] == true
        {
            return None;
        }
        let protocol = info["protocol"].as_str().unwrap_or_default();
        if !can_convert && matches!(protocol, "m3u8" | "http_dash_segments_generator") {
            return None;
        }
        let video = match info["vcodec"].as_str() {
            Some(codec) => codec != "none",
            None => {
                info["height"].is_number()
                    || info["width"].is_number()
                    || info["video_ext"].as_str().is_some_and(|ext| ext != "none")
            }
        };
        let audio = match info["acodec"].as_str() {
            Some(codec) => codec != "none",
            None => {
                info["audio_channels"].is_number()
                    || info["abr"].is_number()
                    || info["asr"].is_number()
                    || info["audio_ext"].as_str().is_some_and(|ext| ext != "none")
            }
        };
        (video || audio).then_some(Self {
            info,
            id,
            video,
            audio,
            segmented: protocol.contains("m3u8"),
        })
    }

    fn ext(&self) -> &str {
        self.info["ext"].as_str().unwrap_or("original")
    }

    fn selector(&self) -> String {
        format!("best*[format_id='{}']", self.id)
    }
}

pub(crate) fn duration(meta: &Value) -> Option<f64> {
    meta["duration"]
        .as_f64()
        .filter(|n| *n > 0.0 && n.is_finite())
}

pub(crate) fn stream_bytes(stream: &Value, duration: Option<f64>) -> Option<f64> {
    ["filesize", "filesize_approx"]
        .into_iter()
        .find_map(|field| stream[field].as_f64().filter(|n| *n > 0.0))
        .or_else(|| bitrate_bytes(stream, duration?))
}

fn bitrate_bytes(stream: &Value, seconds: f64) -> Option<f64> {
    let rate = ["tbr", "vbr", "abr"]
        .into_iter()
        .find_map(|field| stream[field].as_f64().filter(|n| *n > 0.0))?;
    Some(rate * 125.0 * seconds)
}

fn range_bytes(stream: &Value, duration: Option<f64>, clip: Option<Clip>) -> Option<f64> {
    match (duration, clip) {
        (None, Some(clip)) => bitrate_bytes(stream, (clip.end - clip.start) as f64),
        _ => scaled_bytes(stream_bytes(stream, duration), duration, clip),
    }
}

pub(crate) fn scaled_bytes(
    bytes: Option<f64>,
    duration: Option<f64>,
    clip: Option<Clip>,
) -> Option<f64> {
    let scale = match clip {
        Some(clip) => ((clip.end - clip.start) as f64 / duration?).min(1.0),
        None => 1.0,
    };
    Some(bytes? * scale)
}

pub(crate) fn peak_bytes(
    source: Option<f64>,
    duration: Option<f64>,
    clip: Option<Clip>,
    merge: bool,
    mp3: bool,
) -> Option<u64> {
    let source = source?;
    let extra = if mp3 {
        clip_seconds(duration, clip)? * 40_000.0
    } else if merge || clip.is_some() {
        source
    } else {
        0.0
    };
    Some(((source + extra) * 1.10).ceil() as u64)
}

fn clip_seconds(duration: Option<f64>, clip: Option<Clip>) -> Option<f64> {
    clip.map(|c| (c.end - c.start) as f64).or(duration)
}

fn with_size(label: String, bytes: Option<f64>) -> String {
    match bytes {
        Some(bytes) if bytes >= 1_073_741_824.0 => {
            format!("{label} · ~{:.2} GiB", bytes / 1_073_741_824.0)
        }
        Some(bytes) if bytes >= 1_048_576.0 => format!("{label} · ~{:.1} MiB", bytes / 1_048_576.0),
        Some(bytes) => format!("{label} · ~{:.0} KiB", (bytes / 1024.0).ceil()),
        None => format!("{label} · Size unknown"),
    }
}

pub(crate) fn choices(meta: &Value, clip: Option<Clip>, can_convert: bool) -> Vec<FormatChoice> {
    let duration = duration(meta);
    let streams: Vec<_> = meta["formats"]
        .as_array()
        .map(Vec::as_slice)
        .filter(|formats| !formats.is_empty())
        .unwrap_or_else(|| std::slice::from_ref(meta))
        .iter()
        .filter_map(|info| Stream::new(info, can_convert))
        .collect();
    let audio_only = || {
        streams
            .iter()
            .filter(|stream| stream.audio && !stream.video)
    };
    let audio = audio_only().max_by_key(|stream| !stream.segmented);
    let merge_audio = audio_only().max_by_key(|stream| (!stream.segmented, stream.ext() == "m4a"));
    let mut by_height = BTreeMap::<Option<u64>, Vec<&Stream>>::new();
    for stream in streams.iter().filter(|stream| stream.video) {
        let height = stream.info["height"].as_u64().filter(|&value| value > 0);
        by_height.entry(height).or_default().push(stream);
    }
    let mut choices = Vec::new();
    for (height, streams) in by_height.into_iter().rev() {
        // yt-dlp returns streams from least to most preferred. Prefer a
        // direct copy at a given resolution over its segmented equivalent.
        let video = streams
            .into_iter()
            .max_by_key(|stream| {
                (
                    stream.audio || (can_convert && merge_audio.is_some()),
                    !stream.segmented,
                )
            })
            .unwrap();
        let silent = video.info["acodec"] == "none";
        let audio = merge_audio.filter(|_| can_convert && !video.audio && silent);
        let mut selector = video.selector();
        let mut bytes = range_bytes(video.info, duration, clip);
        if let Some(audio) = audio {
            selector.push('+');
            selector.push_str(&audio.selector());
            bytes = bytes
                .zip(range_bytes(audio.info, duration, clip))
                .map(|(video, audio)| video + audio);
        }
        let label = height.map_or_else(|| "Video".to_string(), |height| format!("{height}p"));
        let ext = if audio.is_some() { "mp4" } else { video.ext() };
        let sound = if silent && audio.is_none() {
            " · No sound"
        } else {
            ""
        };
        choices.push(FormatChoice {
            label: with_size(format!("{label} · {ext}{sound}"), bytes),
            height,
            selector,
            audio_only: false,
            merge: audio.is_some(),
            mp3: false,
            disk_bytes: peak_bytes(bytes, duration, clip, audio.is_some(), false),
        });
    }
    let audio = audio.or_else(|| {
        can_convert
            .then(|| {
                streams.iter().rfind(|stream| {
                    stream.audio || (stream.video && stream.info["acodec"].is_null())
                })
            })
            .flatten()
    });
    if let Some(audio) = audio {
        let bytes = range_bytes(audio.info, duration, clip);
        let (label, displayed_bytes) = if can_convert {
            (
                "Audio · MP3".to_string(),
                clip_seconds(duration, clip).map(|seconds| seconds * MP3_BYTES_PER_SECOND),
            )
        } else {
            (format!("Audio · {} (original)", audio.ext()), bytes)
        };
        choices.push(FormatChoice {
            label: with_size(label, displayed_bytes),
            height: None,
            selector: audio.selector(),
            audio_only: true,
            merge: false,
            mp3: can_convert,
            disk_bytes: peak_bytes(bytes, duration, clip, false, can_convert),
        });
    }
    choices
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn clip_estimate_counts_the_audio_that_will_be_merged() {
        let metadata = json!({
            "duration": 100,
            "formats": [
                {"format_id":"audio", "ext":"m4a", "vcodec":"none", "acodec":"aac", "filesize":10_000_000},
                {"format_id":"direct", "ext":"mp4", "vcodec":"h264", "acodec":"none", "height":1080, "filesize":90_000_000},
                {"format_id":"hls", "ext":"mp4", "vcodec":"h264", "acodec":"none", "height":1080, "protocol":"m3u8_native"}
            ]
        });
        let choices = choices(&metadata, Some(Clip { start: 10, end: 20 }), true);
        assert_eq!(choices.len(), 2);
        assert_eq!(choices[0].label, "1080p · mp4 · ~9.5 MiB");
        assert_eq!(
            choices[0].selector,
            "best*[format_id='direct']+best*[format_id='audio']"
        );
        assert!((22_000_000..=22_000_001).contains(&choices[0].disk_bytes.unwrap()));
        assert!(choices[1].label.starts_with("Audio · MP3 · ~"));
    }

    #[test]
    fn without_ffmpeg_formats_offer_muxed_video_and_original_audio() {
        let metadata = json!({
            "formats": [
                {"format_id":"aac", "ext":"m4a", "vcodec":"none", "acodec":"aac"},
                {"format_id":"muxed", "ext":"mp4", "vcodec":"h264", "acodec":"aac", "height":720},
                {"format_id":"silent", "ext":"mp4", "vcodec":"h264", "acodec":"none", "height":720},
                {"format_id":"silent4k", "ext":"mp4", "vcodec":"h264", "acodec":"none", "height":2160}
            ]
        });
        let choices = choices(&metadata, None, false);
        assert_eq!(choices.len(), 3);
        assert!(choices[0].label.contains("No sound"));
        assert_eq!(choices[1].selector, "best*[format_id='muxed']");
        assert_eq!(choices[1].label, "720p · mp4 · Size unknown");
        assert_eq!(choices[2].label, "Audio · m4a (original) · Size unknown");
        assert!(choices.iter().all(|choice| !choice.merge && !choice.mp3));
    }
}
