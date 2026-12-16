import type { Lang } from './i18n';

export type FormatPresetId =
  | 'mp4_720p'
  | 'mp4_1080p'
  | 'mp4_best'
  | 'mp4_480p'
  | 'mkv_best'
  | 'webm_best'
  | 'audio_mp3'
  | 'audio_m4a'
  | 'audio_opus';

export interface FormatOption {
  id: FormatPresetId;
  shortLabel: string;
  en: string;
  ar: string;
}

export interface FormatGroup {
  enLabel: string;
  arLabel: string;
  options: FormatOption[];
}

export const FORMAT_GROUPS: FormatGroup[] = [
  {
    enLabel: 'MP4 Video (Recommended)',
    arLabel: 'فيديو MP4 (موصى به)',
    options: [
      { id: 'mp4_720p', shortLabel: 'MP4 720p', en: 'MP4 — 720p HD (Universal)', ar: 'MP4 — جودة 720p متوافقة' },
      { id: 'mp4_1080p', shortLabel: 'MP4 1080p', en: 'MP4 — 1080p Full HD', ar: 'MP4 — جودة 1080p عالية' },
      { id: 'mp4_best', shortLabel: 'MP4 Best', en: 'MP4 — Best Available', ar: 'MP4 — أعلى جودة متاحة' },
      { id: 'mp4_480p', shortLabel: 'MP4 480p', en: 'MP4 — 480p Data Saver', ar: 'MP4 — جودة 480p موفّرة' },
    ],
  },
  {
    enLabel: 'Other Video Formats',
    arLabel: 'صيغ فيديو أخرى',
    options: [
      { id: 'mkv_best', shortLabel: 'MKV', en: 'MKV — Best Quality', ar: 'MKV — أعلى جودة' },
      { id: 'webm_best', shortLabel: 'WebM', en: 'WebM — Best Quality', ar: 'WebM — أعلى جودة' },
    ],
  },
  {
    enLabel: 'Audio Only',
    arLabel: 'صوت فقط',
    options: [
      { id: 'audio_mp3', shortLabel: 'MP3', en: 'MP3 — Audio Only (192k)', ar: 'MP3 — صوت فقط' },
      { id: 'audio_m4a', shortLabel: 'M4A', en: 'M4A — AAC Audio Only', ar: 'M4A — صوت فقط عالي النقاء' },
      { id: 'audio_opus', shortLabel: 'Opus', en: 'Opus — Compact Audio Only', ar: 'Opus — صوت فقط بحجم صغير' },
    ],
  },
];

const OPTION_MAP = new Map<string, FormatOption>(
  FORMAT_GROUPS.flatMap((g) => g.options.map((opt) => [opt.id, opt]))
);

export function isFormatPresetId(val: unknown): val is FormatPresetId {
  return typeof val === 'string' && OPTION_MAP.has(val);
}

export function getFormatShortLabel(id: string): string {
  return OPTION_MAP.get(id)?.shortLabel ?? 'MP4 720p';
}

export function getFormatOptionLabel(id: FormatPresetId, lang: Lang): string {
  const opt = OPTION_MAP.get(id);
  if (!opt) return 'MP4 — 720p';
  return lang === 'ar' ? opt.ar : opt.en;
}
