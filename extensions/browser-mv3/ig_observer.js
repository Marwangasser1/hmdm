(function () {
  if (window.__hmdmIgObserverLoaded) return;
  window.__hmdmIgObserverLoaded = true;

  const MAX_CACHE_ENTRIES = 120;
  const cache = new Map();

  function rememberItem(node) {
    if (!node || typeof node !== 'object') return;
    const code = typeof node.code === 'string' ? node.code : null;
    const pk = node.pk !== undefined && node.pk !== null ? String(node.pk) : null;
    const id = typeof node.id === 'string' ? node.id : null;

    const entry = {
      code,
      pk,
      id,
      videoUrl: null,
      imageUrl: null,
      carousel: [],
      updatedAt: Date.now(),
    };

    if (Array.isArray(node.video_versions) && node.video_versions.length > 0) {
      const sorted = node.video_versions
        .filter((v) => v && typeof v.url === 'string' && v.url.startsWith('http'))
        .slice()
        .sort((a, b) => (Number(b.width || 0) * Number(b.height || 0)) - (Number(a.width || 0) * Number(a.height || 0)));
      if (sorted[0]) entry.videoUrl = sorted[0].url;
    }

    if (node.image_versions2 && Array.isArray(node.image_versions2.candidates) && node.image_versions2.candidates.length > 0) {
      const imgs = node.image_versions2.candidates
        .filter((c) => c && typeof c.url === 'string' && c.url.startsWith('http'))
        .slice()
        .sort((a, b) => (Number(b.width || 0) * Number(b.height || 0)) - (Number(a.width || 0) * Number(a.height || 0)));
      if (imgs[0]) entry.imageUrl = imgs[0].url;
    }

    if (Array.isArray(node.carousel_media) && node.carousel_media.length > 0) {
      entry.carousel = node.carousel_media.map((slide) => {
        let vUrl = null;
        let iUrl = null;
        if (slide && Array.isArray(slide.video_versions) && slide.video_versions.length > 0) {
          const vs = slide.video_versions
            .filter((v) => v && typeof v.url === 'string' && v.url.startsWith('http'))
            .slice()
            .sort((a, b) => (Number(b.width || 0) * Number(b.height || 0)) - (Number(a.width || 0) * Number(a.height || 0)));
          if (vs[0]) vUrl = vs[0].url;
        }
        if (slide && slide.image_versions2 && Array.isArray(slide.image_versions2.candidates)) {
          const cs = slide.image_versions2.candidates
            .filter((c) => c && typeof c.url === 'string' && c.url.startsWith('http'))
            .slice()
            .sort((a, b) => (Number(b.width || 0) * Number(b.height || 0)) - (Number(a.width || 0) * Number(a.height || 0)));
          if (cs[0]) iUrl = cs[0].url;
        }
        return {
          id: slide && slide.id ? String(slide.id) : null,
          videoUrl: vUrl,
          imageUrl: iUrl,
        };
      });
    }

    if (!entry.videoUrl && !entry.imageUrl && entry.carousel.length === 0) return;

    const keys = [];
    if (code) keys.push(`code:${code}`);
    if (pk) keys.push(`pk:${pk}`);
    if (id) keys.push(`id:${id}`);
    for (const k of keys) {
      cache.set(k, entry);
      if (cache.size > MAX_CACHE_ENTRIES) {
        const oldest = cache.keys().next().value;
        if (oldest !== undefined) cache.delete(oldest);
      }
    }
  }

  function scanJsonTree(obj, depth) {
    if (!obj || depth > 14) return;
    if (Array.isArray(obj)) {
      for (let i = 0; i < obj.length && i < 200; i += 1) {
        scanJsonTree(obj[i], depth + 1);
      }
      return;
    }
    if (typeof obj !== 'object') return;
    if (
      (obj.code || obj.pk || obj.id) &&
      (Array.isArray(obj.video_versions) || Array.isArray(obj.carousel_media) || obj.image_versions2)
    ) {
      rememberItem(obj);
    }
    const keys = Object.keys(obj);
    for (let i = 0; i < keys.length && i < 80; i += 1) {
      const k = keys[i];
      if (k === 'user' || k === 'owner' || k === 'comments') continue;
      scanJsonTree(obj[k], depth + 1);
    }
  }

  function isRelevantUrl(url) {
    const s = String(url || '');
    return s.includes('/graphql') || s.includes('/api/v1/');
  }

  // Passive read-only response tee for Instagram's own fetch calls (never modifies requests or reads cookies).
  const origFetch = window.fetch;
  if (typeof origFetch === 'function') {
    window.fetch = function (...args) {
      const p = origFetch.apply(this, args);
      try {
        const reqUrl = typeof args[0] === 'string' ? args[0] : (args[0] && args[0].url) || '';
        if (isRelevantUrl(reqUrl)) {
          p.then((resp) => {
            if (!resp || !resp.ok) return;
            const ct = String((resp.headers && resp.headers.get('content-type')) || '');
            if (!ct.includes('json')) return;
            resp.clone().json().then((json) => scanJsonTree(json, 0)).catch(() => {});
          }).catch(() => {});
        }
      } catch (_) {}
      return p;
    };
  }

  // Passive read-only XHR listener.
  const origOpen = XMLHttpRequest.prototype.open;
  XMLHttpRequest.prototype.open = function (method, url, ...rest) {
    try {
      this.__hmdmTrackIg = isRelevantUrl(url);
      if (this.__hmdmTrackIg && !this.__hmdmBoundIg) {
        this.__hmdmBoundIg = true;
        this.addEventListener('load', () => {
          try {
            const ct = String(this.getResponseHeader('content-type') || '');
            if (!ct.includes('json')) return;
            if (this.responseType === '' || this.responseType === 'text') {
              scanJsonTree(JSON.parse(this.responseText), 0);
            } else if (this.responseType === 'json' && this.response) {
              scanJsonTree(this.response, 0);
            }
          } catch (_) {}
        });
      }
    } catch (_) {}
    return origOpen.call(this, method, url, ...rest);
  };

  window.addEventListener('message', (ev) => {
    if (ev.source !== window || !ev.data || ev.data.type !== 'hmdm_ig_lookup') return;
    const reqId = ev.data.reqId;
    const keys = [];
    if (ev.data.code) keys.push(`code:${ev.data.code}`);
    if (ev.data.storyId) {
      keys.push(`pk:${ev.data.storyId}`);
      keys.push(`id:${ev.data.storyId}`);
    }
    let found = null;
    for (const k of keys) {
      if (cache.has(k)) {
        found = cache.get(k);
        break;
      }
    }
    window.postMessage({ type: 'hmdm_ig_lookup_result', reqId, item: found || null }, '*');
  });
})();
