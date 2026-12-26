(function (root, factory) {
  var api = factory();
  if (typeof module === 'object' && module.exports) {
    module.exports = api;
  }
  if (root) {
    root.HmdmMediaRules = api;
  }
})(typeof globalThis !== 'undefined' ? globalThis : this, function () {
  var IGNORED_SEGMENT_EXTENSIONS = ['.ts', '.m4s', '.cmfv', '.cmfa', '.init'];
  var DIRECT_VIDEO_EXTENSIONS = ['.mp4', '.mkv', '.webm', '.mov', '.m4v', '.flv', '.avi'];
  var SUBTITLE_EXTENSIONS = ['.vtt', '.srt', '.ass'];
  var INTERCEPTABLE_DOWNLOAD_EXTENSIONS = [
    '.zip', '.rar', '.7z', '.tar', '.gz', '.bz2', '.xz',
    '.exe', '.msi', '.msix', '.iso', '.img',
    '.mp4', '.mkv', '.webm', '.avi', '.mov',
    '.mp3', '.m4a', '.flac', '.wav',
    '.pdf', '.doc', '.docx', '.xls', '.xlsx', '.ppt', '.pptx', '.epub',
    '.apk', '.bin'
  ];
  var MIN_INTERCEPT_SIZE_BYTES = 512 * 1024;
  var ENCRYPTED_WEB_APP_HOSTS = ['web.whatsapp.com', 'web.telegram.org'];
  var MIME_EXTENSION_MAP = {
    'video/mp4': '.mp4',
    'video/webm': '.webm',
    'video/quicktime': '.mov',
    'video/x-matroska': '.mkv',
    'video/x-m4v': '.m4v',
    'video/x-flv': '.flv',
    'video/avi': '.avi',
    'video/x-msvideo': '.avi',
    'audio/mpeg': '.mp3',
    'audio/mp3': '.mp3',
    'audio/mp4': '.m4a',
    'audio/x-m4a': '.m4a',
    'audio/ogg': '.opus',
    'audio/opus': '.opus',
    'audio/webm': '.webm',
    'image/jpeg': '.jpg',
    'image/jpg': '.jpg',
    'image/png': '.png',
    'image/webp': '.webp',
    'image/gif': '.gif',
    'image/avif': '.avif',
    'image/bmp': '.bmp',
  };
  var META_CDN_HOSTS = ['fbcdn.net', 'cdninstagram.com'];

  function safeParseUrl(rawUrl) {
    try {
      return new URL(rawUrl);
    } catch (_) {
      return null;
    }
  }

  function endsWithAny(str, list) {
    for (var i = 0; i < list.length; i++) {
      if (str.endsWith(list[i])) return true;
    }
    return false;
  }

  function classifyMediaUrl(rawUrl, contentType) {
    if (!rawUrl || typeof rawUrl !== 'string') return null;
    if (rawUrl.indexOf('blob:') === 0 || rawUrl.indexOf('data:') === 0) return null;

    var parsed = safeParseUrl(rawUrl);
    if (!parsed || (parsed.protocol !== 'http:' && parsed.protocol !== 'https:')) {
      return null;
    }

    var lowerPath = parsed.pathname.toLowerCase();
    var lowerType = (contentType || '').toLowerCase();

    if (endsWithAny(lowerPath, IGNORED_SEGMENT_EXTENSIONS) || lowerType.indexOf('video/mp2t') !== -1 || lowerType.indexOf('iso.segment') !== -1) {
      return null;
    }

    if (
      lowerPath.endsWith('.m3u8') ||
      lowerPath.indexOf('.m3u8/') !== -1 ||
      lowerType.indexOf('mpegurl') !== -1
    ) {
      return { kind: 'hls', isManifest: true };
    }

    if (
      lowerPath.endsWith('.mpd') ||
      lowerPath.indexOf('.mpd/') !== -1 ||
      lowerType.indexOf('dash+xml') !== -1
    ) {
      return { kind: 'dash', isManifest: true };
    }

    if (
      endsWithAny(lowerPath, SUBTITLE_EXTENSIONS) ||
      lowerType.indexOf('text/vtt') !== -1 ||
      lowerType.indexOf('application/x-subrip') !== -1
    ) {
      return { kind: 'subtitle', isManifest: false };
    }

    if (
      endsWithAny(lowerPath, DIRECT_VIDEO_EXTENSIONS) ||
      lowerType.indexOf('video/') === 0
    ) {
      return { kind: 'direct', isManifest: false };
    }

    return null;
  }

  function decodeBase64UrlToUtf8(raw) {
    if (!raw || typeof raw !== 'string') return null;
    var b64 = raw.replace(/-/g, '+').replace(/_/g, '/');
    while (b64.length % 4 !== 0) {
      b64 += '=';
    }
    try {
      if (typeof Buffer === 'function') {
        return Buffer.from(b64, 'base64').toString('utf8');
      }
      if (typeof atob === 'function') {
        var bin = atob(b64);
        var bytes = new Uint8Array(bin.length);
        for (var i = 0; i < bin.length; i++) {
          bytes[i] = bin.charCodeAt(i);
        }
        return typeof TextDecoder === 'function'
          ? new TextDecoder('utf-8').decode(bytes)
          : bin;
      }
      return null;
    } catch (_) {
      return null;
    }
  }

  function parseMetaEfgParam(rawUrl) {
    var parsed = safeParseUrl(rawUrl);
    if (!parsed) return null;
    var rawEfg = parsed.searchParams.get('efg');
    if (!rawEfg) return null;
    var decoded = decodeBase64UrlToUtf8(rawEfg);
    if (!decoded) return null;
    try {
      var data = JSON.parse(decoded);
      if (!data || typeof data !== 'object') return null;
      var tag = String(data.vencode_tag || '').toLowerCase();
      var assetId =
        data.xpv_asset_id !== undefined && data.xpv_asset_id !== null
          ? String(data.xpv_asset_id)
          : null;
      var durationSeconds =
        typeof data.duration_s === 'number' && Number.isFinite(data.duration_s) && data.duration_s > 0
          ? data.duration_s
          : 0;
      var bitrate =
        typeof data.bitrate === 'number' && Number.isFinite(data.bitrate) && data.bitrate > 0
          ? data.bitrate
          : 0;
      var isAudio =
        tag.indexOf('audio') !== -1 ||
        tag.indexOf('heaac') !== -1 ||
        tag.indexOf('aac_') !== -1;
      var isProgressive = tag.indexOf('progressive') !== -1;
      return {
        assetId: assetId,
        durationSeconds: durationSeconds,
        bitrate: bitrate,
        isAudio: isAudio,
        isProgressive: isProgressive,
      };
    } catch (_) {
      return null;
    }
  }

  function isMetaCdnHost(hostname) {
    return isHostHidden(hostname, META_CDN_HOSTS);
  }

  function stripRangeParams(parsed) {
    var changed = false;
    var keysToDelete = [];
    parsed.searchParams.forEach(function (_v, k) {
      var lower = k.toLowerCase();
      if (lower === 'bytestart' || lower === 'byteend') {
        keysToDelete.push(k);
      }
    });
    for (var i = 0; i < keysToDelete.length; i++) {
      parsed.searchParams.delete(keysToDelete[i]);
      changed = true;
    }
    return changed;
  }

  function normalizeCapturedMediaRequest(rawUrl, contentType) {
    if (!rawUrl || typeof rawUrl !== 'string') return null;
    if (rawUrl.indexOf('blob:') === 0 || rawUrl.indexOf('data:') === 0) return null;

    var parsed = safeParseUrl(rawUrl);
    if (!parsed || (parsed.protocol !== 'http:' && parsed.protocol !== 'https:')) {
      return null;
    }

    var lowerHost = parsed.hostname.toLowerCase();
    var lowerPath = parsed.pathname.toLowerCase();
    var lowerType = (contentType || '').toLowerCase();

    if (
      (lowerHost === 'googlevideo.com' || lowerHost.endsWith('.googlevideo.com')) &&
      lowerPath.indexOf('/videoplayback') !== -1 &&
      (parsed.searchParams.has('range') || parsed.searchParams.has('bytestart'))
    ) {
      return null;
    }

    var hasByteStart = parsed.searchParams.has('bytestart');
    var hasByteEnd = parsed.searchParams.has('byteend');
    var metaCdn = isMetaCdnHost(lowerHost);

    if (metaCdn || (hasByteStart && hasByteEnd)) {
      stripRangeParams(parsed);
    }

    if (metaCdn) {
      if (
        endsWithAny(lowerPath, IGNORED_SEGMENT_EXTENSIONS) ||
        lowerType.indexOf('video/mp2t') !== -1 ||
        lowerType.indexOf('iso.segment') !== -1
      ) {
        return null;
      }
      var isMetaMedia =
        endsWithAny(lowerPath, DIRECT_VIDEO_EXTENSIONS) ||
        lowerType.indexOf('video/') === 0 ||
        lowerType.indexOf('audio/') === 0;
      if (!isMetaMedia) return null;
      var efg = parseMetaEfgParam(rawUrl);
      var isAudioTrack = Boolean((efg && efg.isAudio) || lowerType.indexOf('audio/') === 0);
      return {
        url: parsed.href,
        kind: 'direct',
        isManifest: false,
        assetId: efg ? efg.assetId : null,
        durationSeconds: efg ? efg.durationSeconds : 0,
        bitrate: efg ? efg.bitrate : 0,
        mediaTrack: isAudioTrack ? 'audio' : 'video',
        isProgressive: efg ? efg.isProgressive : false,
      };
    }

    var cleanUrl = parsed.href;
    var cls = classifyMediaUrl(cleanUrl, contentType);
    if (!cls) return null;
    return Object.assign({ url: cleanUrl }, cls);
  }

  function resolveUrl(candidate, baseUrl) {
    if (!candidate) return null;
    try {
      return baseUrl ? new URL(candidate, baseUrl).href : candidate;
    } catch (_) {
      return candidate;
    }
  }

  function extractAttr(line, attrName) {
    var re = new RegExp(attrName + '=(?:"([^"]*)"|([^,\\s]*))', 'i');
    var match = line.match(re);
    return match ? (match[1] !== undefined ? match[1] : match[2]) : null;
  }

  function analyzeHlsManifest(text, manifestUrl) {
    var raw = String(text || '');
    var lines = raw.split(/\r?\n/);
    var durationSeconds = 0;
    var isMasterPlaylist = false;
    var isDrm = false;
    var drmSystem = null;
    var subtitles = [];
    var seenSubs = Object.create(null);

    for (var i = 0; i < lines.length; i++) {
      var line = lines[i].trim();
      if (!line) continue;

      if (line.indexOf('#EXTINF:') === 0) {
        var valStr = line.slice(8).split(',')[0].trim();
        var sec = parseFloat(valStr);
        if (!Number.isNaN(sec) && sec > 0) {
          durationSeconds += sec;
        }
      } else if (line.indexOf('#EXT-X-STREAM-INF:') === 0) {
        isMasterPlaylist = true;
      } else if (line.indexOf('#EXT-X-KEY:') === 0 || line.indexOf('#EXT-X-SESSION-KEY:') === 0) {
        var lowerLine = line.toLowerCase();
        var method = (extractAttr(line, 'METHOD') || '').toUpperCase();
        if (method.indexOf('SAMPLE-AES') !== -1) {
          isDrm = true;
          drmSystem = 'SAMPLE-AES';
        }
        if (
          lowerLine.indexOf('edef8ba9-79d6-4ace-a3c8-27dcd51d21ed') !== -1 ||
          lowerLine.indexOf('widevine') !== -1
        ) {
          isDrm = true;
          drmSystem = drmSystem ? drmSystem + ' / Widevine' : 'Widevine';
        } else if (
          lowerLine.indexOf('9a04f079-9840-4286-ab92-e65be0885f95') !== -1 ||
          lowerLine.indexOf('playready') !== -1
        ) {
          isDrm = true;
          drmSystem = drmSystem ? drmSystem + ' / PlayReady' : 'PlayReady';
        } else if (
          lowerLine.indexOf('streamingkeydelivery') !== -1 ||
          lowerLine.indexOf('skd://') !== -1 ||
          lowerLine.indexOf('fairplay') !== -1
        ) {
          isDrm = true;
          drmSystem = drmSystem ? drmSystem + ' / FairPlay' : 'FairPlay';
        }
      } else if (line.indexOf('#EXT-X-MEDIA:') === 0 && /TYPE=SUBTITLES/i.test(line)) {
        var uri = extractAttr(line, 'URI');
        var resolved = resolveUrl(uri, manifestUrl);
        if (resolved && !seenSubs[resolved]) {
          seenSubs[resolved] = true;
          subtitles.push({
            url: resolved,
            language: extractAttr(line, 'LANGUAGE') || null,
            label: extractAttr(line, 'NAME') || null,
          });
        }
      }
    }

    var roundedDuration = Math.round(durationSeconds * 10) / 10;
    var isMainFeature = roundedDuration > 300;
    var isLikelyAd = !isMasterPlaylist && roundedDuration > 0 && roundedDuration <= 120;

    return {
      durationSeconds: roundedDuration,
      isMasterPlaylist: isMasterPlaylist,
      isMainFeature: isMainFeature,
      isLikelyAd: isLikelyAd,
      isDrm: isDrm,
      drmSystem: drmSystem,
      subtitles: subtitles,
    };
  }

  function parseIso8601DurationSeconds(raw) {
    if (!raw) return 0;
    var match = String(raw).match(/^PT(?:(\d+(?:\.\d+)?)H)?(?:(\d+(?:\.\d+)?)M)?(?:(\d+(?:\.\d+)?)S)?$/i);
    if (!match) return 0;
    var hours = parseFloat(match[1] || '0');
    var mins = parseFloat(match[2] || '0');
    var secs = parseFloat(match[3] || '0');
    return Math.round((hours * 3600 + mins * 60 + secs) * 10) / 10;
  }

  function analyzeDashManifest(text) {
    var raw = String(text || '');
    var durMatch = raw.match(/mediaPresentationDuration="([^"]+)"/i);
    var durationSeconds = durMatch ? parseIso8601DurationSeconds(durMatch[1]) : 0;

    var lower = raw.toLowerCase();
    var hasProtection = lower.indexOf('<contentprotection') !== -1;
    var drmSystem = null;
    if (hasProtection) {
      if (lower.indexOf('edef8ba9-79d6-4ace-a3c8-27dcd51d21ed') !== -1 || lower.indexOf('widevine') !== -1) {
        drmSystem = 'Widevine (CENC)';
      } else if (lower.indexOf('9a04f079-9840-4286-ab92-e65be0885f95') !== -1 || lower.indexOf('playready') !== -1) {
        drmSystem = 'PlayReady (CENC)';
      } else if (lower.indexOf('mp4protection') !== -1 || lower.indexOf('cenc') !== -1) {
        drmSystem = 'CENC DRM';
      } else {
        drmSystem = 'DASH DRM';
      }
    }

    return {
      durationSeconds: durationSeconds,
      isMasterPlaylist: true,
      isMainFeature: durationSeconds > 300,
      isLikelyAd: durationSeconds > 0 && durationSeconds <= 120,
      isDrm: hasProtection,
      drmSystem: drmSystem,
      subtitles: [],
    };
  }

  function scoreEntry(item) {
    if (item.isMainFeature && !item.isDrm) return 500;
    if (item.isMasterPlaylist && !item.isDrm) return 400;
    if (item.mediaTrack === 'audio' && !item.isDashPair) return 80;
    if (item.kind === 'direct' && !item.isLikelyAd) return 300;
    if (!item.isLikelyAd && !item.isDrm) return 200;
    if (item.isDrm) return 50;
    return 10;
  }

  function upsertTabMedia(existingList, candidate, maxPerTab) {
    var cap = typeof maxPerTab === 'number' && maxPerTab > 0 ? maxPerTab : 25;
    var list = Array.isArray(existingList) ? existingList.slice() : [];
    var now =
      typeof candidate.updatedAt === 'number' && Number.isFinite(candidate.updatedAt)
        ? candidate.updatedAt
        : Date.now();
    var mergedHeaders = Object.assign({}, candidate.headers || {});
    var existingIdx = -1;

    if (candidate.assetId && candidate.mediaTrack) {
      for (var j = 0; j < list.length; j++) {
        if (list[j].assetId && list[j].assetId === candidate.assetId) {
          existingIdx = j;
          break;
        }
      }
    }

    if (existingIdx === -1) {
      for (var i = 0; i < list.length; i++) {
        if (list[i].url === candidate.url) {
          existingIdx = i;
          break;
        }
      }
    }

    if (existingIdx !== -1) {
      var prev = list[existingIdx];
      var updated = Object.assign({}, prev, {
        headers: Object.assign({}, prev.headers || {}, mergedHeaders),
        updatedAt: Math.max(prev.updatedAt || 0, now),
      });

      if (candidate.assetId && candidate.mediaTrack) {
        updated.assetId = candidate.assetId;
        updated.kind = candidate.kind || prev.kind || 'direct';
        updated.durationSeconds = Math.max(prev.durationSeconds || 0, candidate.durationSeconds || 0);
        var candBitrate = candidate.bitrate || 0;
        if (candidate.mediaTrack === 'audio') {
          var prevAudBr = prev.audioBitrate || 0;
          if (!prev.audioUrl || candBitrate >= prevAudBr) {
            updated.audioUrl = candidate.url;
            updated.audioBitrate = candBitrate;
          }
          if (prev.mediaTrack === 'audio' && (!prev.bitrate || candBitrate >= prev.bitrate)) {
            updated.url = candidate.url;
            updated.bitrate = candBitrate;
          }
        } else {
          if (prev.mediaTrack === 'audio') {
            updated.audioUrl = prev.audioUrl || prev.url;
            updated.audioBitrate = prev.audioBitrate || prev.bitrate || 0;
            updated.url = candidate.url;
            updated.bitrate = candBitrate;
            updated.mediaTrack = 'video';
          } else if (!prev.bitrate || candBitrate >= prev.bitrate) {
            updated.url = candidate.url;
            updated.bitrate = candBitrate;
            updated.mediaTrack = 'video';
          }
          if (typeof candidate.isProgressive === 'boolean') {
            updated.isProgressive = candidate.isProgressive;
          }
        }
        updated.isDashPair = Boolean(updated.mediaTrack === 'video' && updated.audioUrl);
      } else {
        updated = Object.assign({}, prev, candidate, {
          headers: Object.assign({}, prev.headers || {}, mergedHeaders),
          updatedAt: now,
        });
      }
      list[existingIdx] = updated;
    } else {
      var initialAudioUrl =
        candidate.mediaTrack === 'audio' ? candidate.url : candidate.audioUrl || null;
      var initialTrack = candidate.mediaTrack || null;
      list.push(
        Object.assign(
          {
            kind: 'direct',
            durationSeconds: 0,
            isMasterPlaylist: false,
            isMainFeature: false,
            isLikelyAd: false,
            isDrm: false,
            drmSystem: null,
            subtitles: [],
            bitrate: 0,
            audioBitrate: candidate.mediaTrack === 'audio' ? candidate.bitrate || 0 : 0,
            audioUrl: initialAudioUrl,
            mediaTrack: initialTrack,
            isDashPair: Boolean(initialTrack === 'video' && initialAudioUrl),
            updatedAt: now,
          },
          candidate,
          { headers: mergedHeaders, updatedAt: now }
        )
      );
    }

    list.sort(function (a, b) {
      var diff = scoreEntry(b) - scoreEntry(a);
      if (diff !== 0) return diff;
      return (b.updatedAt || 0) - (a.updatedAt || 0);
    });

    if (list.length > cap) {
      list.length = cap;
    }
    return list;
  }

  function extractExtension(rawPathOrName) {
    if (!rawPathOrName || typeof rawPathOrName !== 'string') return '';
    var cleaned = rawPathOrName.split('?')[0].split('#')[0];
    var slashIdx = Math.max(cleaned.lastIndexOf('/'), cleaned.lastIndexOf('\\'));
    var base = slashIdx >= 0 ? cleaned.slice(slashIdx + 1) : cleaned;
    var dotIdx = base.lastIndexOf('.');
    if (dotIdx <= 0) return '';
    return base.slice(dotIdx).toLowerCase();
  }

  function shouldInterceptBrowserDownload(item, config) {
    if (!item || typeof item !== 'object') return false;
    if (config && config.interceptDownloads === false) return false;

    var rawUrl = item.finalUrl || item.url || '';
    if (!rawUrl || typeof rawUrl !== 'string') return false;
    if (rawUrl.indexOf('blob:') === 0 || rawUrl.indexOf('data:') === 0) return false;

    var parsed = safeParseUrl(rawUrl);
    if (!parsed || (parsed.protocol !== 'http:' && parsed.protocol !== 'https:')) {
      return false;
    }
    if (isEncryptedSwMediaUrl(rawUrl)) {
      return false;
    }

    var fileSize = typeof item.fileSize === 'number' ? item.fileSize : item.totalBytes;
    if (typeof fileSize === 'number' && fileSize > 0 && fileSize < MIN_INTERCEPT_SIZE_BYTES) {
      return false;
    }

    var extFromName = extractExtension(item.filename || '');
    var extFromUrl = extractExtension(parsed.pathname || '');
    var ext = extFromName || extFromUrl;
    if (!ext) return false;

    return INTERCEPTABLE_DOWNLOAD_EXTENSIONS.indexOf(ext) !== -1;
  }

  function isHostHidden(hostname, hiddenSites) {
    if (!hostname || typeof hostname !== 'string' || !Array.isArray(hiddenSites)) {
      return false;
    }
    var target = hostname.trim().toLowerCase().replace(/\.+$/, '');
    if (!target) return false;
    for (var i = 0; i < hiddenSites.length; i++) {
      var entry = typeof hiddenSites[i] === 'string'
        ? hiddenSites[i].trim().toLowerCase().replace(/\.+$/, '')
        : '';
      if (!entry) continue;
      if (target === entry || target.endsWith('.' + entry)) {
        return true;
      }
    }
    return false;
  }

  function isEncryptedWebAppHost(hostname) {
    return isHostHidden(hostname, ENCRYPTED_WEB_APP_HOSTS);
  }

  function isEncryptedSwMediaUrl(rawUrl) {
    if (!rawUrl || typeof rawUrl !== 'string') return false;
    var parsed = safeParseUrl(rawUrl);
    if (!parsed || (parsed.protocol !== 'http:' && parsed.protocol !== 'https:')) {
      return false;
    }
    if (!isEncryptedWebAppHost(parsed.hostname)) {
      return false;
    }
    return Boolean(parsed.pathname && parsed.pathname !== '/');
  }

  function extensionFromMime(mimeType, fallbackExt) {
    var base = String(mimeType || '').split(';')[0].trim().toLowerCase();
    return MIME_EXTENSION_MAP[base] || fallbackExt || '.mp4';
  }

  function pad2(n) {
    return n < 10 ? '0' + String(n) : String(n);
  }

  function formatTimestamp(nowDate) {
    var d = nowDate instanceof Date && !Number.isNaN(nowDate.getTime()) ? nowDate : new Date();
    return (
      String(d.getFullYear()) +
      pad2(d.getMonth() + 1) +
      pad2(d.getDate()) +
      '-' +
      pad2(d.getHours()) +
      pad2(d.getMinutes()) +
      pad2(d.getSeconds())
    );
  }

  function sanitizeFilenameStem(raw) {
    return String(raw || '')
      .replace(/^\s*[\(\u200e\u200f]*[0-9\u0660-\u0669]+[\)\u200e\u200f]*\s*/, '')
      .replace(/[<>:"/\\|?*\x00-\x1f]/g, ' ')
      .replace(/\s+/g, ' ')
      .trim()
      .slice(0, 80)
      .trim();
  }

  function buildLocalMediaFilename(pageTitle, hostname, mimeType, mediaKind, nowDate) {
    var stamp = formatTimestamp(nowDate);
    var isImage = mediaKind === 'image';
    var cleanTitle = sanitizeFilenameStem(pageTitle);

    if (!cleanTitle) {
      cleanTitle =
        String(hostname || '')
          .trim()
          .toLowerCase()
          .replace(/[^a-z0-9_-]+/g, '_')
          .replace(/^_+|_+$/g, '') || (isImage ? 'hmdm_image' : 'hmdm_video');
    }

    return cleanTitle + '_' + stamp + extensionFromMime(mimeType, isImage ? '.jpg' : '.mp4');
  }

  function buildLocalVideoFilename(pageTitle, hostname, mimeType, nowDate) {
    return buildLocalMediaFilename(pageTitle, hostname, mimeType, 'video', nowDate);
  }

  function buildSmartMediaFilename(pageUrl, pageTitle, mediaUrl, mimeType, mediaKind, nowDate) {
    var isImage = mediaKind === 'image';
    var fallbackExt = isImage ? '.jpg' : '.mp4';
    var urlExt = extractExtension(mediaUrl || '');
    var allowedExts = ['.jpg', '.jpeg', '.png', '.webp', '.gif', '.avif', '.bmp', '.mp4', '.webm', '.mov', '.mkv'];
    var ext = mimeType && MIME_EXTENSION_MAP[String(mimeType).split(';')[0].trim().toLowerCase()]
      ? extensionFromMime(mimeType, fallbackExt)
      : (allowedExts.indexOf(urlExt) !== -1 ? urlExt : fallbackExt);
    var stamp = formatTimestamp(nowDate);

    var parsedPage = safeParseUrl(pageUrl || '');
    if (parsedPage && isHostHidden(parsedPage.hostname, ['instagram.com', 'instagr.am'])) {
      var segs = parsedPage.pathname.split('/').filter(Boolean);
      if (segs[0] === 'stories' && segs[1]) {
        var user = segs[1].replace(/[^a-zA-Z0-9._-]+/g, '_').slice(0, 40);
        return 'instagram_' + user + '_' + stamp + ext;
      }
      if ((segs[0] === 'reel' || segs[0] === 'reels') && segs[1]) {
        var rid = segs[1].replace(/[^a-zA-Z0-9._-]+/g, '_').slice(0, 40);
        return 'instagram_reel_' + rid + '_' + stamp + ext;
      }
      if (segs[0] === 'p' && segs[1]) {
        var pid = segs[1].replace(/[^a-zA-Z0-9._-]+/g, '_').slice(0, 40);
        return 'instagram_post_' + pid + '_' + stamp + ext;
      }
      return 'instagram_' + stamp + ext;
    }

    var hostname = parsedPage ? parsedPage.hostname : '';
    return buildLocalMediaFilename(pageTitle, hostname, mimeType || (isImage ? 'image/jpeg' : 'video/mp4'), mediaKind, nowDate);
  }

  function pickBestImageSrcFromSrcset(srcset, fallbackSrc) {
    var raw = String(srcset || '').trim();
    if (!raw) return fallbackSrc || '';
    var parts = raw.split(/,\s+(?=\S)/);
    var bestUrl = '';
    var bestScore = -1;
    for (var i = 0; i < parts.length; i++) {
      var token = parts[i].trim();
      var m = token.match(/^(\S+)(?:\s+(\d+(?:\.\d+)?)([wx]))?$/i);
      if (!m) continue;
      var url = m[1];
      if (url.indexOf('http://') !== 0 && url.indexOf('https://') !== 0) continue;
      var val = m[2] ? parseFloat(m[2]) : 1;
      var unit = m[3] ? m[3].toLowerCase() : 'x';
      var score = unit === 'w' ? val : val * 1000;
      if (score > bestScore) {
        bestScore = score;
        bestUrl = url;
      }
    }
    return bestUrl || fallbackSrc || '';
  }

  function isEligibleMediaImage(metrics) {
    if (!metrics || typeof metrics !== 'object') return false;
    var src = String(metrics.src || '').trim();
    if (!src) return false;
    var lower = src.toLowerCase();
    if (lower.indexOf('data:image/svg+xml') === 0) return false;
    var cleanPath = lower.split('?')[0].split('#')[0];
    if (cleanPath.endsWith('.svg')) return false;
    var w = Number(metrics.width || 0);
    var h = Number(metrics.height || 0);
    var nw = Number(metrics.naturalWidth || 0);
    var nh = Number(metrics.naturalHeight || 0);
    if (w < 200 || h < 200 || nw < 250 || nh < 250) return false;
    if (metrics.isCircular && Math.max(w, h) < 240) return false;
    return true;
  }

  function normalizeCodecName(rawCodec) {
    if (!rawCodec || typeof rawCodec !== 'string') return '';
    var cleaned = rawCodec.trim();
    if (!cleaned || cleaned.toLowerCase() === 'none') return '';
    var lower = cleaned.toLowerCase();
    if (lower.indexOf('avc1') === 0 || lower === 'h264' || lower === 'h.264' || lower === 'x264') {
      return 'H.264';
    }
    if (lower.indexOf('hev1') === 0 || lower.indexOf('hvc1') === 0 || lower === 'hevc' || lower === 'h265' || lower === 'h.265' || lower === 'x265') {
      return 'H.265';
    }
    if (lower.indexOf('vp09') === 0 || lower === 'vp9') return 'VP9';
    if (lower.indexOf('vp08') === 0 || lower === 'vp8') return 'VP8';
    if (lower.indexOf('av01') === 0 || lower === 'av1') return 'AV1';
    if (lower.indexOf('mp4a') === 0 || lower === 'aac') return 'AAC';
    var base = cleaned.split('.')[0].trim();
    return base ? base.toUpperCase() : '';
  }

  function formatBytesCompact(bytes) {
    var num = Number(bytes);
    if (!Number.isFinite(num) || num <= 0) return '';
    var gb = 1024 * 1024 * 1024;
    var mb = 1024 * 1024;
    var kb = 1024;
    if (num >= gb) {
      return (num / gb).toFixed(1).replace(/\.0$/, '') + ' GB';
    }
    if (num >= mb) {
      return String(Math.round(num / mb)) + ' MB';
    }
    if (num >= kb) {
      return String(Math.round(num / kb)) + ' KB';
    }
    return String(Math.round(num)) + ' B';
  }

  function extractBitrateLabel(fmt) {
    var raw = fmt.abr !== undefined ? fmt.abr : (fmt.bitrate_kbps !== undefined ? fmt.bitrate_kbps : fmt.audio_bitrate);
    if (raw !== undefined && raw !== null && raw !== '') {
      if (typeof raw === 'number' && Number.isFinite(raw) && raw > 0) {
        return String(Math.round(raw)) + 'K';
      }
      var str = String(raw).trim();
      if (str) {
        var mStr = str.match(/^(\d+(?:\.\d+)?)\s*(k(?:bps)?)?$/i);
        if (mStr) return String(Math.round(parseFloat(mStr[1]))) + 'K';
        return str.toUpperCase();
      }
    }
    if (typeof fmt.label === 'string') {
      var mLabel = fmt.label.match(/\b(\d+)\s*k(?:bps)?\b/i);
      if (mLabel) return mLabel[1] + 'K';
    }
    return '';
  }

  function isAudioOnlyFormat(fmt) {
    if (!fmt || typeof fmt !== 'object') return false;
    if (fmt.is_audio_only || fmt.audio_only || fmt.audioOnly) return true;
    var height = Number(fmt.height || 0);
    if (height > 0) return false;
    var ext = String(fmt.container || fmt.ext || '').trim().toLowerCase().replace(/^\./, '');
    if (ext === 'mp3' || ext === 'm4a' || ext === 'opus' || ext === 'aac' || ext === 'ogg' || ext === 'flac' || ext === 'wav') {
      return true;
    }
    var vc = String(fmt.vcodec || fmt.video_codec || '').trim().toLowerCase();
    var ac = String(fmt.acodec || fmt.audio_codec || '').trim().toLowerCase();
    return vc === 'none' && Boolean(ac && ac !== 'none');
  }

  function formatQualityOptionLabel(fmt) {
    if (!fmt || typeof fmt !== 'object') return 'Best Available';
    var sizeBytes = fmt.filesize_bytes !== undefined
      ? fmt.filesize_bytes
      : (fmt.filesize !== undefined ? fmt.filesize : (fmt.filesize_approx !== undefined ? fmt.filesize_approx : fmt.size_bytes));
    var sizeText = formatBytesCompact(sizeBytes);
    var containerRaw = String(fmt.container || fmt.ext || '').trim().replace(/^\./, '');
    var container = containerRaw ? containerRaw.toUpperCase() : '';

    if (isAudioOnlyFormat(fmt)) {
      var audioName = container || 'AUDIO';
      var bitrate = extractBitrateLabel(fmt);
      var audioLabel = audioName + ' \u2014 Audio Only' + (bitrate ? ' (' + bitrate + ')' : '');
      return sizeText ? audioLabel + ' \u2014 ' + sizeText : audioLabel;
    }

    var height = Number(fmt.height || 0);
    var codec = normalizeCodecName(fmt.vcodec || fmt.video_codec);
    var head = '';
    if (height > 0) {
      head = String(Math.round(height)) + 'p';
      if (container) head += ' ' + container;
      if (codec) head += ' (' + codec + ')';
    } else if (fmt.label && String(fmt.label).trim()) {
      head = String(fmt.label).trim();
    } else if (container) {
      head = 'Best ' + container + (codec ? ' (' + codec + ')' : '');
    } else {
      head = 'Best Available';
    }

    return sizeText && head.indexOf(sizeText) === -1 ? head + ' \u2014 ' + sizeText : head;
  }

  function mapFormatToPreset(fmt) {
    if (!fmt || typeof fmt !== 'object') return 'mp4_best';
    var ext = String(fmt.container || fmt.ext || '').trim().toLowerCase().replace(/^\./, '');

    if (isAudioOnlyFormat(fmt)) {
      if (ext === 'mp3') return 'audio_mp3';
      if (ext === 'opus' || ext === 'ogg') return 'audio_opus';
      return 'audio_m4a';
    }

    if (ext === 'mkv') return 'mkv_best';
    if (ext === 'webm') return 'webm_best';

    var height = Number(fmt.height || 0);
    if (height > 1080) return 'mp4_best';
    if (height >= 1080) return 'mp4_1080p';
    if (height >= 600) return 'mp4_720p';
    if (height > 0) return 'mp4_480p';
    return 'mp4_best';
  }

  function normalizeBypassKey(rawUrl) {
    if (!rawUrl || typeof rawUrl !== 'string') return '';
    var trimmed = rawUrl.trim();
    if (!trimmed) return '';
    var parsed = safeParseUrl(trimmed);
    if (!parsed) return '';
    if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') return '';
    parsed.hash = '';
    return parsed.href;
  }

  function createBypassTracker(ttlMs) {
    var ttl = typeof ttlMs === 'number' && Number.isFinite(ttlMs) && ttlMs > 0 ? ttlMs : 15000;
    var entries = new Map();

    function prune(now) {
      var ts = typeof now === 'number' && Number.isFinite(now) ? now : Date.now();
      entries.forEach(function (expiresAt, key) {
        if (ts > expiresAt) {
          entries.delete(key);
        }
      });
    }

    function markBypass(url, now) {
      var key = normalizeBypassKey(url);
      if (!key) return false;
      var ts = typeof now === 'number' && Number.isFinite(now) ? now : Date.now();
      prune(ts);
      entries.set(key, ts + ttl);
      return true;
    }

    function shouldBypass(url, now) {
      var key = normalizeBypassKey(url);
      if (!key) return false;
      var ts = typeof now === 'number' && Number.isFinite(now) ? now : Date.now();
      prune(ts);
      if (!entries.has(key)) return false;
      var expiresAt = entries.get(key);
      entries.delete(key);
      return ts <= expiresAt;
    }

    return {
      markBypass: markBypass,
      shouldBypass: shouldBypass,
      prune: prune,
    };
  }

  function deriveFilenameFromUrl(parsedUrl) {
    if (!parsedUrl || !parsedUrl.pathname) return '';
    var segments = parsedUrl.pathname.split('/').filter(Boolean);
    if (segments.length === 0) return '';
    var last = segments[segments.length - 1];
    try {
      return decodeURIComponent(last);
    } catch (_) {
      return last;
    }
  }

  function filterAndDedupePageLinks(rawLinks, baseUrl, maxCount) {
    var cap = typeof maxCount === 'number' && maxCount > 0 ? Math.floor(maxCount) : 2000;
    if (!Array.isArray(rawLinks) || cap <= 0) return [];
    var seen = new Set();
    var out = [];

    for (var i = 0; i < rawLinks.length && out.length < cap; i++) {
      var item = rawLinks[i];
      var rawUrl = '';
      var rawText = '';
      var rawTag = 'a';

      if (typeof item === 'string') {
        rawUrl = item;
      } else if (item && typeof item === 'object') {
        rawUrl = typeof item.url === 'string'
          ? item.url
          : (typeof item.href === 'string' ? item.href : (typeof item.src === 'string' ? item.src : ''));
        rawText = typeof item.text === 'string' ? item.text : '';
        rawTag = typeof item.tag === 'string' ? item.tag : 'a';
      }

      rawUrl = String(rawUrl || '').trim();
      if (!rawUrl) continue;

      var parsed = null;
      try {
        parsed = baseUrl ? new URL(rawUrl, baseUrl) : new URL(rawUrl);
      } catch (_) {
        parsed = null;
      }
      if (!parsed || (parsed.protocol !== 'http:' && parsed.protocol !== 'https:')) {
        continue;
      }

      parsed.hash = '';
      var href = parsed.href;
      if (seen.has(href)) continue;
      seen.add(href);

      var filename = deriveFilenameFromUrl(parsed);
      var extWithDot = extractExtension(filename);
      var ext = extWithDot ? extWithDot.slice(1) : '';
      var text = String(rawText || '').replace(/\s+/g, ' ').trim().slice(0, 200);
      var tag = String(rawTag || 'a').trim().toLowerCase() || 'a';

      out.push({
        url: href,
        filename: filename,
        ext: ext,
        text: text,
        tag: tag,
      });
    }

    return out;
  }

  function detectMinimalSiteKey(hostname) {
    var h = String(hostname || '').trim().toLowerCase().replace(/\.+$/, '');
    if (!h) return null;
    if (h === 'instagram.com' || h.endsWith('.instagram.com')) return 'instagram';
    if (h === 'whatsapp.com' || h.endsWith('.whatsapp.com')) return 'whatsapp';
    if (
      h === 'facebook.com' ||
      h.endsWith('.facebook.com') ||
      h === 'fb.watch' ||
      h.endsWith('.fb.watch') ||
      h === 'fb.com' ||
      h.endsWith('.fb.com')
    ) {
      return 'facebook';
    }
    if (
      h === 'threads.net' ||
      h.endsWith('.threads.net') ||
      h === 'threads.com' ||
      h.endsWith('.threads.com')
    ) {
      return 'threads';
    }
    if (
      h === 'x.com' ||
      h.endsWith('.x.com') ||
      h === 'twitter.com' ||
      h.endsWith('.twitter.com')
    ) {
      return 'x';
    }
    if (h === 'tiktok.com' || h.endsWith('.tiktok.com')) return 'tiktok';
    if (h === 'web.telegram.org' || h.endsWith('.web.telegram.org')) return 'telegram';
    if (
      h === 'pinterest.com' ||
      h.endsWith('.pinterest.com') ||
      /^([a-z0-9-]+\.)*pinterest\.[a-z]{2,3}(\.[a-z]{2})?$/.test(h)
    ) {
      return 'pinterest';
    }
    if (h === 'reddit.com' || h.endsWith('.reddit.com')) return 'reddit';
    return null;
  }

  function detectSiteUiMode(hostname) {
    return detectMinimalSiteKey(hostname) ? 'minimal_icon' : 'capsule';
  }

  function extractInstagramShortcode(rawUrl) {
    var parsed = safeParseUrl(rawUrl);
    if (!parsed) return null;
    var path = parsed.pathname || '';
    var mPost = /\/p\/([A-Za-z0-9_-]+)/.exec(path);
    if (mPost) return { kind: 'post', code: mPost[1], storyId: null };
    var mThreads = /\/post\/([A-Za-z0-9_-]+)/.exec(path);
    if (mThreads) return { kind: 'post', code: mThreads[1], storyId: null };
    var mReel = /\/reels?\/([A-Za-z0-9_-]+)/.exec(path);
    if (mReel) return { kind: 'reel', code: mReel[1], storyId: null };
    var mStory = /\/stories\/[^/]+\/(\d+)/.exec(path);
    if (mStory) return { kind: 'story', code: null, storyId: mStory[1] };
    return null;
  }

  function readU32BE(u8, off) {
    return (
      ((u8[off] << 24) >>> 0) +
      (u8[off + 1] << 16) +
      (u8[off + 2] << 8) +
      u8[off + 3]
    );
  }

  function readFourCC(u8, off) {
    return String.fromCharCode(u8[off], u8[off + 1], u8[off + 2], u8[off + 3]);
  }

  function validateMp4BufferBoxes(bufLike) {
    var u8 =
      bufLike instanceof Uint8Array
        ? bufLike
        : new Uint8Array(bufLike || 0);
    var len = u8.byteLength;
    if (len < 8) return { ok: false, reason: 'empty_or_short' };

    var pos = 0;
    var step = 0;
    var seenFtyp = false;
    var seenMoov = false;
    var seenMoof = false;
    var seenSidx = false;

    while (pos < len && step < 65536) {
      if (len - pos < 8) return { ok: false, reason: 'truncated' };
      var size32 = readU32BE(u8, pos);
      var btype = readFourCC(u8, pos + 4);
      var boxSize = size32;
      if (size32 === 1) {
        if (len - pos < 16) return { ok: false, reason: 'truncated' };
        var hi = readU32BE(u8, pos + 8);
        var lo = readU32BE(u8, pos + 12);
        boxSize = hi * 4294967296 + lo;
        if (boxSize < 16) return { ok: false, reason: 'truncated' };
      } else if (size32 === 0) {
        boxSize = len - pos;
      } else if (size32 < 8) {
        return { ok: false, reason: 'truncated' };
      }

      if (step === 0) {
        if (btype === 'moof' || btype === 'sidx' || btype === 'styp') {
          return { ok: false, reason: 'fragment_only' };
        }
        if (btype !== 'ftyp') {
          return { ok: false, reason: 'missing_ftyp' };
        }
        seenFtyp = true;
      }

      if (btype === 'moov') seenMoov = true;
      else if (btype === 'moof') {
        seenMoof = true;
        if (!seenMoov) return { ok: false, reason: 'fragment_only' };
      } else if (btype === 'sidx') {
        seenSidx = true;
      }

      if (pos + boxSize > len) return { ok: false, reason: 'truncated' };
      pos += boxSize;
      step += 1;
    }

    if (!seenFtyp) return { ok: false, reason: 'missing_ftyp' };
    if ((seenMoof || seenSidx) && !seenMoov) return { ok: false, reason: 'fragment_only' };
    if (!seenMoov) return { ok: false, reason: 'missing_moov' };
    if (pos !== len) return { ok: false, reason: 'truncated' };
    return { ok: true, reason: null };
  }

  async function validateMp4BlobBoxes(blob) {
    if (!blob || typeof blob.size !== 'number' || blob.size < 8) {
      return { ok: false, reason: 'empty_or_short' };
    }
    var len = blob.size;
    var pos = 0;
    var step = 0;
    var seenFtyp = false;
    var seenMoov = false;
    var seenMoof = false;
    var seenSidx = false;

    while (pos < len && step < 65536) {
      if (len - pos < 8) return { ok: false, reason: 'truncated' };
      var headBuf = await blob.slice(pos, Math.min(len, pos + 16)).arrayBuffer();
      var u8 = new Uint8Array(headBuf);
      if (u8.byteLength < 8) return { ok: false, reason: 'truncated' };
      var size32 = readU32BE(u8, 0);
      var btype = readFourCC(u8, 4);
      var boxSize = size32;
      if (size32 === 1) {
        if (u8.byteLength < 16) return { ok: false, reason: 'truncated' };
        var hi = readU32BE(u8, 8);
        var lo = readU32BE(u8, 12);
        boxSize = hi * 4294967296 + lo;
        if (boxSize < 16) return { ok: false, reason: 'truncated' };
      } else if (size32 === 0) {
        boxSize = len - pos;
      } else if (size32 < 8) {
        return { ok: false, reason: 'truncated' };
      }

      if (step === 0) {
        if (btype === 'moof' || btype === 'sidx' || btype === 'styp') {
          return { ok: false, reason: 'fragment_only' };
        }
        if (btype !== 'ftyp') {
          return { ok: false, reason: 'missing_ftyp' };
        }
        seenFtyp = true;
      }

      if (btype === 'moov') seenMoov = true;
      else if (btype === 'moof') {
        seenMoof = true;
        if (!seenMoov) return { ok: false, reason: 'fragment_only' };
      } else if (btype === 'sidx') {
        seenSidx = true;
      }

      if (pos + boxSize > len) return { ok: false, reason: 'truncated' };
      pos += boxSize;
      step += 1;
    }

    if (!seenFtyp) return { ok: false, reason: 'missing_ftyp' };
    if ((seenMoof || seenSidx) && !seenMoov) return { ok: false, reason: 'fragment_only' };
    if (!seenMoov) return { ok: false, reason: 'missing_moov' };
    if (pos !== len) return { ok: false, reason: 'truncated' };
    return { ok: true, reason: null };
  }

  function validateImageMagicBytes(bufLike) {
    var u8 =
      bufLike instanceof Uint8Array
        ? bufLike
        : new Uint8Array(bufLike || 0);
    if (u8.byteLength < 4) return { ok: false, reason: 'empty_or_short' };
    if (u8[0] === 0xff && u8[1] === 0xd8 && u8[2] === 0xff) return { ok: true, reason: null };
    if (u8[0] === 0x89 && u8[1] === 0x50 && u8[2] === 0x4e && u8[3] === 0x47) return { ok: true, reason: null };
    if (u8.byteLength >= 6 && readFourCC(u8, 0) === 'GIF8' && (u8[4] === 0x37 || u8[4] === 0x39) && u8[5] === 0x61) {
      return { ok: true, reason: null };
    }
    if (u8.byteLength >= 12 && readFourCC(u8, 0) === 'RIFF' && readFourCC(u8, 8) === 'WEBP') {
      return { ok: true, reason: null };
    }
    if (u8.byteLength >= 12 && readFourCC(u8, 4) === 'ftyp') {
      var brand = readFourCC(u8, 8);
      if (brand === 'avif' || brand === 'avis' || brand === 'heic' || brand === 'heix' || brand === 'hevc' || brand === 'mif1') {
        return { ok: true, reason: null };
      }
    }
    return { ok: false, reason: 'not_an_image' };
  }

  function extractNormalizedHost(urlOrHost) {
    if (!urlOrHost || typeof urlOrHost !== 'string') return '';
    var trimmed = urlOrHost.trim();
    if (!trimmed) return '';
    var parsed = safeParseUrl(trimmed);
    if (parsed && parsed.hostname) {
      return parsed.hostname.toLowerCase().replace(/\.+$/, '');
    }
    var lower = trimmed.toLowerCase();
    var withoutScheme = lower.replace(/^https?:\/\//, '');
    var authority = withoutScheme.split(/[/?#]/)[0] || '';
    var hostOnly = authority.replace(/:\d+$/, '').replace(/\.+$/, '');
    return hostOnly;
  }

  function matchBrowserSiteRule(rules, urlOrHost) {
    if (!Array.isArray(rules) || rules.length === 0) return null;
    var targetHost = extractNormalizedHost(urlOrHost);
    if (!targetHost) return null;

    var best = null;
    var bestIsExact = false;
    var bestLen = -1;

    for (var i = 0; i < rules.length; i++) {
      var rule = rules[i];
      if (!rule || typeof rule !== 'object') continue;
      if (rule.enabled === false) continue;
      var pattern = String(rule.host_pattern || '').trim().toLowerCase().replace(/\.+$/, '');
      if (!pattern) continue;

      var isExact = false;
      var matchLen = 0;
      if (pattern.startsWith('*.')) {
        var suffix = pattern.slice(2);
        if (!suffix) continue;
        if (targetHost.length <= suffix.length + 1) continue;
        if (!targetHost.endsWith('.' + suffix)) continue;
        isExact = false;
        matchLen = suffix.length;
      } else {
        if (targetHost !== pattern) continue;
        isExact = true;
        matchLen = pattern.length;
      }

      if (
        best === null ||
        (isExact && !bestIsExact) ||
        (isExact === bestIsExact && matchLen > bestLen)
      ) {
        best = rule;
        bestIsExact = isExact;
        bestLen = matchLen;
      }
    }

    return best;
  }

  return {
    classifyMediaUrl: classifyMediaUrl,
    parseMetaEfgParam: parseMetaEfgParam,
    normalizeCapturedMediaRequest: normalizeCapturedMediaRequest,
    analyzeHlsManifest: analyzeHlsManifest,
    analyzeDashManifest: analyzeDashManifest,
    parseIso8601DurationSeconds: parseIso8601DurationSeconds,
    upsertTabMedia: upsertTabMedia,
    scoreEntry: scoreEntry,
    shouldInterceptBrowserDownload: shouldInterceptBrowserDownload,
    isHostHidden: isHostHidden,
    matchBrowserSiteRule: matchBrowserSiteRule,
    isEncryptedWebAppHost: isEncryptedWebAppHost,
    isEncryptedSwMediaUrl: isEncryptedSwMediaUrl,
    detectMinimalSiteKey: detectMinimalSiteKey,
    detectSiteUiMode: detectSiteUiMode,
    extractInstagramShortcode: extractInstagramShortcode,
    validateMp4BufferBoxes: validateMp4BufferBoxes,
    validateMp4BlobBoxes: validateMp4BlobBoxes,
    validateImageMagicBytes: validateImageMagicBytes,
    extensionFromMime: extensionFromMime,
    buildLocalVideoFilename: buildLocalVideoFilename,
    buildLocalMediaFilename: buildLocalMediaFilename,
    buildSmartMediaFilename: buildSmartMediaFilename,
    pickBestImageSrcFromSrcset: pickBestImageSrcFromSrcset,
    isEligibleMediaImage: isEligibleMediaImage,
    formatQualityOptionLabel: formatQualityOptionLabel,
    mapFormatToPreset: mapFormatToPreset,
    createBypassTracker: createBypassTracker,
    filterAndDedupePageLinks: filterAndDedupePageLinks,
  };
});
