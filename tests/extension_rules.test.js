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
