importScripts('media_rules.js');

const HOST_NAME = 'com.hmdm.host';
const MAX_RECONNECT_MS = 16000;
const REQUEST_TIMEOUT_MS = 12000;
const MAX_MEDIA_PER_TAB = 25;
const STORAGE_INTERCEPT_KEY = 'hmdmInterceptDownloads';
const CONTEXT_MENU_ID = 'hmdm-download-target';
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
const pendingCallbacks = [];
const requestHeadersCache = new Map();
const tabMutationQueues = new Map();
const inspectedManifestUrls = new Set();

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
      const pending = pendingCallbacks.shift();
      if (pending) {
        clearTimeout(pending.timer);
        pending.resolve({ ok: true, response: msg });
      }
    });

    nextPort.onDisconnect.addListener(() => {
      const errMsg = chrome.runtime.lastError
        ? chrome.runtime.lastError.message
        : 'Native host disconnected';
      port = null;
      updateSessionStatus('disconnected', errMsg);
      while (pendingCallbacks.length > 0) {
        const pending = pendingCallbacks.shift();
        if (pending) {
          clearTimeout(pending.timer);
          pending.resolve({ ok: false, error: errMsg });
        }
      }
      scheduleReconnect();
    });

    port = nextPort;
    updateSessionStatus('connecting', 'Port opened');
    return port;
  } catch (err) {
    updateSessionStatus('error', String(err));
    return null;
  }
}

function sendToNativeHost(payload) {
  return new Promise((resolve) => {
    const activePort = ensurePort();
    if (!activePort) {
      resolve({ ok: false, error: 'Failed to open Native Messaging port' });
      return;
    }
    const entry = { resolve, timer: null };
    entry.timer = setTimeout(() => {
      const idx = pendingCallbacks.indexOf(entry);
      if (idx !== -1) pendingCallbacks.splice(idx, 1);
      resolve({ ok: false, error: 'Native host timed out' });
    }, REQUEST_TIMEOUT_MS);
    pendingCallbacks.push(entry);
    try {
      activePort.postMessage(payload);
    } catch (err) {
      clearTimeout(entry.timer);
      const idx = pendingCallbacks.indexOf(entry);
      if (idx !== -1) pendingCallbacks.splice(idx, 1);
      port = null;
      resolve({ ok: false, error: String(err) });
    }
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

  if (classification.kind === 'subtitle') {
    const langMatch = url.match(/[._-](ar|en|ara|eng)\.(?:vtt|srt|ass)/i);
    void queueTabUpdate(tabId, (state) => {
      const subs = Array.isArray(state.subtitles) ? state.subtitles.slice() : [];
      if (!subs.some((s) => s.url === url)) {
        subs.push({
          url,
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
    const nextMedia = globalThis.HmdmMediaRules.upsertTabMedia(
      state.media,
      {
        url,
        kind: classification.kind,
        headers: headers || {},
        initiatorUrl: initiatorUrl || null,
        frameId: typeof frameId === 'number' ? frameId : 0,
      },
      MAX_MEDIA_PER_TAB
    );
    return {
      pageUrl: state.pageUrl,
      media: nextMedia,
      subtitles: state.subtitles || [],
    };
  });

  if (classification.isManifest) {
    void inspectManifestAndAnnotate(tabId, url, classification.kind);
  }
}

chrome.webRequest.onBeforeSendHeaders.addListener(
  (details) => {
    if (details.tabId < 0) return;
    const headers = normalizeHeaders(details.requestHeaders);
    requestHeadersCache.set(details.requestId, headers);
    if (requestHeadersCache.size > 500) {
      const firstKey = requestHeadersCache.keys().next().value;
      if (firstKey !== undefined) requestHeadersCache.delete(firstKey);
    }

    const cls = globalThis.HmdmMediaRules.classifyMediaUrl(details.url, '');
    if (cls) {
      recordDetectedMedia(
        details.tabId,
        details.url,
        cls,
        headers,
        details.initiator || details.documentUrl || null,
        details.frameId
      );
    }
  },
  { urls: ['http://*/*', 'https://*/*'] },
  ['requestHeaders', 'extraHeaders']
);

chrome.webRequest.onHeadersReceived.addListener(
  (details) => {
    if (details.tabId < 0) {
      requestHeadersCache.delete(details.requestId);
      return;
    }
    const headers = requestHeadersCache.get(details.requestId) || {};
    requestHeadersCache.delete(details.requestId);

    const contentType = extractContentType(details.responseHeaders);
    const cls = globalThis.HmdmMediaRules.classifyMediaUrl(details.url, contentType);
    if (cls) {
      recordDetectedMedia(
        details.tabId,
        details.url,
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
  const candidates = [];
  if (targetUrl && targetUrl.startsWith('http')) candidates.push(targetUrl);
  if (pageUrl && pageUrl.startsWith('http') && pageUrl !== targetUrl) {
    candidates.push(pageUrl);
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
          contexts: ['link', 'video', 'audio'],
        },
        () => {
          void chrome.runtime.lastError;
        }
      );
    });
  } catch (_) {}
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
    const isSwTarget = Boolean(rules && rules.isEncryptedSwMediaUrl(targetUrl));
    const isEncryptedHostFallback = Boolean(
      !rawCandidate && pageHost && rules && rules.isEncryptedWebAppHost(pageHost)
    );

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

    void (async () => {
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
      void sendToNativeHost({
        type: 'hello',
        source: 'browser-mv3',
        tab_url: activeUrl,
      }).then(sendResponse);
    });
    return true;
  }

  if (message?.action === 'ping') {
    void sendToNativeHost({ type: 'ping' }).then(sendResponse);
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

  if (message?.action === 'download_media') {
    const reqUrl = typeof message.url === 'string' ? message.url : '';
    const senderTab = sender?.tab;
    const pageUrl = message.page_url || senderTab?.url || null;
    const title = message.title || senderTab?.title || null;

    void (async () => {
      let headers = Object.assign({}, message.headers || {});
      let subtitles = Array.isArray(message.subtitles) ? message.subtitles.slice() : [];

      if (typeof senderTab?.id === 'number' && senderTab.id >= 0) {
        const tabState = await readTabState(senderTab.id);
        const match = (tabState.media || []).find((m) => m.url === reqUrl);
        if (match && match.headers) {
          headers = Object.assign({}, match.headers, headers);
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
        page_url: pageUrl,
        title,
        filename: message.filename || null,
        source_kind: message.source_kind || null,
        format_preset: message.format_preset || null,
        headers,
        cookies,
        subtitles,
        one_click: typeof message.one_click === 'boolean' ? message.one_click : null,
      });
      sendResponse(reply);
    })();
    return true;
  }

  return false;
});
