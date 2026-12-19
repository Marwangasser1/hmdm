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
  };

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
    if (item.kind === 'direct' && !item.isLikelyAd) return 300;
    if (!item.isLikelyAd && !item.isDrm) return 200;
    if (item.isDrm) return 50;
    return 10;
  }

  function upsertTabMedia(existingList, candidate, maxPerTab) {
    var cap = typeof maxPerTab === 'number' && maxPerTab > 0 ? maxPerTab : 25;
    var list = Array.isArray(existingList) ? existingList.slice() : [];
    var now = Date.now();
    var mergedHeaders = Object.assign({}, candidate.headers || {});
    var existingIdx = -1;

    for (var i = 0; i < list.length; i++) {
      if (list[i].url === candidate.url) {
        existingIdx = i;
        break;
      }
    }

    if (existingIdx !== -1) {
      var prev = list[existingIdx];
      var updated = Object.assign({}, prev, candidate, {
        headers: Object.assign({}, prev.headers || {}, mergedHeaders),
        updatedAt: now,
      });
      list[existingIdx] = updated;
    } else {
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
            updatedAt: now,
          },
          candidate,
          { headers: mergedHeaders }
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

  function extensionFromMime(mimeType) {
    var base = String(mimeType || '').split(';')[0].trim().toLowerCase();
    return MIME_EXTENSION_MAP[base] || '.mp4';
  }

  function pad2(n) {
    return n < 10 ? '0' + String(n) : String(n);
  }

  function buildLocalVideoFilename(pageTitle, hostname, mimeType, nowDate) {
    var d = nowDate instanceof Date && !Number.isNaN(nowDate.getTime()) ? nowDate : new Date();
    var stamp =
      String(d.getFullYear()) +
      pad2(d.getMonth() + 1) +
      pad2(d.getDate()) +
      '-' +
      pad2(d.getHours()) +
      pad2(d.getMinutes()) +
      pad2(d.getSeconds());

    var cleanTitle = String(pageTitle || '')
      .replace(/^\(\d+\)\s*/, '')
      .replace(/[<>:"/\\|?*\x00-\x1f]/g, ' ')
      .replace(/\s+/g, ' ')
      .trim()
      .slice(0, 80)
      .trim();

    if (!cleanTitle) {
      cleanTitle = String(hostname || '')
        .trim()
        .toLowerCase()
        .replace(/[^a-z0-9_-]+/g, '_')
        .replace(/^_+|_+$/g, '') || 'hmdm_video';
    }

    return cleanTitle + '_' + stamp + extensionFromMime(mimeType);
  }

  return {
    classifyMediaUrl: classifyMediaUrl,
    analyzeHlsManifest: analyzeHlsManifest,
    analyzeDashManifest: analyzeDashManifest,
    parseIso8601DurationSeconds: parseIso8601DurationSeconds,
    upsertTabMedia: upsertTabMedia,
    scoreEntry: scoreEntry,
    shouldInterceptBrowserDownload: shouldInterceptBrowserDownload,
    isHostHidden: isHostHidden,
    isEncryptedWebAppHost: isEncryptedWebAppHost,
    isEncryptedSwMediaUrl: isEncryptedSwMediaUrl,
    extensionFromMime: extensionFromMime,
    buildLocalVideoFilename: buildLocalVideoFilename,
  };
});
