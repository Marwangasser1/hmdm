use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormatPreset {
    #[default]
    Mp4720p,
    Mp41080p,
    Mp4Best,
    Mp4480p,
    MkvBest,
    WebmBest,
    AudioMp3,
    AudioM4a,
    AudioOpus,
}

const ALL_FORMAT_PRESETS: [FormatPreset; 9] = [
    FormatPreset::Mp4720p,
    FormatPreset::Mp41080p,
    FormatPreset::Mp4Best,
    FormatPreset::Mp4480p,
    FormatPreset::MkvBest,
    FormatPreset::WebmBest,
    FormatPreset::AudioMp3,
    FormatPreset::AudioM4a,
    FormatPreset::AudioOpus,
];

impl FormatPreset {
    pub fn all() -> &'static [FormatPreset] {
        &ALL_FORMAT_PRESETS
    }

    pub fn from_id(id: &str) -> Self {
        match id.trim().to_ascii_lowercase().as_str() {
            "mp4_720p" => Self::Mp4720p,
            "mp4_1080p" => Self::Mp41080p,
            "mp4_best" => Self::Mp4Best,
            "mp4_480p" => Self::Mp4480p,
            "mkv_best" => Self::MkvBest,
            "webm_best" => Self::WebmBest,
            "audio_mp3" => Self::AudioMp3,
            "audio_m4a" => Self::AudioM4a,
            "audio_opus" => Self::AudioOpus,
            _ => Self::Mp4720p,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Mp4720p => "mp4_720p",
            Self::Mp41080p => "mp4_1080p",
            Self::Mp4Best => "mp4_best",
            Self::Mp4480p => "mp4_480p",
            Self::MkvBest => "mkv_best",
            Self::WebmBest => "webm_best",
            Self::AudioMp3 => "audio_mp3",
            Self::AudioM4a => "audio_m4a",
            Self::AudioOpus => "audio_opus",
        }
    }

    pub fn yt_dlp_args(self) -> &'static [&'static str] {
        match self {
            Self::Mp4720p => &[
                "-S",
                "res:720,vcodec:h264,acodec:m4a",
                "--merge-output-format",
                "mp4",
            ],
            Self::Mp41080p => &[
                "-S",
                "res:1080,vcodec:h264,acodec:m4a",
                "--merge-output-format",
                "mp4",
            ],
            Self::Mp4Best => &["-S", "ext:mp4:m4a", "--merge-output-format", "mp4"],
            Self::Mp4480p => &[
                "-S",
                "res:480,vcodec:h264,acodec:m4a",
                "--merge-output-format",
                "mp4",
            ],
            Self::MkvBest => &["-f", "bv*+ba/b", "--merge-output-format", "mkv"],
            Self::WebmBest => &[
                "-f",
                "bv*[ext=webm]+ba[ext=webm]/bv*+ba/b",
                "--merge-output-format",
                "webm",
            ],
            Self::AudioMp3 => &["-x", "--audio-format", "mp3", "--audio-quality", "192K"],
            Self::AudioM4a => &["-x", "--audio-format", "m4a", "--audio-quality", "0"],
            Self::AudioOpus => &["-x", "--audio-format", "opus", "--audio-quality", "0"],
        }
    }

    pub fn is_audio_only(self) -> bool {
        matches!(self, Self::AudioMp3 | Self::AudioM4a | Self::AudioOpus)
    }
}
