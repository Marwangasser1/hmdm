const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const rules = require('../extensions/browser-mv3/media_rules.js');

function readFixture(name) {
  return fs.readFileSync(
    path.join(__dirname, 'fixtures', 'extension', name),
    'utf8'
  );
}

test('classifyMediaUrl detects manifests, direct video, subtitles and skips segment chunks', () => {
  assert.deepEqual(
    rules.classifyMediaUrl('https://cdn.example.com/live/master.m3u8?tok=1', ''),
    { kind: 'hls', isManifest: true }
  );
  assert.deepEqual(
    rules.classifyMediaUrl('https://cdn.example.com/vod/stream', 'application/dash+xml'),
    { kind: 'dash', isManifest: true }
  );
  assert.deepEqual(
    rules.classifyMediaUrl('https://cdn.example.com/files/movie.mp4', 'video/mp4'),
    { kind: 'direct', isManifest: false }
  );
  assert.deepEqual(
    rules.classifyMediaUrl('https://cdn.example.com/subs/ar.vtt', 'text/vtt'),
    { kind: 'subtitle', isManifest: false }
  );
  assert.equal(rules.classifyMediaUrl('https://cdn.example.com/seg_001.ts', 'video/mp2t'), null);
  assert.equal(rules.classifyMediaUrl('https://cdn.example.com/seg_002.m4s', 'video/iso.segment'), null);
});

test('analyzeHlsManifest distinguishes pre-roll ads from >5m feature, detects DRM and subtitles', () => {
  const preroll = rules.analyzeHlsManifest(
    readFixture('sample_hls_preroll.m3u8'),
    'https://cdn.example.com/ad/preroll.m3u8'
  );
  assert.equal(preroll.durationSeconds, 30);
  assert.equal(preroll.isMainFeature, false);
  assert.equal(preroll.isLikelyAd, true);
  assert.equal(preroll.isDrm, false);

  const feature = rules.analyzeHlsManifest(
    readFixture('sample_hls_feature.m3u8'),
    'https://cdn.example.com/movie/index.m3u8'
  );
  assert.equal(feature.durationSeconds, 360);
  assert.equal(feature.isMainFeature, true);
  assert.equal(feature.isLikelyAd, false);
  assert.equal(feature.isDrm, false);
  assert.equal(feature.subtitles.length, 1);
  assert.equal(feature.subtitles[0].url, 'https://cdn.example.com/movie/subs_ar.vtt');
  assert.equal(feature.subtitles[0].language, 'ar');

  const drm = rules.analyzeHlsManifest(
    readFixture('sample_hls_drm.m3u8'),
    'https://cdn.example.com/drm/index.m3u8'
  );
  assert.equal(drm.isDrm, true);
  assert.ok(drm.drmSystem && drm.drmSystem.length > 0);
});

test('analyzeDashManifest parses ISO-8601 duration and Widevine CENC ContentProtection', () => {
  const dash = rules.analyzeDashManifest(readFixture('sample_dash_drm.mpd'));
  assert.equal(dash.durationSeconds, 750);
  assert.equal(dash.isMainFeature, true);
  assert.equal(dash.isDrm, true);
  assert.match(dash.drmSystem, /widevine|cenc/i);
});

test('upsertTabMedia deduplicates, merges headers, caps ring buffer, and ranks main feature over pre-roll', () => {
  let list = [];
  list = rules.upsertTabMedia(list, {
    url: 'https://cdn.example.com/ad/preroll.m3u8',
    kind: 'hls',
    durationSeconds: 30,
    isLikelyAd: true,
    isMainFeature: false,
    headers: { Referer: 'https://site.example/' },
  }, 25);

  list = rules.upsertTabMedia(list, {
    url: 'https://cdn.example.com/movie/feature.m3u8',
    kind: 'hls',
    durationSeconds: 360,
    isLikelyAd: false,
    isMainFeature: true,
    headers: { Referer: 'https://site.example/', Origin: 'https://site.example' },
  }, 25);

  assert.equal(list.length, 2);
  assert.equal(list[0].url, 'https://cdn.example.com/movie/feature.m3u8');

  // Re-upserting with additional header preserves priority and merges headers.
  list = rules.upsertTabMedia(list, {
    url: 'https://cdn.example.com/movie/feature.m3u8',
    kind: 'hls',
    headers: { Authorization: 'Bearer tok' },
  }, 25);
  assert.equal(list.length, 2);
  assert.equal(list[0].headers.Authorization, 'Bearer tok');
  assert.equal(list[0].headers.Referer, 'https://site.example/');

  // Ring buffer cap enforcement
  let capped = [];
  for (let i = 0; i < 30; i++) {
    capped = rules.upsertTabMedia(capped, {
      url: `https://cdn.example.com/video_${i}.mp4`,
      kind: 'direct',
    }, 25);
  }
  assert.equal(capped.length, 25);
});

test('shouldInterceptBrowserDownload enforces scheme, extension, size >= 512KB, and toggle', () => {
  assert.equal(
    rules.shouldInterceptBrowserDownload(
      { url: 'https://cdn.example.com/releases/archive.zip', filename: 'archive.zip', fileSize: 2 * 1024 * 1024 },
      { interceptDownloads: true }
    ),
    true
  );
  assert.equal(
    rules.shouldInterceptBrowserDownload(
      { url: 'https://cdn.example.com/releases/setup.exe', fileSize: -1 },
      { interceptDownloads: true }
    ),
    true
  );
  assert.equal(
    rules.shouldInterceptBrowserDownload(
      { url: 'https://cdn.example.com/releases/archive.zip', fileSize: 10 * 1024 * 1024 },
      { interceptDownloads: false }
    ),
    false
  );
  assert.equal(
    rules.shouldInterceptBrowserDownload(
      { url: 'blob:https://example.com/1234', filename: 'video.mp4', fileSize: 5 * 1024 * 1024 },
      { interceptDownloads: true }
    ),
    false
  );
  assert.equal(
    rules.shouldInterceptBrowserDownload(
      { url: 'data:text/plain;base64,SGVsbG8=', filename: 'notes.txt', fileSize: 12 },
      { interceptDownloads: true }
    ),
    false
  );
  assert.equal(
    rules.shouldInterceptBrowserDownload(
      { url: 'https://cdn.example.com/small.pdf', filename: 'small.pdf', fileSize: 128 * 1024 },
      { interceptDownloads: true }
    ),
    false
  );
  assert.equal(
    rules.shouldInterceptBrowserDownload(
      { url: 'https://example.com/page.html', filename: 'page.html', fileSize: 2 * 1024 * 1024 },
      { interceptDownloads: true }
    ),
    false
  );
});

test('isHostHidden matches exact and subdomain hostnames case-insensitively', () => {
  const hidden = ['Example.COM', 'docs.site.org'];
  assert.equal(rules.isHostHidden('example.com', hidden), true);
  assert.equal(rules.isHostHidden('www.example.com', hidden), true);
  assert.equal(rules.isHostHidden('docs.site.org', hidden), true);
  assert.equal(rules.isHostHidden('other-example.com', hidden), false);
  assert.equal(rules.isHostHidden('', hidden), false);
});

test('isEncryptedWebAppHost matches encrypted messaging web app hosts and subdomains', () => {
  assert.equal(rules.isEncryptedWebAppHost('web.whatsapp.com'), true);
  assert.equal(rules.isEncryptedWebAppHost('WEB.WHATSAPP.COM.'), true);
  assert.equal(rules.isEncryptedWebAppHost('sub.web.telegram.org'), true);
  assert.equal(rules.isEncryptedWebAppHost('example.com'), false);
  assert.equal(rules.isEncryptedWebAppHost(''), false);
});

test('isEncryptedSwMediaUrl detects SW media paths while excluding root page and external hosts', () => {
  assert.equal(rules.isEncryptedSwMediaUrl('https://web.whatsapp.com/stream/video.mp4'), true);
  assert.equal(rules.isEncryptedSwMediaUrl('https://web.telegram.org/k/stream/123'), true);
  assert.equal(rules.isEncryptedSwMediaUrl('https://web.whatsapp.com/'), false);
  assert.equal(rules.isEncryptedSwMediaUrl('https://web.whatsapp.com'), false);
  assert.equal(rules.isEncryptedSwMediaUrl('https://cdn.example.com/movie.mp4'), false);
  assert.equal(rules.isEncryptedSwMediaUrl('blob:https://web.whatsapp.com/abc'), false);
});

test('shouldInterceptBrowserDownload skips encrypted SW media URLs even when interception is enabled', () => {
  assert.equal(
    rules.shouldInterceptBrowserDownload(
      { url: 'https://web.whatsapp.com/stream/status.mp4', filename: 'status.mp4', fileSize: 2 * 1024 * 1024 },
      { interceptDownloads: true }
    ),
    false
  );
  assert.equal(
    rules.shouldInterceptBrowserDownload(
      { url: 'https://web.telegram.org/k/stream/clip.mp4', fileSize: 5 * 1024 * 1024 },
      { interceptDownloads: true }
    ),
    false
  );
});

test('extensionFromMime maps video and audio MIME types cleanly', () => {
  assert.equal(rules.extensionFromMime('video/mp4'), '.mp4');
  assert.equal(rules.extensionFromMime('video/webm; codecs=vp9'), '.webm');
  assert.equal(rules.extensionFromMime('video/quicktime'), '.mov');
  assert.equal(rules.extensionFromMime('video/x-matroska'), '.mkv');
  assert.equal(rules.extensionFromMime('audio/mpeg'), '.mp3');
  assert.equal(rules.extensionFromMime(''), '.mp4');
  assert.equal(rules.extensionFromMime('application/octet-stream'), '.mp4');
});

test('buildLocalVideoFilename sanitizes title unread count and illegal Windows characters', () => {
  const fixedDate = new Date(2026, 11, 17, 15, 35, 9);
  assert.equal(
    rules.buildLocalVideoFilename('(3) WhatsApp', 'web.whatsapp.com', 'video/mp4', fixedDate),
    'WhatsApp_20261217-153509.mp4'
  );
  assert.equal(
    rules.buildLocalVideoFilename('(12) Status: <Demo> / Clip?', 'web.whatsapp.com', 'video/webm; codecs=vp9', fixedDate),
    'Status Demo Clip_20261217-153509.webm'
  );
  assert.equal(
    rules.buildLocalVideoFilename('', 'web.whatsapp.com', 'video/mp4', fixedDate),
    'web_whatsapp_com_20261217-153509.mp4'
  );
});

test('formatQualityOptionLabel formats video codecs, containers, sizes, and audio-only entries', () => {
  assert.equal(
    rules.formatQualityOptionLabel({
      height: 1080,
      container: 'mp4',
      vcodec: 'avc1.640028',
      filesize_bytes: 240 * 1024 * 1024,
      is_audio_only: false,
    }),
    '1080p MP4 (H.264) — 240 MB'
  );
  assert.equal(
    rules.formatQualityOptionLabel({
      height: 720,
      ext: 'webm',
      vcodec: 'vp09.00.31.08',
      filesize_bytes: 1.5 * 1024 * 1024 * 1024,
      is_audio_only: false,
    }),
    '720p WEBM (VP9) — 1.5 GB'
  );
  assert.equal(
    rules.formatQualityOptionLabel({
      height: 480,
      container: 'mp4',
      vcodec: 'none',
      is_audio_only: false,
    }),
    '480p MP4'
  );
  assert.equal(
    rules.formatQualityOptionLabel({
      container: 'mp3',
      is_audio_only: true,
      abr: 192,
    }),
    'MP3 — Audio Only (192K)'
  );
  assert.equal(
    rules.formatQualityOptionLabel({
      container: 'mp3',
      is_audio_only: true,
      label: 'MP3 Audio (192K)',
      filesize_bytes: 4 * 1024 * 1024,
    }),
    'MP3 — Audio Only (192K) — 4 MB'
  );
  assert.equal(
    rules.formatQualityOptionLabel({
      container: 'm4a',
      is_audio_only: true,
    }),
    'M4A — Audio Only'
  );
  assert.equal(rules.formatQualityOptionLabel(null), 'Best Available');
});

test('mapFormatToPreset maps probed formats to canonical HMDM format presets', () => {
  assert.equal(rules.mapFormatToPreset({ height: 2160, container: 'mp4', is_audio_only: false }), 'mp4_best');
  assert.equal(rules.mapFormatToPreset({ height: 1080, container: 'mp4', is_audio_only: false }), 'mp4_1080p');
  assert.equal(rules.mapFormatToPreset({ height: 720, container: 'mp4', is_audio_only: false }), 'mp4_720p');
  assert.equal(rules.mapFormatToPreset({ height: 480, container: 'mp4', is_audio_only: false }), 'mp4_480p');
  assert.equal(rules.mapFormatToPreset({ height: 360, container: 'mp4', is_audio_only: false }), 'mp4_480p');
  assert.equal(rules.mapFormatToPreset({ container: 'mp4', is_audio_only: false }), 'mp4_best');
  assert.equal(rules.mapFormatToPreset({ height: 1080, container: 'mkv', is_audio_only: false }), 'mkv_best');
  assert.equal(rules.mapFormatToPreset({ height: 720, container: 'webm', is_audio_only: false }), 'webm_best');
  assert.equal(rules.mapFormatToPreset({ container: 'mp3', is_audio_only: true }), 'audio_mp3');
  assert.equal(rules.mapFormatToPreset({ container: 'm4a', is_audio_only: true }), 'audio_m4a');
  assert.equal(rules.mapFormatToPreset({ container: 'opus', is_audio_only: true }), 'audio_opus');
  assert.equal(rules.mapFormatToPreset({ container: 'ogg', vcodec: 'none', acodec: 'opus' }), 'audio_opus');
  assert.equal(rules.mapFormatToPreset(null), 'mp4_best');
});

test('createBypassTracker honors TTL, strips hash fragments, consumes one-shot bypass, and prunes expired entries', () => {
  const tracker = rules.createBypassTracker(15000);
  const t0 = 100000;
  tracker.markBypass('https://cdn.example.com/file.zip?sig=1#section', t0);
  assert.equal(tracker.shouldBypass('https://cdn.example.com/file.zip?sig=1', t0 + 1000), true);
  // Consumed after matching once so later unrelated download is still captured.
  assert.equal(tracker.shouldBypass('https://cdn.example.com/file.zip?sig=1', t0 + 2000), false);

  tracker.markBypass('https://cdn.example.com/expired.iso', t0);
  assert.equal(tracker.shouldBypass('https://cdn.example.com/expired.iso', t0 + 15001), false);

  tracker.markBypass('https://cdn.example.com/keep.bin', t0 + 10000);
  tracker.markBypass('https://cdn.example.com/old.bin', t0);
  tracker.prune(t0 + 16000);
  assert.equal(tracker.shouldBypass('https://cdn.example.com/old.bin', t0 + 16000), false);
  assert.equal(tracker.shouldBypass('https://cdn.example.com/keep.bin', t0 + 16000), true);

  assert.equal(tracker.shouldBypass('', t0), false);
  assert.equal(tracker.shouldBypass('not a url', t0), false);
});

test('filterAndDedupePageLinks keeps http/https, resolves relative URLs, strips fragments, dedupes, derives filename/ext, and caps maxCount', () => {
  const raw = [
    { url: '/files/archive.ZIP?dl=1#part1', text: '  Download   Archive  ', tag: ' A ' },
    { url: 'https://example.com/files/archive.ZIP?dl=1#part2', text: 'Duplicate', tag: 'a' },
    { url: 'relative/%D9%83%D8%AA%D8%A7%D8%A8.pdf', text: 'كتاب', tag: 'A' },
    { url: 'mailto:user@example.com', text: 'Email', tag: 'a' },
    { url: 'javascript:void(0)', text: 'JS', tag: 'a' },
    { url: 'blob:https://example.com/uuid-123', text: 'Blob', tag: 'video' },
    { url: 'data:image/png;base64,AAAA', text: 'Data', tag: 'img' },
    { url: 'https://cdn.example.com/media/clip.mp4', text: '  ', tag: 'SOURCE' },
    { url: 'https://example.com/', text: 'Home', tag: 'a' },
    'https://example.com/plain/track.mp3',
  ];

  const out = rules.filterAndDedupePageLinks(raw, 'https://example.com/docs/page.html', 2000);
  assert.equal(out.length, 5);

  assert.deepEqual(out[0], {
    url: 'https://example.com/files/archive.ZIP?dl=1',
    filename: 'archive.ZIP',
    ext: 'zip',
    text: 'Download Archive',
    tag: 'a',
  });
  assert.deepEqual(out[1], {
    url: 'https://example.com/docs/relative/%D9%83%D8%AA%D8%A7%D8%A8.pdf',
    filename: 'كتاب.pdf',
    ext: 'pdf',
    text: 'كتاب',
    tag: 'a',
  });
  assert.deepEqual(out[2], {
    url: 'https://cdn.example.com/media/clip.mp4',
    filename: 'clip.mp4',
    ext: 'mp4',
    text: '',
    tag: 'source',
  });
  assert.deepEqual(out[3], {
    url: 'https://example.com/',
    filename: '',
    ext: '',
    text: 'Home',
    tag: 'a',
  });
  assert.deepEqual(out[4], {
    url: 'https://example.com/plain/track.mp3',
    filename: 'track.mp3',
    ext: 'mp3',
    text: '',
    tag: 'a',
  });

  // Cap check
  const many = [];
  for (let i = 0; i < 10; i++) {
    many.push({ url: `https://example.com/item_${i}.bin`, text: `Item ${i}`, tag: 'a' });
  }
  assert.equal(rules.filterAndDedupePageLinks(many, 'https://example.com/', 4).length, 4);
});
