import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

const require = createRequire(import.meta.url);
const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);

const safetyRules = require('../safety_rules.js');

test('hashDomain64Hex matches exact Rust FNV-1a 64-bit vectors and normalizes host', () => {
  assert.equal(safetyRules.hashDomain64Hex(''), 'cbf29ce484222325');
  assert.equal(safetyRules.hashDomain64Hex('a'), 'af63dc4c8601ec8c');
  assert.equal(safetyRules.hashDomain64Hex('foobar'), '85944171f73967e8');
  assert.equal(safetyRules.hashDomain64Hex('example.com'), '576846634e2714c6');
  assert.equal(safetyRules.hashDomain64Hex('github.com'), '6b1bf3dbc7755d59');
  assert.equal(
    safetyRules.hashDomain64Hex('  Example.COM.  '),
    safetyRules.hashDomain64Hex('example.com')
  );
});

test('isBlockedSafetyHost blocks adult and gambling domains, subdomains, ports, and trailing dots', () => {
  const adultDirect = safetyRules.isBlockedSafetyHost('pornhub.com');
  assert.equal(adultDirect.blocked, true);
  assert.equal(adultDirect.category, 'adult');
  assert.equal(adultDirect.matchedHost, 'pornhub.com');

  const adultSub = safetyRules.isBlockedSafetyHost('CDN-01.EV.XVIDEOS.COM.:8443');
  assert.equal(adultSub.blocked, true);
  assert.equal(adultSub.category, 'adult');
  assert.equal(adultSub.matchedHost, 'xvideos.com');

  const gamblingDirect = safetyRules.isBlockedSafetyHost('https://www.bet365.com/live');
  assert.equal(gamblingDirect.blocked, true);
  assert.equal(gamblingDirect.category, 'gambling');
  assert.equal(gamblingDirect.matchedHost, 'bet365.com');

  const gamblingSub = safetyRules.isBlockedSafetyHost('m.1xbet.com');
  assert.equal(gamblingSub.blocked, true);
  assert.equal(gamblingSub.category, 'gambling');
  assert.equal(gamblingSub.matchedHost, '1xbet.com');

  const clean = safetyRules.isBlockedSafetyHost('github.com');
  assert.deepEqual(clean, {
    blocked: false,
    category: null,
    matchedHost: null,
  });
});

test('hasAdultMetaSignals detects RTA label and adult/mature rating meta tags', () => {
  assert.equal(
    safetyRules.hasAdultMetaSignals([
      { name: 'RATING', content: 'RTA-5042-1996-1400-1577-RTA' },
    ]),
    true
  );
  assert.equal(
    safetyRules.hasAdultMetaSignals([
      { name: 'rating', content: 'adult' },
    ]),
    true
  );
  assert.equal(
    safetyRules.hasAdultMetaSignals([
      { name: 'rating', content: 'Mature' },
    ]),
    true
  );
  assert.equal(
    safetyRules.hasAdultMetaSignals([
      { name: 'rating', content: 'general' },
      { name: 'description', content: 'Rust programming tutorial' },
    ]),
    false
  );
  assert.equal(safetyRules.hasAdultMetaSignals([]), false);
});

test('isGoogleSafeSearchBlurredElement detects blur filter, SafeSearch labels/attrs, and blocked source URLs', () => {
  assert.equal(
    safetyRules.isGoogleSafeSearchBlurredElement({
      computedFilter: 'blur(20px)',
      ariaLabel: 'Result thumbnail',
      sourceUrl: 'https://images.example.com/thumb.jpg',
    }),
    true
  );

  assert.equal(
    safetyRules.isGoogleSafeSearchBlurredElement({
      computedFilter: 'none',
      overlayText: 'SafeSearch blurring is on',
      sourceUrl: 'https://images.example.com/thumb.jpg',
    }),
    true
  );

  assert.equal(
    safetyRules.isGoogleSafeSearchBlurredElement({
      computedFilter: 'none',
      ariaLabel: 'صورة مموهة بواسطة البحث الآمن',
      sourceUrl: 'https://images.example.com/thumb.jpg',
    }),
    true
  );

  assert.equal(
    safetyRules.isGoogleSafeSearchBlurredElement({
      computedFilter: 'none',
      dataset: { safesearchBlurred: 'true' },
      sourceUrl: 'https://images.example.com/thumb.jpg',
    }),
    true
  );

  assert.equal(
    safetyRules.isGoogleSafeSearchBlurredElement({
      computedFilter: 'none',
      ariaLabel: 'Preview image',
      sourceUrl: 'https://cdn.xhamster.com/thumb/123.jpg',
    }),
    true
  );

  assert.equal(
    safetyRules.isGoogleSafeSearchBlurredElement({
      computedFilter: 'none',
      ariaLabel: 'Rust Ferris crab mascot illustration',
      overlayText: '',
      dataset: {},
      sourceUrl: 'https://www.rust-lang.org/static/images/ferris.png',
    }),
    false
  );
});

test('evaluatePageSafety blocks on any unsafe signal and stays clean on normal pages', () => {
  const blockedPage = safetyRules.evaluatePageSafety({
    pageUrl: 'https://www.stake.com/casino',
    metaTags: [],
    mediaUrl: 'https://cdn.example.net/stream.mp4',
  });
  assert.equal(blockedPage.blocked, true);
  assert.equal(blockedPage.category, 'gambling');

  const blockedMeta = safetyRules.evaluatePageSafety({
    pageUrl: 'https://unknown-mirror.example.org/watch/1',
    metaTags: [{ name: 'rating', content: 'RTA-5042-1996-1400-1577-RTA' }],
    mediaUrl: 'https://cdn.example.net/video.mp4',
  });
  assert.equal(blockedMeta.blocked, true);
  assert.equal(blockedMeta.category, 'adult');

  const blockedBlur = safetyRules.evaluatePageSafety({
    pageUrl: 'https://www.google.com/search?tbm=isch&q=test',
    metaTags: [],
    mediaUrl: 'https://encrypted-tbn0.gstatic.com/images?q=tbn:123',
    elementDescriptor: {
      computedFilter: 'blur(18px)',
      overlayText: 'May contain explicit content',
    },
  });
  assert.equal(blockedBlur.blocked, true);
  assert.equal(blockedBlur.category, 'adult');

  const cleanPages = [
    'https://github.com/rust-lang/rust',
    'https://www.reddit.com/r/rust',
    'https://en.wikipedia.org/wiki/Scunthorpe_problem',
    'https://scunthorpe.example.com/news',
    'https://classic.example.com/music/track.mp3',
    'https://assessment.example.com/docs/report.pdf',
  ];
  for (const url of cleanPages) {
    const res = safetyRules.evaluatePageSafety({
      pageUrl: url,
      metaTags: [{ name: 'rating', content: 'general' }],
      mediaUrl: url,
      elementDescriptor: {
        computedFilter: 'none',
        ariaLabel: 'Document preview',
        sourceUrl: url,
      },
    });
    assert.equal(res.blocked, false, `unexpected block on clean page: ${url}`);
    assert.equal(res.category, null);
  }
});

test('isBlockedSafetyHost blocks malware and phishing domains without blocking benign mainstream hosts', () => {
  const malwareDirect = safetyRules.isBlockedSafetyHost('https://malware.testing.google.test/testing/malware/');
  assert.equal(malwareDirect.blocked, true);
  assert.equal(malwareDirect.category, 'malware');
  assert.equal(malwareDirect.matchedHost, 'malware.testing.google.test');

  const phishingSub = safetyRules.isBlockedSafetyHost('https://sub.testsafebrowsing.appspot.com/s/phishing.html');
  assert.equal(phishingSub.blocked, true);
  assert.equal(phishingSub.category, 'malware');
  assert.equal(phishingSub.matchedHost, 'testsafebrowsing.appspot.com');

  const typosquat = safetyRules.isBlockedSafetyHost('https://steamcommunnity.com/login');
  assert.equal(typosquat.blocked, true);
  assert.equal(typosquat.category, 'malware');

  for (const safe of [
    'https://github.com/Marwangasser1/hmdm',
    'https://www.google.com/imghp',
    'https://www.microsoft.com/en-us',
    'https://www.youtube.com/watch?v=123',
    'https://my-app.appspot.com/',
  ]) {
    const res = safetyRules.isBlockedSafetyHost(safe);
    assert.equal(res.blocked, false, `unexpected block on benign host: ${safe}`);
  }
});

test('safety_rules.js maintains ADR-004 hygiene and stores hashed domains rather than plaintext lists', () => {
  const src = fs.readFileSync(path.join(__dirname, '..', 'safety_rules.js'), 'utf8');
  assert.doesNotMatch(src, /pornhub\.com|xvideos\.com|bet365\.com|steamcommunnity\.com|testsafebrowsing\.appspot\.com/i);
});
