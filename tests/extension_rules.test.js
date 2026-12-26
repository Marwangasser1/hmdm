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

test('parseMetaEfgParam decodes Instagram/Meta base64url efg metadata safely', () => {
  const videoEfg = Buffer.from(
    JSON.stringify({
      vencode_tag: 'ig-xpvds.story.igwww-C3.dash_baseline_1_v1',
      xpv_asset_id: 1231134829238297,
      duration_s: 30,
      bitrate: 170527,
    })
  ).toString('base64url');
  const videoUrl = `https://instagram.fcai19-7.fna.fbcdn.net/o1/v/t2/f2/m78/AQVid.mp4?efg=${videoEfg}&bytestart=534776&byteend=639478`;
  assert.deepEqual(rules.parseMetaEfgParam(videoUrl), {
    assetId: '1231134829238297',
    durationSeconds: 30,
    bitrate: 170527,
    isAudio: false,
    isProgressive: false,
  });

  const audioEfg = Buffer.from(
    JSON.stringify({
      vencode_tag: 'ig-xpvds.story.igwww-C3.dash_ln_heaac_vbr3_audio',
      xpv_asset_id: 1231134829238297,
      duration_s: 30,
      bitrate: 57518,
    })
  ).toString('base64url');
  const audioUrl = `https://instagram.fcai19-7.fna.fbcdn.net/o1/v/t2/f2/m78/AQAud.mp4?efg=${audioEfg}&bytestart=0&byteend=999`;
  assert.deepEqual(rules.parseMetaEfgParam(audioUrl), {
    assetId: '1231134829238297',
    durationSeconds: 30,
    bitrate: 57518,
    isAudio: true,
    isProgressive: false,
  });

  assert.equal(rules.parseMetaEfgParam('https://example.com/file.mp4'), null);
  assert.equal(rules.parseMetaEfgParam('https://example.com/file.mp4?efg=%%%bad'), null);
});

test('normalizeCapturedMediaRequest strips bytestart/byteend and skips googlevideo chunks', () => {
  assert.equal(
    rules.normalizeCapturedMediaRequest(
      'https://rr1---sn-abc.googlevideo.com/videoplayback?id=1&range=0-1024',
      'video/mp4'
    ),
    null
  );
  assert.equal(
    rules.normalizeCapturedMediaRequest(
      'https://rr1---sn-abc.googlevideo.com/videoplayback?id=1&bytestart=0&byteend=1024',
      'video/mp4'
    ),
    null
  );

  const efgVid = Buffer.from(
    JSON.stringify({
      vencode_tag: 'ig-xpvds.story.dash_baseline_1_v1',
      xpv_asset_id: 999888,
      duration_s: 15,
      bitrate: 250000,
    })
  ).toString('base64url');
  const normalized = rules.normalizeCapturedMediaRequest(
    `https://instagram.fcai19-7.fna.fbcdn.net/o1/v/t2/f2/m78/AQ123.mp4?oh=abc&bytestart=887&byteend=930&efg=${efgVid}`,
    'video/mp4'
  );
  assert.ok(normalized);
  assert.equal(normalized.url.includes('bytestart='), false);
  assert.equal(normalized.url.includes('byteend='), false);
  assert.equal(normalized.assetId, '999888');
  assert.equal(normalized.mediaTrack, 'video');
  assert.equal(normalized.bitrate, 250000);
  assert.equal(normalized.durationSeconds, 15);
  assert.equal(normalized.isProgressive, false);

  const generic = rules.normalizeCapturedMediaRequest(
    'https://cdn.example.com/media/clip.mp4?tok=1&bytestart=0&byteend=5000',
    'video/mp4'
  );
  assert.ok(generic);
  assert.equal(generic.url, 'https://cdn.example.com/media/clip.mp4?tok=1');
  assert.equal(generic.kind, 'direct');
});

test('upsertTabMedia pairs Meta DASH video+audio by assetId and ranks newest active story above older', () => {
  let list = [];
  list = rules.upsertTabMedia(
    list,
    {
      url: 'https://instagram.fcai19-7.fna.fbcdn.net/old_v.mp4',
      kind: 'direct',
      assetId: 'asset-old',
      mediaTrack: 'video',
      bitrate: 100000,
      durationSeconds: 10,
      updatedAt: 1000,
    },
    25
  );
  list = rules.upsertTabMedia(
    list,
    {
      url: 'https://instagram.fcai19-7.fna.fbcdn.net/story_a.mp4',
      kind: 'direct',
      assetId: 'asset-new',
      mediaTrack: 'audio',
      bitrate: 64000,
      durationSeconds: 20,
      updatedAt: 2000,
    },
    25
  );
  list = rules.upsertTabMedia(
    list,
    {
      url: 'https://instagram.fcai19-7.fna.fbcdn.net/story_v_low.mp4',
      kind: 'direct',
      assetId: 'asset-new',
      mediaTrack: 'video',
      bitrate: 120000,
      durationSeconds: 20,
      updatedAt: 2100,
    },
    25
  );
  list = rules.upsertTabMedia(
    list,
    {
      url: 'https://instagram.fcai19-7.fna.fbcdn.net/story_v_high.mp4',
      kind: 'direct',
      assetId: 'asset-new',
      mediaTrack: 'video',
      bitrate: 320000,
      durationSeconds: 20,
      updatedAt: 2200,
    },
    25
  );

  assert.equal(list.length, 2);
  assert.equal(list[0].assetId, 'asset-new');
  assert.equal(list[0].url, 'https://instagram.fcai19-7.fna.fbcdn.net/story_v_high.mp4');
  assert.equal(list[0].audioUrl, 'https://instagram.fcai19-7.fna.fbcdn.net/story_a.mp4');
  assert.equal(list[0].isDashPair, true);
  assert.equal(list[0].bitrate, 320000);
});

test('image helpers support srcset ranking, eligibility, Arabic unread stripping, and smart filenames', () => {
  assert.equal(rules.extensionFromMime('image/jpeg'), '.jpg');
  assert.equal(rules.extensionFromMime('image/png'), '.png');
  assert.equal(rules.extensionFromMime('image/webp'), '.webp');
  assert.equal(rules.extensionFromMime('image/gif'), '.gif');
  assert.equal(rules.extensionFromMime('image/avif'), '.avif');

  const fixedDate = new Date(2026, 11, 21, 22, 35, 38);
  assert.equal(
    rules.buildLocalVideoFilename('(١٩) واتساب', 'web.whatsapp.com', 'video/mp4', fixedDate),
    'واتساب_20261221-223538.mp4'
  );
  assert.equal(
    rules.buildLocalMediaFilename('(5) WhatsApp', 'web.whatsapp.com', 'image/jpeg', 'image', fixedDate),
    'WhatsApp_20261221-223538.jpg'
  );
  assert.equal(
    rules.buildSmartMediaFilename(
      'https://www.instagram.com/stories/marwan.y.mohamed/4057258133773387296/',
      'Stories • Instagram',
      'https://instagram.fcai19-7.fna.fbcdn.net/o1/v/t2/f2/m78/AQO48aPyrFGeqnwZrnlYF_wK_x23VBCeDIZrWxO5Ne0tBImjV6q1cprtLJmFCm2za3cwynw5zT5fIdCSpZaMJr_YxU3wh8fx3QxvbZU.mp4',
      'video/mp4',
      'video',
      fixedDate
    ),
    'instagram_marwan.y.mohamed_20261221-223538.mp4'
  );

  assert.equal(
    rules.pickBestImageSrcFromSrcset(
      'https://cdn.example.com/a_320.jpg 320w, https://cdn.example.com/a_1080.jpg 1080w, https://cdn.example.com/a_640.jpg 640w',
      'https://cdn.example.com/fallback.jpg'
    ),
    'https://cdn.example.com/a_1080.jpg'
  );
  assert.equal(
    rules.pickBestImageSrcFromSrcset(
      'https://cdn.example.com/a.webp 1x, https://cdn.example.com/a_2x.webp 2x',
      'https://cdn.example.com/fallback.webp'
    ),
    'https://cdn.example.com/a_2x.webp'
  );

  assert.equal(
    rules.isEligibleMediaImage({
      src: 'https://cdninstagram.com/photo.jpg',
      width: 400,
      height: 500,
      naturalWidth: 1080,
      naturalHeight: 1350,
      isCircular: false,
    }),
    true
  );
  assert.equal(
    rules.isEligibleMediaImage({
      src: 'https://cdninstagram.com/avatar.jpg',
      width: 210,
      height: 210,
      naturalWidth: 320,
      naturalHeight: 320,
      isCircular: true,
    }),
    false
  );
  assert.equal(
    rules.isEligibleMediaImage({
      src: 'https://example.com/icon.svg',
      width: 300,
      height: 300,
      naturalWidth: 300,
      naturalHeight: 300,
      isCircular: false,
    }),
    false
  );
  assert.equal(
    rules.isEligibleMediaImage({
      src: 'https://example.com/thumb.jpg',
      width: 120,
      height: 120,
      naturalWidth: 800,
      naturalHeight: 800,
      isCircular: false,
    }),
    false
  );
});

test('validateMp4BufferBoxes validates ftyp+moov and rejects moof-only or truncated MP4s', () => {
  function box(type, payload) {
    const p = Buffer.from(payload);
    const out = Buffer.alloc(8 + p.length);
    out.writeUInt32BE(out.length, 0);
    out.write(type, 4, 4, 'ascii');
    p.copy(out, 8);
    return out;
  }
  const valid = Buffer.concat([box('ftyp', 'mp42\0\0\0\0mp42isom'), box('moov', 'meta'), box('mdat', 'data')]);
  assert.deepEqual(rules.validateMp4BufferBoxes(valid), { ok: true, reason: null });

  const tailMoov = Buffer.concat([box('ftyp', 'isom\0\0\x02\0isom'), box('mdat', 'data1234'), box('moov', 'end')]);
  assert.deepEqual(rules.validateMp4BufferBoxes(tailMoov), { ok: true, reason: null });

  const moofOnly = box('moof', 'mfhd_frag');
  assert.equal(rules.validateMp4BufferBoxes(moofOnly).ok, false);
  assert.equal(rules.validateMp4BufferBoxes(moofOnly).reason, 'fragment_only');

  const noMoov = Buffer.concat([box('ftyp', 'mp42\0\0\0\0mp42isom'), box('mdat', 'data')]);
  assert.equal(rules.validateMp4BufferBoxes(noMoov).ok, false);
  assert.equal(rules.validateMp4BufferBoxes(noMoov).reason, 'missing_moov');

  const badMdat = box('mdat', 'short');
  badMdat.writeUInt32BE(999, 0);
  const trunc = Buffer.concat([box('ftyp', 'mp42\0\0\0\0mp42isom'), box('moov', 'm'), badMdat]);
  assert.equal(rules.validateMp4BufferBoxes(trunc).ok, false);
  assert.equal(rules.validateMp4BufferBoxes(trunc).reason, 'truncated');
});

test('validateImageMagicBytes accepts raster formats and rejects HTML/empty', () => {
  assert.equal(rules.validateImageMagicBytes(new Uint8Array([0xff, 0xd8, 0xff, 0xe0])).ok, true);
  assert.equal(rules.validateImageMagicBytes(new Uint8Array([0x89, 0x50, 0x4e, 0x47])).ok, true);
  assert.equal(rules.validateImageMagicBytes(Buffer.from('RIFF\0\0\0\0WEBPVP8 ')).ok, true);
  assert.equal(rules.validateImageMagicBytes(Buffer.from('GIF89a\x01\0')).ok, true);
  assert.equal(rules.validateImageMagicBytes(Buffer.from('\0\0\0\x18ftypavif\0\0')).ok, true);
  assert.equal(rules.validateImageMagicBytes(Buffer.from('<!DOCTYPE html>')).ok, false);
  assert.equal(rules.validateImageMagicBytes(new Uint8Array([])).ok, false);
});

test('detectSiteUiMode and extractInstagramShortcode identify minimal sites and post codes', () => {
  const minimalHosts = [
    ['www.instagram.com', 'instagram'],
    ['instagram.com', 'instagram'],
    ['web.whatsapp.com', 'whatsapp'],
    ['www.facebook.com', 'facebook'],
    ['m.facebook.com', 'facebook'],
    ['fb.watch', 'facebook'],
    ['www.threads.net', 'threads'],
    ['www.threads.com', 'threads'],
    ['x.com', 'x'],
    ['mobile.twitter.com', 'x'],
    ['www.tiktok.com', 'tiktok'],
    ['web.telegram.org', 'telegram'],
    ['www.pinterest.com', 'pinterest'],
    ['uk.pinterest.co.uk', 'pinterest'],
    ['www.reddit.com', 'reddit'],
    ['old.reddit.com', 'reddit'],
  ];
  for (const [host, key] of minimalHosts) {
    assert.equal(rules.detectMinimalSiteKey(host), key, `expected key ${key} for ${host}`);
    assert.equal(rules.detectSiteUiMode(host), 'minimal_icon', `expected minimal_icon for ${host}`);
  }

  for (const capsuleHost of ['example.com', 'vimeo.com', 'dailymotion.com', 'www.twitch.tv', 'udemy.com']) {
    assert.equal(rules.detectMinimalSiteKey(capsuleHost), null, `expected null key for ${capsuleHost}`);
    assert.equal(rules.detectSiteUiMode(capsuleHost), 'capsule', `expected capsule for ${capsuleHost}`);
  }

  assert.deepEqual(rules.extractInstagramShortcode('https://www.instagram.com/p/C9Abc123_-/'), {
    kind: 'post',
    code: 'C9Abc123_-',
    storyId: null,
  });
  assert.deepEqual(rules.extractInstagramShortcode('https://www.threads.net/@user/post/D7Thr3ads_/'), {
    kind: 'post',
    code: 'D7Thr3ads_',
    storyId: null,
  });
  assert.deepEqual(rules.extractInstagramShortcode('https://www.instagram.com/reel/D1XyZ987/'), {
    kind: 'reel',
    code: 'D1XyZ987',
    storyId: null,
  });
  assert.deepEqual(rules.extractInstagramShortcode('https://www.instagram.com/stories/someuser/351234567890/'), {
    kind: 'story',
    code: null,
    storyId: '351234567890',
  });
  assert.equal(rules.extractInstagramShortcode('https://example.com/watch'), null);
});

test('matchBrowserSiteRule matches exact host over longest wildcard suffix and ignores unrelated hosts', () => {
  const siteRules = [
    { host_pattern: '*.example.com', disable_floating_button: false, bypass_interception: true },
    { host_pattern: '*.cdn.example.com', disable_floating_button: true, bypass_interception: false },
    { host_pattern: 'dl.cdn.example.com', disable_floating_button: true, bypass_interception: true },
  ];

  // Exact match beats wildcard
  assert.deepEqual(
    rules.matchBrowserSiteRule(siteRules, 'https://dl.cdn.example.com/file.zip'),
    siteRules[2]
  );
  // Longest wildcard suffix beats shorter wildcard
  assert.deepEqual(
    rules.matchBrowserSiteRule(siteRules, 'edge.cdn.example.com'),
    siteRules[1]
  );
  // Wildcard matches subdomain but NOT bare apex
  assert.deepEqual(
    rules.matchBrowserSiteRule(siteRules, 'https://files.example.com/a.mp4'),
    siteRules[0]
  );
  assert.equal(rules.matchBrowserSiteRule(siteRules, 'https://example.com/a.mp4'), null);
  assert.equal(rules.matchBrowserSiteRule(siteRules, 'https://notexample.com/a.mp4'), null);
  assert.equal(rules.matchBrowserSiteRule([], 'https://dl.cdn.example.com/file.zip'), null);
});
