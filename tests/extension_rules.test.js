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
