if (typeof importScripts === 'function' && !globalThis.HmdmSafetyRules) {
  importScripts('safety_rules.js');
}
if (typeof importScripts === 'function' && !globalThis.HmdmMediaRules) {
  importScripts('media_rules.js');
}

const SAFETY_BLOCK_ERROR =
  'Blocked by HMDM Content Safety Shield | تم حظر هذا المحتوى بواسطة درع الأمان المدمج في HMDM';

function checkSafetyUrls(urls) {
  const safety = globalThis.HmdmSafetyRules;
  if (!safety || typeof safety.isBlockedSafetyHost !== 'function') {
    return { blocked: false, category: null, matchedHost: null };
  }
  for (let i = 0; i < urls.length; i++) {
    const candidate = urls[i];
    if (!candidate || typeof candidate !== 'string') continue;
    const res = safety.isBlockedSafetyHost(candidate);
    if (res && res.blocked) {
      return res;
    }
  }
  return { blocked: false, category: null, matchedHost: null };
}

const HOST_NAME = 'com.hmdm.host';
const MAX_RECONNECT_MS = 16000;
const REQUEST_TIMEOUT_MS = 12000;
const WAKE_PING_TIMEOUT_MS = 22000;
const PROBE_TIMEOUT_MS = 30000;
const MAX_MEDIA_PER_TAB = 25;
const MAX_PAGE_LINKS = 2000;
const MAX_OPEN_LINKS_FRAME_BYTES = 900000;
const STORAGE_INTERCEPT_KEY = 'hmdmInterceptDownloads';
const STORAGE_SITE_RULES_KEY = 'hmdmSiteRules';
const SITE_RULES_REFRESH_INTERVAL_MS = 60000;
const CONTEXT_MENU_ID = 'hmdm-download-target';
const GRAB_PAGE_LINKS_MENU_ID = 'hmdm-grab-page-links';
const ALLOWED_CAPTURED_HEADERS = new Set([
  'referer',
  'origin',
  'user-agent',
  'authorization',
  'cookie',
]);

let port = null;
let reconnectMs = 500;
let reconnectTimer = null;
let requestSeq = 0;
const pendingRequests = new Map();
const requestHeadersCache = new Map();
const tabMutationQueues = new Map();
const inspectedManifestUrls = new Set();
const bypassTracker = globalThis.HmdmMediaRules.createBypassTracker(15000);
let cachedSiteRules = [];
let lastSiteRulesSyncAt = 0;
let siteRulesSyncInFlight = null;

function sanitizeBrowserSiteRules(rawRules) {
  if (!Array.isArray(rawRules)) return [];
  const out = [];
  for (let i = 0; i < rawRules.length; i++) {
    const r = rawRules[i];
    if (!r || typeof r.host_pattern !== 'string' || !r.host_pattern.trim()) continue;
    out.push({
      host_pattern: r.host_pattern.trim(),
      disable_floating_button: Boolean(r.disable_floating_button),
      bypass_interception: Boolean(r.bypass_interception),
    });
  }
  return out;
}

function hydrateSiteRulesFromSession() {
  if (!chrome.storage || !chrome.storage.session) return Promise.resolve(cachedSiteRules);
  return chrome.storage.session
    .get([STORAGE_SITE_RULES_KEY])
    .then((stored) => {
      if (stored && Array.isArray(stored[STORAGE_SITE_RULES_KEY])) {
        cachedSiteRules = sanitizeBrowserSiteRules(stored[STORAGE_SITE_RULES_KEY]);
      }
      return cachedSiteRules;
    })
    .catch(() => cachedSiteRules);
}

function isSiteRuleBypassed(urls, rulesList) {
  const list = Array.isArray(rulesList) ? rulesList : cachedSiteRules;
  if (!list || list.length === 0) return false;
  const rulesApi = globalThis.HmdmMediaRules;
  if (!rulesApi || typeof rulesApi.matchBrowserSiteRule !== 'function') return false;
  for (let i = 0; i < urls.length; i++) {
    const candidate = urls[i];
    if (!candidate || typeof candidate !== 'string') continue;
    const matched = rulesApi.matchBrowserSiteRule(list, candidate);
    if (matched && matched.bypass_interception) {
      return true;
    }
  }
  return false;
}

function refreshSiteRulesFromNative() {
  if (siteRulesSyncInFlight) return siteRulesSyncInFlight;
  siteRulesSyncInFlight = sendToNativeHost({ type: 'get_site_rules' }, REQUEST_TIMEOUT_MS, false)
    .then((reply) => {
      if (
        reply &&
        reply.ok &&
        reply.response &&
        reply.response.type === 'site_rules' &&
        Array.isArray(reply.response.rules)
      ) {
        cachedSiteRules = sanitizeBrowserSiteRules(reply.response.rules);
        lastSiteRulesSyncAt = Date.now();
        if (chrome.storage && chrome.storage.session) {
          chrome.storage.session.set({ [STORAGE_SITE_RULES_KEY]: cachedSiteRules }).catch(() => {});
        }
      }
      return cachedSiteRules;
    })
    .catch(() => cachedSiteRules)
    .finally(() => {
      siteRulesSyncInFlight = null;
    });
  return siteRulesSyncInFlight;
}

void hydrateSiteRulesFromSession();
setInterval(() => {
  if (port) {
    void refreshSiteRulesFromNative();
  }
}, SITE_RULES_REFRESH_INTERVAL_MS);

function isPermanentNativeHostError(errMsg) {
  return /forbidden|not found|access.*denied/i.test(String(errMsg || ''));
}

const RETRYABLE_IPC_TYPES = new Set([
  'ping',
  'hello',
  'show_main',
  'probe_media',
  'enqueue_download',
  'get_site_rules',
]);

function updateSessionStatus(status, detail) {
  chrome.storage.session
    .set({
      hmdmStatus: status,
      hmdmDetail: detail || '',
      updatedAt: Date.now(),
    })
    .catch(() => {});
}

function scheduleReconnect() {
  if (reconnectTimer !== null) return;
  const delay = reconnectMs;
  reconnectMs = Math.min(reconnectMs * 2, MAX_RECONNECT_MS);
  reconnectTimer = setTimeout(() => {
    reconnectTimer = null;
    ensurePort();
  }, delay);
}

function ensurePort() {
  if (port) return port;
  try {
    const nextPort = chrome.runtime.connectNative(HOST_NAME);
    nextPort.onMessage.addListener((msg) => {
      reconnectMs = 500;
      let detail = (msg && msg.type) || 'ok';
      if (msg && msg.app && msg.version) {
        detail = `${msg.app} v${msg.version}`;
      } else if (msg && msg.type === 'download_accepted' && msg.filename) {
        detail = msg.filename;
      }
      updateSessionStatus('connected', detail);
      const reqId = msg && typeof msg.request_id === 'string' ? msg.request_id : null;
      if (reqId && pendingRequests.has(reqId)) {
        const pending = pendingRequests.get(reqId);
        pendingRequests.delete(reqId);
        clearTimeout(pending.timer);
        pending.resolve({ ok: true, response: msg });
        return;
      }
      // If a response arrives without request_id, only resolve when no keyed entries were timed out ambiguity-free.
      if (!reqId && pendingRequests.size === 1) {
        const [firstKey, pending] = pendingRequests.entries().next().value;
        pendingRequests.delete(firstKey);
        clearTimeout(pending.timer);
        pending.resolve({ ok: true, response: msg });
      }
    });

    nextPort.onDisconnect.addListener(() => {
      const errMsg = chrome.runtime.lastError
        ? chrome.runtime.lastError.message
        : 'Native host disconnected';
      port = null;
      const permanent = isPermanentNativeHostError(errMsg);
      updateSessionStatus(permanent ? 'error' : 'disconnected', errMsg);
      for (const [, pending] of pendingRequests) {
        clearTimeout(pending.timer);
        pending.resolve({ ok: false, error: errMsg });
      }
      pendingRequests.clear();
      if (!permanent) {
        scheduleReconnect();
      }
    });

    port = nextPort;
    updateSessionStatus('connecting', 'Port opened');
    setTimeout(() => {
      if (port === nextPort) {
        void refreshSiteRulesFromNative();
      }
    }, 50);
    return port;
  } catch (err) {
    updateSessionStatus('error', String(err));
    return null;
  }
}

function sendToNativeHost(payload, timeoutMs, allowRetry = true) {
  const effectiveTimeout =
    typeof timeoutMs === 'number' && Number.isFinite(timeoutMs) && timeoutMs > 0
      ? timeoutMs
      : REQUEST_TIMEOUT_MS;
  return new Promise((resolve) => {
    const activePort = ensurePort();
    if (!activePort) {
      resolve({ ok: false, error: 'Failed to open Native Messaging port' });
      return;
    }
    requestSeq += 1;
    const reqId = `req_${Date.now().toString(36)}_${requestSeq}`;
    const frame = Object.assign({}, payload, { request_id: reqId });
    const timer = setTimeout(() => {
      if (pendingRequests.has(reqId)) {
        pendingRequests.delete(reqId);
        resolve({ ok: false, error: 'Native host timed out' });
      }
    }, effectiveTimeout);
    pendingRequests.set(reqId, { resolve, timer });
    try {
      activePort.postMessage(frame);
    } catch (err) {
      clearTimeout(timer);
      pendingRequests.delete(reqId);
      port = null;
      resolve({ ok: false, error: String(err) });
    }
  }).then((result) => {
    const reqType = payload && typeof payload.type === 'string' ? payload.type : '';
    const errText = result && result.error ? String(result.error) : '';
    const canRetry =
      allowRetry &&
      result &&
      result.ok === false &&
      RETRYABLE_IPC_TYPES.has(reqType) &&
      errText !== 'Native host timed out' &&
      !isPermanentNativeHostError(errText);
    if (!canRetry) {
      return result;
    }
    return new Promise((resolve) => setTimeout(resolve, 150)).then(() =>
      sendToNativeHost(payload, effectiveTimeout, false)
    );
  });
}

function tabStorageKey(tabId) {
  return `tabMedia:${tabId}`;
}

function queueTabUpdate(tabId, mutator) {
  const prev = tabMutationQueues.get(tabId) || Promise.resolve();
  const next = prev
    .then(async () => {
      const key = tabStorageKey(tabId);
      const stored = await chrome.storage.session.get([key]);
      const current = stored[key] || { pageUrl: null, media: [], subtitles: [] };
      const updated = await mutator(current);
      if (updated === null) {
        await chrome.storage.session.remove([key]);
        updateBadgeForTab(tabId, { media: [], subtitles: [] });
        return null;
      }
      await chrome.storage.session.set({ [key]: updated });
      updateBadgeForTab(tabId, updated);
      return updated;
    })
    .catch(() => null);
  tabMutationQueues.set(tabId, next);
  return next;
}

function updateBadgeForTab(tabId, state) {
  if (typeof tabId !== 'number' || tabId < 0) return;
  const media = Array.isArray(state?.media) ? state.media : [];
  const playable = media.filter((m) => !m.isDrm && !m.isLikelyAd);
  const fallbackPlayable = media.filter((m) => !m.isDrm);
  const drmOnly = media.length > 0 && fallbackPlayable.length === 0 && media.some((m) => m.isDrm);

  if (drmOnly) {
    chrome.action.setBadgeText({ tabId, text: 'DRM' }).catch(() => {});
    chrome.action.setBadgeBackgroundColor({ tabId, color: '#dc2626' }).catch(() => {});
    return;
  }

  const count = playable.length > 0 ? playable.length : fallbackPlayable.length;
  if (count > 0) {
    chrome.action.setBadgeText({ tabId, text: count > 99 ? '99+' : String(count) }).catch(() => {});
    chrome.action.setBadgeBackgroundColor({ tabId, color: '#1d4ed8' }).catch(() => {});
  } else {
    chrome.action.setBadgeText({ tabId, text: '' }).catch(() => {});
  }
}

async function readTabState(tabId) {
  if (typeof tabId !== 'number' || tabId < 0) {
    return { pageUrl: null, media: [], subtitles: [] };
  }
  const key = tabStorageKey(tabId);
  try {
    const stored = await chrome.storage.session.get([key]);
    return stored[key] || { pageUrl: null, media: [], subtitles: [] };
  } catch (_) {
    return { pageUrl: null, media: [], subtitles: [] };
  }
}

function normalizeHeaders(rawList) {
  const out = {};
  for (const h of rawList || []) {
    if (!h || !h.name || typeof h.value !== 'string') continue;
    const lower = h.name.toLowerCase();
    if (!ALLOWED_CAPTURED_HEADERS.has(lower)) continue;
    const canonical =
      lower === 'user-agent'
        ? 'User-Agent'
        : lower.charAt(0).toUpperCase() + lower.slice(1);
    out[canonical] = h.value;
  }
  return out;
}

function extractContentType(responseHeaders) {
  for (const h of responseHeaders || []) {
    if (h && h.name && h.name.toLowerCase() === 'content-type' && h.value) {
      return h.value;
    }
  }
  return '';
}

async function inspectManifestAndAnnotate(tabId, url, kind) {
  const cacheKey = `${tabId}:${url}`;
  if (inspectedManifestUrls.has(cacheKey)) return;
  inspectedManifestUrls.add(cacheKey);
  if (inspectedManifestUrls.size > 400) {
    inspectedManifestUrls.clear();
  }

  try {
    const controller = new AbortController();
    const timeout = setTimeout(() => controller.abort(), 4500);
    const resp = await fetch(url, { method: 'GET', signal: controller.signal });
    clearTimeout(timeout);
    if (!resp.ok) return;

    const text = (await resp.text()).slice(0, 262144);
    const analysis =
      kind === 'hls'
        ? globalThis.HmdmMediaRules.analyzeHlsManifest(text, url)
        : globalThis.HmdmMediaRules.analyzeDashManifest(text);

    await queueTabUpdate(tabId, (state) => {
      const nextMedia = globalThis.HmdmMediaRules.upsertTabMedia(
        state.media,
        {
          url,
          kind,
          durationSeconds: analysis.durationSeconds,
          isMasterPlaylist: analysis.isMasterPlaylist,
          isMainFeature: analysis.isMainFeature,
          isLikelyAd: analysis.isLikelyAd,
          isDrm: analysis.isDrm,
          drmSystem: analysis.drmSystem,
          subtitles: analysis.subtitles || [],
        },
        MAX_MEDIA_PER_TAB
      );

      const nextSubs = Array.isArray(state.subtitles) ? state.subtitles.slice() : [];
      for (const sub of analysis.subtitles || []) {
        if (!nextSubs.some((s) => s.url === sub.url)) {
          nextSubs.push(sub);
        }
      }
      return {
        pageUrl: state.pageUrl,
        media: nextMedia,
        subtitles: nextSubs.slice(0, 20),
      };
    });
  } catch (_) {
    // Ignore CORS or network inspection errors; keep detected stream URL cleanly.
  }
}

function recordDetectedMedia(tabId, url, classification, headers, initiatorUrl, frameId) {
  if (typeof tabId !== 'number' || tabId < 0 || !classification) return;
  const rules = globalThis.HmdmMediaRules;
  const normalizedUrl = classification.url || url;
  const headerRef = (headers && (headers.Referer || headers.referer || headers.Origin || headers.origin)) || null;
  if (checkSafetyUrls([normalizedUrl, url, initiatorUrl, headerRef]).blocked) {
    return;
  }

  // Encrypted messaging SW stream URLs are ephemeral; content.js reads the live element directly.
  if (rules && typeof rules.isEncryptedSwMediaUrl === 'function' && rules.isEncryptedSwMediaUrl(normalizedUrl)) {
    return;
  }

  if (classification.kind === 'subtitle') {
    const langMatch = normalizedUrl.match(/[._-](ar|en|ara|eng)\.(?:vtt|srt|ass)/i);
    void queueTabUpdate(tabId, (state) => {
      if (checkSafetyUrls([state.pageUrl]).blocked) {
        return { pageUrl: state.pageUrl, media: [], subtitles: [] };
      }
      const subs = Array.isArray(state.subtitles) ? state.subtitles.slice() : [];
      if (!subs.some((s) => s.url === normalizedUrl)) {
        subs.push({
          url: normalizedUrl,
          language: langMatch ? langMatch[1].toLowerCase().slice(0, 2) : null,
          label: null,
        });
      }
      return {
        pageUrl: state.pageUrl,
        media: state.media || [],
        subtitles: subs.slice(0, 20),
      };
    });
    return;
  }

  void queueTabUpdate(tabId, (state) => {
    if (checkSafetyUrls([state.pageUrl]).blocked) {
      return { pageUrl: state.pageUrl, media: [], subtitles: [] };
    }
    const candidate = {
      url: normalizedUrl,
      kind: classification.kind,
      headers: headers || {},
      initiatorUrl: initiatorUrl || null,
      frameId: typeof frameId === 'number' ? frameId : 0,
    };
    if (classification.assetId) candidate.assetId = classification.assetId;
    if (classification.mediaTrack) candidate.mediaTrack = classification.mediaTrack;
    if (typeof classification.bitrate === 'number' && classification.bitrate > 0) {
      candidate.bitrate = classification.bitrate;
    }
    if (typeof classification.durationSeconds === 'number' && classification.durationSeconds > 0) {
      candidate.durationSeconds = classification.durationSeconds;
    }
    if (typeof classification.isProgressive === 'boolean') {
      candidate.isProgressive = classification.isProgressive;
    }

    const nextMedia = rules.upsertTabMedia(
      state.media,
      candidate,
      MAX_MEDIA_PER_TAB
    );
    return {
      pageUrl: state.pageUrl,
      media: nextMedia,
      subtitles: state.subtitles || [],
    };
  });

  if (classification.isManifest) {
    void inspectManifestAndAnnotate(tabId, normalizedUrl, classification.kind);
  }
}

function onBeforeSendHeadersListener(details) {
  if (details.tabId < 0) return;
  const headers = normalizeHeaders(details.requestHeaders);
  if (
    checkSafetyUrls([
      details.url,
      details.initiator,
      details.documentUrl,
      headers.Referer,
      headers.Origin,
    ]).blocked
  ) {
    return;
  }
  if (
    isSiteRuleBypassed([
      details.url,
      details.initiator,
      details.documentUrl,
      headers.Referer,
      headers.Origin,
    ])
  ) {
    return;
  }
  requestHeadersCache.set(details.requestId, headers);
  if (requestHeadersCache.size > 500) {
    const firstKey = requestHeadersCache.keys().next().value;
    if (firstKey !== undefined) requestHeadersCache.delete(firstKey);
  }

  const rules = globalThis.HmdmMediaRules;
  const cls =
    rules && typeof rules.normalizeCapturedMediaRequest === 'function'
      ? rules.normalizeCapturedMediaRequest(details.url, '')
      : rules.classifyMediaUrl(details.url, '');
  if (cls) {
    recordDetectedMedia(
      details.tabId,
      cls.url || details.url,
      cls,
      headers,
      details.initiator || details.documentUrl || null,
      details.frameId
    );
  }
}

try {
  chrome.webRequest.onBeforeSendHeaders.addListener(
    onBeforeSendHeadersListener,
    { urls: ['http://*/*', 'https://*/*'] },
    ['requestHeaders', 'extraHeaders']
  );
} catch (_) {
  // Firefox MV3 rejects 'extraHeaders'; fall back to standard 'requestHeaders'.
  chrome.webRequest.onBeforeSendHeaders.addListener(
    onBeforeSendHeadersListener,
    { urls: ['http://*/*', 'https://*/*'] },
    ['requestHeaders']
  );
}

chrome.webRequest.onHeadersReceived.addListener(
  (details) => {
    if (details.tabId < 0) {
      requestHeadersCache.delete(details.requestId);
      return;
    }
    const headers = requestHeadersCache.get(details.requestId) || {};
    requestHeadersCache.delete(details.requestId);
    if (
      checkSafetyUrls([
        details.url,
        details.initiator,
        details.documentUrl,
        headers.Referer,
        headers.Origin,
      ]).blocked
    ) {
      return;
    }
    if (
      isSiteRuleBypassed([
        details.url,
        details.initiator,
        details.documentUrl,
        headers.Referer,
        headers.Origin,
      ])
    ) {
      return;
    }

    const contentType = extractContentType(details.responseHeaders);
    const rules = globalThis.HmdmMediaRules;
    const cls =
      rules && typeof rules.normalizeCapturedMediaRequest === 'function'
        ? rules.normalizeCapturedMediaRequest(details.url, contentType)
        : rules.classifyMediaUrl(details.url, contentType);
    if (cls) {
      recordDetectedMedia(
        details.tabId,
        cls.url || details.url,
        cls,
        headers,
        details.initiator || details.documentUrl || null,
        details.frameId
      );
    }
  },
  { urls: ['http://*/*', 'https://*/*'] },
  ['responseHeaders']
);

chrome.tabs.onRemoved.addListener((tabId) => {
  void queueTabUpdate(tabId, () => null);
});

chrome.tabs.onUpdated.addListener((tabId, changeInfo) => {
  if (!changeInfo.url) return;
  let nextBase = changeInfo.url;
  try {
    const parsed = new URL(changeInfo.url);
    nextBase = `${parsed.origin}${parsed.pathname}${parsed.search}`;
  } catch (_) {}

  void queueTabUpdate(tabId, (state) => {
    if (state.pageUrl === nextBase) return state;
    return { pageUrl: nextBase, media: [], subtitles: [] };
  });
});

async function collectCookiesForUrls(targetUrl, pageUrl) {
  // C1: Collect cookies strictly for the media/target URL itself — never pull pageUrl session cookies!
  const candidates = [];
  if (targetUrl && targetUrl.startsWith('http')) {
    candidates.push(targetUrl);
  }

  let topLevelSite = null;
  try {
    if (pageUrl) topLevelSite = new URL(pageUrl).origin;
  } catch (_) {}

  const seen = new Set();
  const out = [];
  for (const url of candidates) {
    let cookies = [];
    try {
      if (topLevelSite) {
        cookies = await chrome.cookies.getAll({
          url,
          partitionKey: { topLevelSite },
        });
      } else {
        cookies = await chrome.cookies.getAll({ url });
      }
    } catch (_) {
      try {
        cookies = await chrome.cookies.getAll({ url });
      } catch (_) {
        cookies = [];
      }
    }

    for (const c of cookies || []) {
      const dedupeKey = `${c.domain}|${c.path}|${c.name}`;
      if (seen.has(dedupeKey)) continue;
      seen.add(dedupeKey);
      out.push({
        domain: c.domain || '',
        include_subdomains: Boolean(c.domain && c.domain.startsWith('.')),
        path: c.path || '/',
        secure: Boolean(c.secure),
        expires_at: c.expirationDate ? Math.floor(c.expirationDate) : 0,
        name: c.name || '',
        value: c.value || '',
      });
    }
  }
  return out;
}

async function resolveTabMediaResponse(requestedTabId) {
  const state = await readTabState(requestedTabId);
  const media = Array.isArray(state.media) ? state.media : [];
  const subtitles = Array.isArray(state.subtitles) ? state.subtitles : [];
  const playable = media.filter((m) => !m.isDrm);
  const drmItem = media.find((m) => m.isDrm) || null;
  return {
    ok: true,
    media,
    subtitles,
    topDrm: playable.length === 0 ? drmItem : null,
  };
}

function setupContextMenus() {
  if (!chrome.contextMenus) return;
  try {
    chrome.contextMenus.removeAll(() => {
      void chrome.runtime.lastError;
      chrome.contextMenus.create(
        {
          id: CONTEXT_MENU_ID,
          title: 'Download with HMDM',
          contexts: ['link', 'video', 'audio', 'image'],
        },
        () => {
          void chrome.runtime.lastError;
        }
      );
      chrome.contextMenus.create(
        {
          id: GRAB_PAGE_LINKS_MENU_ID,
          title: 'Download All Links on Page with HMDM',
          contexts: ['page', 'selection'],
        },
        () => {
          void chrome.runtime.lastError;
        }
      );
    });
  } catch (_) {}
}

function fitLinksToFrameBudget(pageUrl, pageTitle, links) {
  let trimmed = links.slice();
  const encoder = typeof TextEncoder === 'function' ? new TextEncoder() : null;
  const measure = (obj) => {
    const json = JSON.stringify(obj);
    return encoder ? encoder.encode(json).length : json.length * 2;
  };
  let payload = {
    type: 'open_page_links',
    page_url: pageUrl || null,
    page_title: pageTitle || null,
    links: trimmed,
  };
  while (trimmed.length > 0 && measure(payload) > MAX_OPEN_LINKS_FRAME_BYTES) {
    trimmed = trimmed.slice(0, Math.floor(trimmed.length * 0.8));
    payload = {
      type: 'open_page_links',
      page_url: pageUrl || null,
      page_title: pageTitle || null,
      links: trimmed,
    };
  }
  return payload;
}

async function sendPageLinksToNativeHost(pageUrl, pageTitle, rawLinks) {
  const rules = globalThis.HmdmMediaRules;
  const links =
    rules && typeof rules.filterAndDedupePageLinks === 'function'
      ? rules.filterAndDedupePageLinks(rawLinks, pageUrl || '', MAX_PAGE_LINKS)
      : [];
  const payload = fitLinksToFrameBudget(pageUrl, pageTitle, links);
  const reply = await sendToNativeHost(payload);
  return Object.assign({}, reply, { count: payload.links.length });
}

function collectAndSendPageLinks(tabId, fallbackPageUrl, fallbackPageTitle) {
  return new Promise((resolve) => {
    if (typeof tabId !== 'number' || tabId < 0) {
      resolve({ ok: false, error: 'No active tab available' });
      return;
    }
    chrome.tabs.sendMessage(
      tabId,
      { action: 'collect_page_links' },
      { frameId: 0 },
      (res) => {
        if (chrome.runtime.lastError || !res || !res.ok) {
          const msg = chrome.runtime.lastError
            ? chrome.runtime.lastError.message
            : (res && res.error) || 'Failed to collect page links';
          resolve({ ok: false, error: msg });
          return;
        }
        const pageUrl = res.page_url || fallbackPageUrl || '';
        const pageTitle = res.page_title || fallbackPageTitle || '';
        void sendPageLinksToNativeHost(pageUrl, pageTitle, res.links || []).then(resolve);
      }
    );
  });
}

chrome.runtime.onInstalled.addListener(() => {
  ensurePort();
  setupContextMenus();
});

chrome.runtime.onStartup.addListener(() => {
  ensurePort();
  setupContextMenus();
});

if (chrome.contextMenus && chrome.contextMenus.onClicked) {
  chrome.contextMenus.onClicked.addListener((info, tab) => {
    const ctxPageUrl = info.pageUrl || (tab && tab.url) || null;
    if (checkSafetyUrls([info.linkUrl, info.srcUrl, ctxPageUrl, tab && tab.url]).blocked) {
      return;
    }
    if (info.menuItemId === GRAB_PAGE_LINKS_MENU_ID) {
      if (tab && typeof tab.id === 'number' && tab.id >= 0) {
        const pageUrl = info.pageUrl || tab.url || '';
        const pageTitle = tab.title || '';
        void collectAndSendPageLinks(tab.id, pageUrl, pageTitle);
      }
      return;
    }

    if (info.menuItemId !== CONTEXT_MENU_ID) return;
    const rawCandidate = info.linkUrl || info.srcUrl || '';
    const pageUrl = info.pageUrl || (tab && tab.url) || null;
    const targetUrl = rawCandidate || pageUrl || '';
    const rules = globalThis.HmdmMediaRules;
    let pageHost = '';
    try {
      pageHost = pageUrl ? new URL(pageUrl).hostname : '';
    } catch (_) {}

    const isBlobTarget = targetUrl.startsWith('blob:');
    const isDataTarget = targetUrl.startsWith('data:');
    const isSwTarget = Boolean(rules && rules.isEncryptedSwMediaUrl(targetUrl));
    const isEncryptedHostFallback = Boolean(
      !rawCandidate && pageHost && rules && rules.isEncryptedWebAppHost(pageHost)
    );
    const isImageContext = info.mediaType === 'image';

    if (isImageContext) {
      if (isBlobTarget || isDataTarget || isSwTarget || isEncryptedHostFallback) {
        if (tab && typeof tab.id === 'number' && tab.id >= 0) {
          chrome.tabs.sendMessage(
            tab.id,
            { action: 'save_in_tab_image', url: rawCandidate || targetUrl },
            () => {
              void chrome.runtime.lastError;
            }
          );
        }
        return;
      }
      if (!targetUrl || (!targetUrl.startsWith('http://') && !targetUrl.startsWith('https://'))) {
        return;
      }
      const title = (tab && tab.title) || null;
      const headers = pageUrl ? { Referer: pageUrl } : {};
      const smartName =
        rules && typeof rules.buildSmartMediaFilename === 'function'
          ? rules.buildSmartMediaFilename(pageUrl || '', title || '', targetUrl, '', 'image', new Date())
          : null;
      void (async () => {
        const cookies = await collectCookiesForUrls(targetUrl, pageUrl);
        await sendToNativeHost({
          type: 'enqueue_download',
          url: targetUrl,
          audio_url: null,
          page_url: pageUrl,
          title,
          filename: smartName,
          source_kind: 'direct',
          format_preset: null,
          headers,
          cookies,
          subtitles: [],
          one_click: null,
        });
      })();
      return;
    }

    if (isBlobTarget || isSwTarget || isEncryptedHostFallback) {
      if (tab && typeof tab.id === 'number' && tab.id >= 0) {
        chrome.tabs.sendMessage(
          tab.id,
          { action: 'save_in_tab_video', url: rawCandidate || targetUrl },
          () => {
            void chrome.runtime.lastError;
          }
        );
      }
      return;
    }

    if (!targetUrl || (!targetUrl.startsWith('http://') && !targetUrl.startsWith('https://'))) {
      return;
    }
    const title = (tab && tab.title) || null;
    const headers = pageUrl ? { Referer: pageUrl } : {};
    void (async () => {
      const cookies = await collectCookiesForUrls(targetUrl, pageUrl);
      await sendToNativeHost({
        type: 'enqueue_download',
        url: targetUrl,
        page_url: pageUrl,
        title,
        filename: null,
        source_kind: info.mediaType === 'video' ? null : null,
        format_preset: null,
        headers,
        cookies,
        subtitles: [],
        one_click: null,
      });
    })();
  });
}

if (chrome.downloads && chrome.downloads.onCreated) {
  chrome.downloads.onCreated.addListener((downloadItem) => {
    if (!downloadItem || downloadItem.byExtensionId === chrome.runtime.id) return;
    const targetUrl = downloadItem.finalUrl || downloadItem.url || '';
    if (!targetUrl) return;
    if (checkSafetyUrls([targetUrl, downloadItem.url, downloadItem.referrer]).blocked) {
      return;
    }

    if (
      bypassTracker.shouldBypass(targetUrl) ||
      (downloadItem.url && downloadItem.url !== targetUrl && bypassTracker.shouldBypass(downloadItem.url))
    ) {
      return;
    }

    void (async () => {
      const effectiveSiteRules =
        cachedSiteRules.length > 0 ? cachedSiteRules : await hydrateSiteRulesFromSession();
      if (isSiteRuleBypassed([targetUrl, downloadItem.url, downloadItem.referrer], effectiveSiteRules)) {
        return;
      }

      let interceptDownloads = true;
      try {
        const stored = await chrome.storage.local.get([STORAGE_INTERCEPT_KEY]);
        if (stored && stored[STORAGE_INTERCEPT_KEY] === false) {
          interceptDownloads = false;
        }
      } catch (_) {}

      const rules = globalThis.HmdmMediaRules;
      if (!rules || !rules.shouldInterceptBrowserDownload(downloadItem, { interceptDownloads })) {
        return;
      }

      const pageUrl = downloadItem.referrer || null;
      const headers = pageUrl ? { Referer: pageUrl } : {};
      let cleanFileName = null;
      if (downloadItem.filename && typeof downloadItem.filename === 'string') {
        const parts = downloadItem.filename.split(/[/\\]/).filter(Boolean);
        if (parts.length > 0) cleanFileName = parts[parts.length - 1];
      }

      const cookies = await collectCookiesForUrls(targetUrl, pageUrl);
      const reply = await sendToNativeHost({
        type: 'enqueue_download',
        url: targetUrl,
        page_url: pageUrl,
        title: null,
        filename: cleanFileName,
        source_kind: 'direct',
        format_preset: null,
        headers,
        cookies,
        subtitles: [],
        one_click: null,
      });

      if (reply && reply.ok && reply.response && reply.response.type === 'download_accepted') {
        try {
          chrome.downloads.cancel(downloadItem.id, () => {
            void chrome.runtime.lastError;
            chrome.downloads.erase({ id: downloadItem.id }, () => {
              void chrome.runtime.lastError;
            });
          });
        } catch (_) {}
      }
    })();
  });
}

chrome.runtime.onMessage.addListener((message, sender, sendResponse) => {
  if (message?.action === 'open_app') {
    void sendToNativeHost({ type: 'show_main' }).then(sendResponse);
    return true;
  }

  if (message?.action === 'send_hello') {
    chrome.tabs.query({ active: true, currentWindow: true }, (tabs) => {
      const activeUrl = tabs && tabs[0] && tabs[0].url ? tabs[0].url : null;
      void sendToNativeHost(
        {
          type: 'hello',
          source: 'browser-mv3',
          tab_url: activeUrl,
        },
        WAKE_PING_TIMEOUT_MS
      ).then(sendResponse);
    });
    return true;
  }

  if (message?.action === 'ping') {
    void sendToNativeHost({ type: 'ping' }, WAKE_PING_TIMEOUT_MS).then(sendResponse);
    return true;
  }

  if (message?.action === 'get_site_rules') {
    void (async () => {
      const forceRefresh = Boolean(message.refresh);
      const isStale = Date.now() - lastSiteRulesSyncAt > SITE_RULES_REFRESH_INTERVAL_MS;
      if (forceRefresh) {
        const rules = await refreshSiteRulesFromNative();
        sendResponse({ ok: true, rules });
        return;
      }
      const existing =
        cachedSiteRules.length > 0 ? cachedSiteRules : await hydrateSiteRulesFromSession();
      if (isStale) {
        void refreshSiteRulesFromNative();
      }
      sendResponse({ ok: true, rules: existing });
    })();
    return true;
  }

  if (message?.action === 'get_tab_media') {
    const senderTabId = sender?.tab?.id;
    if (typeof senderTabId === 'number' && senderTabId >= 0) {
      void resolveTabMediaResponse(senderTabId).then(sendResponse);
    } else {
      chrome.tabs.query({ active: true, currentWindow: true }, (tabs) => {
        const activeId = tabs && tabs[0] ? tabs[0].id : -1;
        void resolveTabMediaResponse(activeId).then(sendResponse);
      });
    }
    return true;
  }

  if (message?.action === 'bypass_next_download') {
    const reqUrl = typeof message.url === 'string' ? message.url : '';
    const ok = bypassTracker.markBypass(reqUrl);
    sendResponse({ ok });
    return false;
  }

  if (message?.action === 'download_in_browser_bypass') {
    const reqUrl = typeof message.url === 'string' ? message.url.trim() : '';
    if (!reqUrl || (!reqUrl.startsWith('http://') && !reqUrl.startsWith('https://'))) {
      sendResponse({ ok: false, error: 'Unsupported URL scheme' });
      return false;
    }
    bypassTracker.markBypass(reqUrl);
    if (!chrome.downloads || typeof chrome.downloads.download !== 'function') {
      sendResponse({ ok: false, error: 'Browser downloads API unavailable' });
      return false;
    }
    try {
      chrome.downloads.download(
        { url: reqUrl, conflictAction: 'uniquify' },
        (downloadId) => {
          if (chrome.runtime.lastError) {
            sendResponse({ ok: false, error: chrome.runtime.lastError.message });
          } else {
            sendResponse({ ok: true, downloadId });
          }
        }
      );
    } catch (err) {
      sendResponse({ ok: false, error: String(err) });
    }
    return true;
  }

  if (message?.action === 'open_page_links') {
    const checkPage = message.page_url || sender?.tab?.url || '';
    if (checkSafetyUrls([checkPage, sender?.tab?.url]).blocked) {
      sendResponse({ ok: false, blocked: true, error: SAFETY_BLOCK_ERROR });
      return false;
    }
    if (Array.isArray(message.links)) {
      const pageUrl = message.page_url || sender?.tab?.url || '';
      const pageTitle = message.page_title || sender?.tab?.title || '';
      void sendPageLinksToNativeHost(pageUrl, pageTitle, message.links).then(sendResponse);
      return true;
    }

    const explicitTabId =
      typeof message.tab_id === 'number' && message.tab_id >= 0
        ? message.tab_id
        : typeof sender?.tab?.id === 'number' && sender.tab.id >= 0
          ? sender.tab.id
          : -1;
    if (explicitTabId >= 0) {
      void collectAndSendPageLinks(
        explicitTabId,
        message.page_url || sender?.tab?.url || '',
        message.page_title || sender?.tab?.title || ''
      ).then(sendResponse);
      return true;
    }

    chrome.tabs.query({ active: true, currentWindow: true }, (tabs) => {
      const tab = tabs && tabs[0] ? tabs[0] : null;
      if (!tab || typeof tab.id !== 'number') {
        sendResponse({ ok: false, error: 'No active tab available' });
        return;
      }
      void collectAndSendPageLinks(
        tab.id,
        message.page_url || tab.url || '',
        message.page_title || tab.title || ''
      ).then(sendResponse);
    });
    return true;
  }

  if (message?.action === 'probe_media') {
    const reqUrl = typeof message.url === 'string' ? message.url.trim() : '';
    if (!reqUrl || (!reqUrl.startsWith('http://') && !reqUrl.startsWith('https://'))) {
      sendResponse({ ok: false, error: 'Unsupported URL scheme' });
      return false;
    }
    const resolveContextTab = (cb) => {
      if (typeof sender?.tab?.id === 'number' && sender.tab.id >= 0) {
        cb(sender.tab);
      } else if (typeof message.tab_id === 'number' && message.tab_id >= 0) {
        cb({ id: message.tab_id, url: message.page_url || null });
      } else {
        chrome.tabs.query({ active: true, currentWindow: true }, (tabs) => {
          cb(tabs && tabs[0] ? tabs[0] : null);
        });
      }
    };
    resolveContextTab((ctxTab) => {
      const pageUrl = message.page_url || ctxTab?.url || null;
      const msgHeaders = message.headers || {};
      if (
        checkSafetyUrls([
          reqUrl,
          pageUrl,
          ctxTab?.url,
          sender?.tab?.url,
          msgHeaders.Referer,
          msgHeaders.referer,
        ]).blocked
      ) {
        sendResponse({ ok: false, blocked: true, error: SAFETY_BLOCK_ERROR });
        return;
      }
      void (async () => {
        let headers = Object.assign({}, message.headers || {});
        if (ctxTab && typeof ctxTab.id === 'number' && ctxTab.id >= 0) {
          const tabState = await readTabState(ctxTab.id);
          const match = (tabState.media || []).find((m) => m.url === reqUrl);
          if (match && match.headers) {
            headers = Object.assign({}, match.headers, headers);
          }
        }
        if (pageUrl && !headers.Referer && !headers.referer) {
          headers.Referer = pageUrl;
        }
        const cookies = await collectCookiesForUrls(reqUrl, pageUrl);
        const reply = await sendToNativeHost(
          {
            type: 'probe_media',
            url: reqUrl,
            page_url: pageUrl,
            headers,
            cookies,
          },
          PROBE_TIMEOUT_MS
        );
        sendResponse(reply);
      })();
    });
    return true;
  }

  if (message?.action === 'ping_wake') {
    void sendToNativeHost({ type: 'ping' }, WAKE_PING_TIMEOUT_MS).then(sendResponse);
    return true;
  }

  if (message?.action === 'fallback_save_in_hmdm_dir') {
    const dlUrl = typeof message.url === 'string' ? message.url : '';
    const rawName = String(message.filename || 'media.bin')
      .replace(/[<>:"/\\|?*\u0000-\u001F]+/g, '_')
      .replace(/^\.+/, '')
      .trim() || 'media.bin';
    if (!dlUrl || !chrome.downloads || !chrome.downloads.download) {
      sendResponse({ ok: false, error: 'downloads API unavailable' });
      return false;
    }
    try {
      chrome.downloads.download(
        {
          url: dlUrl,
          filename: `HMDM/${rawName}`,
          conflictAction: 'uniquify',
          saveAs: false,
        },
        (downloadId) => {
          if (chrome.runtime.lastError || !downloadId) {
            sendResponse({
              ok: false,
              error: chrome.runtime.lastError ? chrome.runtime.lastError.message : 'failed',
            });
          } else {
            sendResponse({ ok: true, downloadId, filename: `HMDM/${rawName}` });
          }
        }
      );
      return true;
    } catch (err) {
      sendResponse({ ok: false, error: String(err) });
      return false;
    }
  }

  if (message?.action === 'save_blob_chunk') {
    const blobPageUrl = message.page_url || sender?.tab?.url || null;
    if (checkSafetyUrls([blobPageUrl, sender?.tab?.url]).blocked) {
      sendResponse({ ok: false, blocked: true, error: SAFETY_BLOCK_ERROR });
      return false;
    }
    const payload = {
      type: 'save_blob_chunk',
      transfer_id: String(message.transfer_id || ''),
      seq: typeof message.seq === 'number' ? message.seq : 0,
      is_last: Boolean(message.is_last),
      data_base64: String(message.data_base64 || ''),
      filename: message.filename || null,
      mime_type: message.mime_type || null,
      page_url: message.page_url || sender?.tab?.url || null,
      title: message.title || sender?.tab?.title || null,
      category_hint: message.category_hint || null,
    };
    void sendToNativeHost(payload, 30000).then(sendResponse);
    return true;
  }

  if (message?.action === 'download_media') {
    const reqUrl = typeof message.url === 'string' ? message.url : '';
    const senderTab = sender?.tab;
    const pageUrl = message.page_url || senderTab?.url || null;
    const title = message.title || senderTab?.title || null;
    const msgHeaders = message.headers || {};
    if (
      checkSafetyUrls([
        reqUrl,
        message.audio_url,
        pageUrl,
        senderTab?.url,
        msgHeaders.Referer,
        msgHeaders.referer,
      ]).blocked
    ) {
      sendResponse({ ok: false, blocked: true, error: SAFETY_BLOCK_ERROR });
      return false;
    }

    const runEnqueue = (tabIdForState) => {
      void (async () => {
        let headers = Object.assign({}, message.headers || {});
        let subtitles = Array.isArray(message.subtitles) ? message.subtitles.slice() : [];
        let pairedAudioUrl = typeof message.audio_url === 'string' && message.audio_url ? message.audio_url : null;

        if (typeof tabIdForState === 'number' && tabIdForState >= 0) {
          const tabState = await readTabState(tabIdForState);
          const match = (tabState.media || []).find((m) => m.url === reqUrl);
          if (match) {
            if (match.headers) {
              headers = Object.assign({}, match.headers, headers);
            }
            if (!pairedAudioUrl && match.audioUrl) {
              pairedAudioUrl = match.audioUrl;
            }
          }
          if (subtitles.length === 0 && Array.isArray(tabState.subtitles)) {
            subtitles = tabState.subtitles.slice(0, 10);
          }
        }

        if (pageUrl && !headers.Referer && !headers.referer) {
          headers.Referer = pageUrl;
        }

        const cookies = await collectCookiesForUrls(reqUrl, pageUrl);
        const reply = await sendToNativeHost({
          type: 'enqueue_download',
          url: reqUrl,
          audio_url: pairedAudioUrl,
          page_url: pageUrl,
          title,
          filename: message.filename || null,
          source_kind: message.source_kind || null,
          format_preset: message.format_preset || null,
          format_selector: message.format_selector || null,
          headers,
          cookies,
          subtitles,
          one_click: typeof message.one_click === 'boolean' ? message.one_click : null,
        });
        sendResponse(reply);
      })();
    };

    if (typeof senderTab?.id === 'number' && senderTab.id >= 0) {
      runEnqueue(senderTab.id);
    } else if (typeof message.tab_id === 'number' && message.tab_id >= 0) {
      runEnqueue(message.tab_id);
    } else {
      chrome.tabs.query({ active: true, currentWindow: true }, (tabs) => {
        const activeId = tabs && tabs[0] ? tabs[0].id : -1;
        runEnqueue(activeId);
      });
    }
    return true;
  }

  return false;
});
