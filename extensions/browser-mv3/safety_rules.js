(function (root, factory) {
  var api = factory();
  if (typeof module === 'object' && module.exports) {
    module.exports = api;
  }
  if (root) {
    root.HmdmSafetyRules = api;
  }
})(typeof globalThis !== 'undefined' ? globalThis : this, function () {
  var FNV_OFFSET_BASIS = 0xcbf29ce484222325n;
  var FNV_PRIME = 0x100000001b3n;
  var MASK_64 = 0xffffffffffffffffn;
  var RTA_LABEL_LOWER = 'rta-5042-1996-1400-1577-rta';

  // Compact FNV-1a 64-bit hashed baseline matching crates/core-engine/data/safety_hashes.bin.
  // Built via scripts/build-safety-blocklist.ps1 (no plaintext domain dumps).
  var ADULT_HOST_HASHES = new Set([
    '002f0f9c712f8a4d', '0775d1dfbdbdee94', '099a3b3b30bdbdcb', '0b6d6729693d6fa9',
    '0ed22865f589dc1a', '1088fcba6ffaaa97', '1304264d7fd23c02', '1760aabe06ab20eb',
    '18618a65c0ca1daa', '199d985afad7cfc5', '1b19cdd9a99dc5fa', '1be22b8d86d4038b',
    '1c860e6394fee81e', '1db321aea68fbedf', '2c198f6a1be6a97c', '2dda05296d0c54b7',
    '2ebd0124e9e046c4', '2f5296537d53412b', '2fc0bd010856d86c', '310ec909330b9e0b',
    '3c3aa8f75f55a2f3', '3cea99985a947cfc', '3f09f3ddabd89a14', '40814079352427df',
    '4213ed1b56bba91e', '48ceae46358958aa', '4abd77bf44267b32', '4baf579823b90f52',
    '4eac7296614ef62f', '4f38d6f231932c59', '5308e0fe526dc751', '5352ceafab843f20',
    '57b7c9b3ef89c9d0', '5a8b9dcdf5f78119', '5adeade30f1cf7c8', '5c4643e1465bda86',
    '5e60dd84e5d933a4', '5efcd24dc406a120', '62ef5bbd9c659aa8', '644824533569eb7f',
    '66fbc50f844e1ce8', '67acd8643be8d9f1', '68dd2c05ff5d8ade', '6b1fc296b28304ea',
    '6cf518a74abb7d9f', '6d0dcf0baa971cd1', '6e40bfdab39b770a', '6eba22d4bbd1b22c',
    '6ede5e4017c36e60', '73438911499bf002', '7527d0684a2c86b2', '762337c2ae1fb4e3',
    '76a73742e5f77037', '78614794f5bad836', '7881fc511abc8abf', '7c7430970aff267c',
    '7ee42957d70b7ba3', '7f96d95315f14016', '804a2863acb87d76', '811349aa2bf6cd78',
    '82a991556ab71aed', '83386cb8f9047142', '83b1a8eba036db59', '86f5edbca1f46011',
    '891648032489f5bb', '8a10c7aef54dc7c0', '8b55d472661ea866', '8f2c50e72c403c85',
    '933687793528324f', '9730bb52a6338077', '98b1f0220d25ecae', '9dc0dcc72b6afa06',
    '9f1d7830dbda2247', '9f46c3895efb4360', '9f6963436cfa4ca7', 'a4cc4b0487077414',
    'a4ea064d1430422b', 'a95de7e64496f761', 'a9a719a14ed66342', 'aa154174a39faa8e',
    'aa7102d528c474ac', 'b0afcbcfbe4bee83', 'b14df3766c5f6820', 'b16a0885edf31322',
    'b36a12aa1fccc058', 'b9050068310f6016', 'bb87d45e20a304aa', 'c09b227c01af6573',
    'c2a81ed639f46f53', 'c6161ee9d7268ceb', 'ca6d153dc04bd029', 'cbce70506a7d9eb8',
    'ccbfee90549c8f7b', 'd48b76caf0406f51', 'd51f96b59b812141', 'd8085ca8ca7000a9',
    'd9e967cdeda27dfe', 'daced92d7e1615bb', 'db6625e0cb03d8fc', 'ded7081f924aacb3',
    'dfd16c6db71018da', 'e01e2f06a9ea7423', 'e0e3320c02c516f9', 'e6222f5d2848f540',
    'e629e54ff0437916', 'e7727f230efd5d52', 'e7d92c9e7321f6f7', 'ea58b8b7e283f2e1',
    'eb570888af3fa42f', 'ebcd7fa8c030ac4b', 'ec5cf46e6a15037e', 'ed837eeb595ebaeb',
    'ee0e207aed3c5553', 'f10dbaa61a1b6486', 'f386ef46a13113a8', 'f444ece101f2d8a1',
    'f5744425230e9831', 'f7c41b12df37cdf3', 'f9994dc3150f56d7', 'fa93197d09b3cb82'
  ]);

  var GAMBLING_HOST_HASHES = new Set([
    '0451394daca17b02', '1073d142b74d24b8', '162dacc3e0d541d6', '173f933672229fde',
    '1bb75daab1752092', '1e8066b7c19f85b9', '1f14342c2c44862b', '215f916a711e6666',
    '2b603701dd961e2f', '2bbe7bf4df88405e', '31395a567b559de8', '31c3bb8b4b77c6d0',
    '35687b89cb2743af', '36dc90a5daeb1b80', '3787fc5dbe3b7b22', '398c4ee8cbc2c582',
    '39a1a970a6d660d9', '3b1c86b1f62e8ea1', '4157ebee764fc5c2', '456d0c1f0d6bd941',
    '493f5740d80fafd7', '4a0ca3c2822f3ddb', '4b43bfca21d9ef4c', '50d49035afa3ed34',
    '539ecfe4b19c2879', '563c5a7732716c57', '5854c7ee47b7474b', '5c214215d1df049c',
    '5cb69f999b8e5a3e', '652d21a4af95a2c0', '659f882170452ec7', '68edbbb50f2290ec',
    '6ffa3ea632a66953', '71780e1da65822bd', '719a084af6c6e89e', '724c04adec7d6c6c',
    '763251e3ec17d7be', '798d81c6cf9fedec', '86c541c83c316d88', '87377004470105fc',
    '88ca197dbf911f65', '8ad7362ef1715279', '8b286916276aff52', '8b8a5c9baacbb5ff',
    '9b1dfc1f2e8472e0', 'a4a21ad36b6851e2', 'a8e4e81af51802d5', 'ac78f17101499ad7',
    'bcc80c1a4ee0cb03', 'bd8d5fe64d122084', 'c04166ba212e423c', 'c059a77573a9103b',
    'c48065b537df53ef', 'c5bfcddb22d9f412', 'c69ebff1ea5f4e3b', 'c8aad96121aa153b',
    'c8e11a6947600518', 'c9246b4c032a1143', 'caa2d008adadd05e', 'cab9c4f12e2f17f1',
    'cb27e4a554273cd2', 'd26c37588fc694e6', 'd48d32bd65332f8b', 'd4b05576a42b62cc',
    'd8779aa240b072e2', 'd8ef2d5ef3d709e1', 'd9365f6a96489784', 'dba5e14ae52f712a',
    'dbafa27fe6bdac26', 'e29dce30d4c36257', 'e457f12bed64fe87', 'e5b9b78a1b99b987',
    'e7095e3ae4bf771d', 'f0c4aac106747baf', 'f12bf54f200cb1ee', 'f47736bc0cf58c71',
    'f573bc16d0d39eab', 'f72d3bcafc42ad81', 'f8609b29a59db126', 'ffc70ec2e7aecbe4'
  ]);

  var MALWARE_HOST_HASHES = new Set([
    '0065eb3763d1f299', '01dc22fe768a34cd', '106feb011a3ce6dd', '127739a0ea823148',
    '136bdc6a0508045b', '2058d263b68551f5', '2d2d45e8a666f63f', '2e0676787e795e8c',
    '2f91fe0c0e259b07', '31633d1714ef835e', '35abd3545f8c828b', '37b3997e7c70867f',
    '37d7ec324d6fa3c1', '3f4d0421ab195e8a', '51352fdf85149b9c', '66186081d69d908b',
    '690a074c22a467f8', '6fa464fe8d8daf98', '73030f25e41d0898', '79ef96bb5cdabd99',
    '8f0169e3cef01df2', '9265e6b4b2c04d3b', '95e3a8c3110c98f4', '9aff8c3146f929b3',
    '9e7ebc5f2a78dfd2', 'a9618e10408a1adf', 'b82e4f198feee032', 'bf226939af600ae1',
    'c49534a5d5051477', 'cd83535b07a05a3e', 'cedd85668dec0134', 'd559bef801898a1a',
    'db683577198fb64f', 'dbb0a858f390de73', 'e49a14904f0013b0', 'e4feeab6fed534ff',
    'faf2311b9ef85f2a', 'fb367c74d586c6df'
  ]);

  var SAFESEARCH_TEXT_PATTERNS = [
    'safesearch',
    'safe search',
    'blurring is on',
    'blurred by safesearch',
    'may contain explicit',
    'explicit image',
    'explicit content',
    'البحث الآمن',
    'تمويه',
    'مموهة',
    'محتوى فاضح',
    'صور فاضحة'
  ];

  var utf8Encoder = typeof TextEncoder === 'function' ? new TextEncoder() : null;

  function toUtf8Bytes(str) {
    if (utf8Encoder) {
      return utf8Encoder.encode(str);
    }
    var bytes = [];
    for (var i = 0; i < str.length; i++) {
      var code = str.charCodeAt(i);
      if (code < 0x80) {
        bytes.push(code);
      } else if (code < 0x800) {
        bytes.push(0xc0 | (code >> 6), 0x80 | (code & 0x3f));
      } else {
        bytes.push(
          0xe0 | (code >> 12),
          0x80 | ((code >> 6) & 0x3f),
          0x80 | (code & 0x3f)
        );
      }
    }
    return bytes;
  }

  function normalizeHost(raw) {
    if (!raw || typeof raw !== 'string') return '';
    return raw.trim().toLowerCase().replace(/^\.+|\.+$/g, '');
  }

  function extractHostFromInput(input) {
    if (!input || typeof input !== 'string') return '';
    var trimmed = input.trim();
    if (!trimmed) return '';
    try {
      if (trimmed.indexOf('://') !== -1) {
        return normalizeHost(new URL(trimmed).hostname);
      }
      if (trimmed.indexOf('/') !== -1 || trimmed.indexOf('@') !== -1 || trimmed.indexOf(':') !== -1) {
        return normalizeHost(new URL('https://' + trimmed).hostname);
      }
    } catch (_) {
      // Fall back to direct host normalization below.
    }
    var withoutPort = trimmed.replace(/:\d+$/, '');
    return normalizeHost(withoutPort);
  }

  function hashDomain64Hex(host) {
    var normalized = normalizeHost(host);
    var bytes = toUtf8Bytes(normalized);
    var hash = FNV_OFFSET_BASIS;
    for (var i = 0; i < bytes.length; i++) {
      hash ^= BigInt(bytes[i]);
      hash = (hash * FNV_PRIME) & MASK_64;
    }
    return hash.toString(16).padStart(16, '0');
  }

  function isBlockedSafetyHost(hostOrUrl) {
    var normalized = extractHostFromInput(hostOrUrl);
    if (!normalized || normalized.indexOf('.') === -1) {
      return { blocked: false, category: null, matchedHost: null };
    }

    var candidate = normalized;
    while (candidate.indexOf('.') !== -1) {
      var digest = hashDomain64Hex(candidate);
      if (ADULT_HOST_HASHES.has(digest)) {
        return { blocked: true, category: 'adult', matchedHost: candidate };
      }
      if (GAMBLING_HOST_HASHES.has(digest)) {
        return { blocked: true, category: 'gambling', matchedHost: candidate };
      }
      if (MALWARE_HOST_HASHES.has(digest)) {
        return { blocked: true, category: 'malware', matchedHost: candidate };
      }
      var dotIdx = candidate.indexOf('.');
      if (dotIdx === -1) break;
      candidate = candidate.slice(dotIdx + 1);
    }

    return { blocked: false, category: null, matchedHost: null };
  }

  function isAdultRatingContent(rawContent) {
    var val = String(rawContent || '').trim().toLowerCase();
    if (!val) return false;
    if (val.indexOf(RTA_LABEL_LOWER) !== -1 || val.indexOf('rta-') === 0) {
      return true;
    }
    if (
      val === 'adult' ||
      val === 'mature' ||
      val === '18+' ||
      val === 'restricted' ||
      val === 'x' ||
      val === 'nsfw'
    ) {
      return true;
    }
    var tokens = val.split(/[^a-z0-9+]+/);
    for (var i = 0; i < tokens.length; i++) {
      var tok = tokens[i];
      if (tok === 'adult' || tok === 'mature' || tok === '18+' || tok === 'rta') {
        return true;
      }
    }
    return false;
  }

  function findAdultMetaSignal(metaTags) {
    if (!metaTags) return null;

    if (typeof metaTags === 'string') {
      var lower = metaTags.toLowerCase();
      if (lower.indexOf(RTA_LABEL_LOWER) !== -1) {
        return 'RTA-5042-1996-1400-1577-RTA';
      }
      return null;
    }

    if (!Array.isArray(metaTags)) return null;

    for (var i = 0; i < metaTags.length; i++) {
      var tag = metaTags[i];
      if (!tag || typeof tag !== 'object') continue;
      var name = String(tag.name || tag.property || '').trim().toLowerCase();
      var content = String(tag.content || '').trim();
      var contentLower = content.toLowerCase();

      if (contentLower.indexOf(RTA_LABEL_LOWER) !== -1) {
        return 'RTA-5042-1996-1400-1577-RTA';
      }
      if (name === 'rating' && isAdultRatingContent(content)) {
        return 'meta:rating=' + content;
      }
    }
    return null;
  }

  function hasAdultMetaSignals(metaTags) {
    return findAdultMetaSignal(metaTags) !== null;
  }

  function hasSignificantBlurFilter(filterText) {
    if (!filterText || typeof filterText !== 'string') return false;
    var match = filterText.match(/blur\(\s*(\d+(?:\.\d+)?)\s*px\s*\)/i);
    if (!match) return false;
    var radius = parseFloat(match[1]);
    return Number.isFinite(radius) && radius >= 4;
  }

  function textMatchesSafeSearchMarker(text) {
    if (!text || typeof text !== 'string') return false;
    var lower = text.toLowerCase();
    for (var i = 0; i < SAFESEARCH_TEXT_PATTERNS.length; i++) {
      if (lower.indexOf(SAFESEARCH_TEXT_PATTERNS[i]) !== -1) {
        return true;
      }
    }
    return false;
  }

  function isTruthyAttr(val) {
    if (val === true) return true;
    if (typeof val !== 'string') return false;
    var lower = val.trim().toLowerCase();
    return lower === 'true' || lower === '1' || lower === 'yes' || lower === 'blur' || lower === 'blurred';
  }

  function isGoogleSafeSearchBlurredElement(elDescriptor) {
    if (!elDescriptor || typeof elDescriptor !== 'object') return false;

    if (
      hasSignificantBlurFilter(elDescriptor.computedFilter) ||
      hasSignificantBlurFilter(elDescriptor.filter)
    ) {
      return true;
    }

    if (
      textMatchesSafeSearchMarker(elDescriptor.ariaLabel) ||
      textMatchesSafeSearchMarker(elDescriptor.overlayText) ||
      textMatchesSafeSearchMarker(elDescriptor.title) ||
      textMatchesSafeSearchMarker(elDescriptor.className)
    ) {
      return true;
    }

    var dataset = elDescriptor.dataset || elDescriptor.attributes || null;
    if (dataset && typeof dataset === 'object') {
      var keys = Object.keys(dataset);
      for (var i = 0; i < keys.length; i++) {
        var k = keys[i].toLowerCase();
        var v = dataset[keys[i]];
        if (
          (k.indexOf('safesearch') !== -1 || k.indexOf('safe-search') !== -1 || k.indexOf('explicit') !== -1 || k === 'blur' || k === 'data-blur') &&
          isTruthyAttr(v)
        ) {
          return true;
        }
      }
    }

    var candidateUrls = [
      elDescriptor.sourceUrl,
      elDescriptor.href,
      elDescriptor.imgUrl,
      elDescriptor.dataIurl,
      elDescriptor.referrerUrl
    ];
    for (var j = 0; j < candidateUrls.length; j++) {
      if (candidateUrls[j] && isBlockedSafetyHost(candidateUrls[j]).blocked) {
        return true;
      }
    }

    return false;
  }

  function evaluatePageSafety(input) {
    var opts = input && typeof input === 'object' ? input : {};

    if (opts.pageUrl) {
      var pageCheck = isBlockedSafetyHost(opts.pageUrl);
      if (pageCheck.blocked) {
        return {
          blocked: true,
          category: pageCheck.category,
          reason: 'blocked_page_host',
          matchedHost: pageCheck.matchedHost,
          signal: null
        };
      }
    }

    if (opts.mediaUrl) {
      var mediaCheck = isBlockedSafetyHost(opts.mediaUrl);
      if (mediaCheck.blocked) {
        return {
          blocked: true,
          category: mediaCheck.category,
          reason: 'blocked_media_host',
          matchedHost: mediaCheck.matchedHost,
          signal: null
        };
      }
    }

    var metaSignal = findAdultMetaSignal(opts.metaTags);
    if (metaSignal) {
      return {
        blocked: true,
        category: 'adult',
        reason: 'adult_page_metadata',
        matchedHost: null,
        signal: metaSignal
      };
    }

    if (opts.elementDescriptor && isGoogleSafeSearchBlurredElement(opts.elementDescriptor)) {
      return {
        blocked: true,
        category: 'adult',
        reason: 'safesearch_blurred_element',
        matchedHost: null,
        signal: 'google_safesearch_blur'
      };
    }

    return {
      blocked: false,
      category: null,
      reason: null,
      matchedHost: null,
      signal: null
    };
  }

  return {
    hashDomain64Hex: hashDomain64Hex,
    isBlockedSafetyHost: isBlockedSafetyHost,
    hasAdultMetaSignals: hasAdultMetaSignals,
    isGoogleSafeSearchBlurredElement: isGoogleSafeSearchBlurredElement,
    evaluatePageSafety: evaluatePageSafety
  };
});
