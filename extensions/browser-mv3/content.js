(function () {
  if (window.__hmdmContentInjected) return;
  window.__hmdmContentInjected = true;

  const MIN_VIDEO_WIDTH = 220;
  const MIN_VIDEO_HEIGHT = 130;
  const LANG_KEY = 'hmdmUiLang';
  const THEME_KEY = 'hmdmUiTheme';
  const HIDDEN_SITES_KEY = 'hmdmHiddenSites';
  const AUTO_HIDE_KEY = 'hmdmAutoHidePlaying';

  const STRINGS = {
    en: {
      download: 'Download with HMDM',
      sending: 'Sending...',
      queued: 'Started in HMDM ✓',
      savedLocal: 'Saved video ✓',
      encryptedFallback: 'Play video fully and retry',
      drmBlocked: 'DRM Protected (Cannot Download)',
      failed: 'Open HMDM desktop app first',
      helpTitle: 'Quick capture bar for HMDM',
      helpDesc: 'Download this video at maximum multi-connection speed or pick its quality in HMDM.',
      hideOnSite: 'Hide on this site',
      autoHidePlaying: 'Auto-hide while playing',
      openApp: 'Open HMDM App',
      helpTip: 'Options & help',
      closeTip: 'Hide for this video',
    },
    ar: {
      download: 'تحميل عبر HMDM',
      sending: 'جاري الإرسال...',
      queued: 'بدأ التحميل ✓',
      savedLocal: 'تم حفظ الفيديو ✓',
      encryptedFallback: 'شغّل الفيديو بالكامل وحاول تاني',
      drmBlocked: 'محمي DRM (غير مدعوم)',
      failed: 'شغّل برنامج HMDM أولاً',
      helpTitle: 'شريط الالتقاط السريع — HMDM',
      helpDesc: 'حمّل الفيديو بأقصى سرعة عبر تعدد الاتصالات أو اختر الجودة المناسبة من البرنامج.',
      hideOnSite: 'إخفاء في هذا الموقع',
      autoHidePlaying: 'إخفاء تلقائي أثناء المشاهدة',
      openApp: 'فتح برنامج HMDM',
      helpTip: 'مساعدة وخيارات',
      closeTip: 'إخفاء لهذا الفيديو',
    },
  };

  let uiLang = 'en';
  let uiTheme = 'auto';
  let hiddenSites = [];
  let autoHidePlaying = true;

  let hostEl = null;
  let shadowRootRef = null;
  let pillWrap = null;
  let capsuleEl = null;
  let pillBtn = null;
  let helpBtn = null;
  let closeBtn = null;
  let helpPanel = null;
  let helpTitleEl = null;
  let helpDescEl = null;
  let hideSiteBtn = null;
  let autoHideLabelEl = null;
  let autoHideCheckbox = null;
  let openAppBtn = null;

  let activeVideo = null;
  let hideTimeout = null;
  let playHideTimeout = null;
  let resetStatusTimeout = null;
  let busy = false;
  let helpOpen = false;
  let pointerInsidePill = false;
  let repositionRaf = null;
  let pointerRaf = null;
  let lastPointer = { x: -1, y: -1 };
  let lastPageHref = location.href;
  let dismissedForKey = null;
  let downloadedForKey = null;

  function normalizedHost(host) {
    return String(host || '').trim().toLowerCase().replace(/\.+$/, '');
  }

  function isCurrentSiteHidden() {
    const target = normalizedHost(location.hostname);
    if (!target || !Array.isArray(hiddenSites)) return false;
    for (let i = 0; i < hiddenSites.length; i++) {
      const entry = normalizedHost(hiddenSites[i]);
      if (!entry) continue;
      if (target === entry || target.endsWith('.' + entry)) return true;
    }
    return false;
  }

  function videoIdentityKey(video) {
    const src = video && video.currentSrc ? video.currentSrc : '';
    return `${location.href}|${src}`;
  }

  function syncSpaNavigation() {
    if (location.href !== lastPageHref) {
      lastPageHref = location.href;
      dismissedForKey = null;
      downloadedForKey = null;
      helpOpen = false;
      if (helpPanel) helpPanel.style.display = 'none';
      hidePopoverSafe();
    }
  }

  function resolveThemePalette() {
    let dark = uiTheme === 'graphite';
    if (uiTheme === 'auto' && window.matchMedia) {
      dark = window.matchMedia('(prefers-color-scheme: dark)').matches;
    }
    return dark
      ? {
          bg: 'rgba(37, 37, 38, 0.96)',
          bgSubtle: '#2d2d30',
          hover: '#3a3a3e',
          border: '#45454a',
          divider: '#3c3c40',
          text: '#ececef',
          muted: '#a4a4ac',
          accent: '#3b9eff',
          done: '#3fb950',
          danger: '#f87171',
        }
      : {
          bg: 'rgba(255, 255, 255, 0.96)',
          bgSubtle: '#f4f1ea',
          hover: '#eae4d8',
          border: '#d6d0c4',
          divider: '#e5e0d5',
          text: '#18181b',
          muted: '#52525b',
          accent: '#1d4ed8',
          done: '#15803d',
          danger: '#dc2626',
        };
  }

  function applyPillThemeAndText() {
    if (!pillWrap || !capsuleEl || !pillBtn || !helpBtn || !closeBtn) return;
    const p = resolveThemePalette();
    const dict = STRINGS[uiLang] || STRINGS.en;
    pillWrap.dir = uiLang === 'ar' ? 'rtl' : 'ltr';

    capsuleEl.style.background = p.bg;
    capsuleEl.style.borderColor = p.border;
    capsuleEl.style.color = p.text;

    pillBtn.style.color = p.text;
    helpBtn.style.color = p.muted;
    helpBtn.style.borderInlineStartColor = p.divider;
    helpBtn.title = dict.helpTip;
    helpBtn.setAttribute('aria-label', dict.helpTip);

    closeBtn.style.color = p.muted;
    closeBtn.style.borderInlineStartColor = p.divider;
    closeBtn.title = dict.closeTip;
    closeBtn.setAttribute('aria-label', dict.closeTip);

    const dot = pillBtn.querySelector('[data-hmdm-dot]');
    if (dot && !busy) dot.style.background = p.accent;
    const label = pillBtn.querySelector('[data-hmdm-label]');
    if (label && !busy) label.textContent = dict.download;

    if (helpPanel) {
      helpPanel.style.background = p.bg;
      helpPanel.style.borderColor = p.border;
      helpPanel.style.color = p.text;
    }
    if (helpTitleEl) helpTitleEl.textContent = dict.helpTitle;
    if (helpDescEl) {
      helpDescEl.textContent = dict.helpDesc;
      helpDescEl.style.color = p.muted;
    }
    if (hideSiteBtn) {
      hideSiteBtn.textContent = dict.hideOnSite;
      hideSiteBtn.style.background = p.bgSubtle;
      hideSiteBtn.style.borderColor = p.border;
      hideSiteBtn.style.color = p.text;
    }
    if (autoHideLabelEl) {
      autoHideLabelEl.textContent = dict.autoHidePlaying;
      autoHideLabelEl.style.color = p.text;
    }
    if (autoHideCheckbox) {
      autoHideCheckbox.checked = autoHidePlaying;
      autoHideCheckbox.style.accentColor = p.accent;
    }
    if (openAppBtn) {
      openAppBtn.textContent = dict.openApp;
      openAppBtn.style.background = p.accent;
      openAppBtn.style.color = '#ffffff';
    }
  }

  function clearHideTimers() {
    if (hideTimeout) {
      clearTimeout(hideTimeout);
      hideTimeout = null;
    }
    if (playHideTimeout) {
      clearTimeout(playHideTimeout);
      playHideTimeout = null;
    }
  }

  function scheduleInactivityAutoHide(delayMs) {
    if (playHideTimeout) clearTimeout(playHideTimeout);
    if (!autoHidePlaying || helpOpen || pointerInsidePill || busy) return;
    playHideTimeout = setTimeout(() => {
      playHideTimeout = null;
      if (!helpOpen && !pointerInsidePill && !busy && activeVideo && !activeVideo.paused) {
        hidePopoverSafe();
      }
    }, delayMs);
  }

  function ensureOverlay() {
    if (hostEl && document.contains(hostEl)) return;

    hostEl = document.createElement('div');
    hostEl.setAttribute('data-hmdm-host', '1');
    hostEl.style.all = 'initial';
    shadowRootRef = hostEl.attachShadow({ mode: 'closed' });

    pillWrap = document.createElement('div');
    pillWrap.setAttribute('popover', 'manual');
    pillWrap.style.cssText = [
      'margin: 0',
      'padding: 0',
      'border: 0',
      'background: transparent',
      'position: fixed',
      'z-index: 2147483647',
      'overflow: visible',
      'inset: auto',
      'display: none',
      'font-family: "Segoe UI", Tahoma, Arial, sans-serif',
    ].join(';');

    capsuleEl = document.createElement('div');
    capsuleEl.style.cssText = [
      'display: inline-flex',
      'align-items: stretch',
      'border: 1px solid #d6d0c4',
      'border-radius: 7px',
      'overflow: hidden',
      'box-shadow: 0 6px 18px rgba(0, 0, 0, 0.28)',
      'backdrop-filter: blur(8px)',
    ].join(';');

    pillBtn = document.createElement('button');
    pillBtn.type = 'button';
    pillBtn.style.cssText = [
      'display: inline-flex',
      'align-items: center',
      'gap: 7px',
      'padding: 6px 11px',
      'border: 0',
      'background: transparent',
      'font-family: inherit',
      'font-size: 12px',
      'font-weight: 600',
      'line-height: 1.2',
      'cursor: pointer',
      'white-space: nowrap',
    ].join(';');

    const dot = document.createElement('span');
    dot.setAttribute('data-hmdm-dot', '1');
    dot.style.cssText = 'width: 8px; height: 8px; border-radius: 50%; flex-shrink: 0;';

    const label = document.createElement('span');
    label.setAttribute('data-hmdm-label', '1');

    pillBtn.appendChild(dot);
    pillBtn.appendChild(label);

    const iconBtnCss = [
      'display: inline-flex',
      'align-items: center',
      'justify-content: center',
      'width: 26px',
      'padding: 0',
      'border: 0',
      'border-inline-start: 1px solid #e5e0d5',
      'background: transparent',
      'font-family: inherit',
      'font-size: 12px',
      'font-weight: 700',
      'cursor: pointer',
      'line-height: 1',
    ].join(';');

    helpBtn = document.createElement('button');
    helpBtn.type = 'button';
    helpBtn.textContent = '?';
    helpBtn.style.cssText = iconBtnCss;

    closeBtn = document.createElement('button');
    closeBtn.type = 'button';
    closeBtn.textContent = '×';
    closeBtn.style.cssText = iconBtnCss + '; font-size: 15px;';

    capsuleEl.appendChild(pillBtn);
    capsuleEl.appendChild(helpBtn);
    capsuleEl.appendChild(closeBtn);
    pillWrap.appendChild(capsuleEl);

    helpPanel = document.createElement('div');
    helpPanel.style.cssText = [
      'display: none',
      'margin-top: 6px',
      'width: 245px',
      'padding: 10px',
      'border: 1px solid #d6d0c4',
      'border-radius: 7px',
      'box-shadow: 0 10px 26px rgba(0, 0, 0, 0.32)',
      'font-size: 11px',
      'line-height: 1.45',
    ].join(';');

    helpTitleEl = document.createElement('div');
    helpTitleEl.style.cssText = 'font-weight: 700; font-size: 12px; margin-bottom: 4px;';

    helpDescEl = document.createElement('div');
    helpDescEl.style.cssText = 'margin-bottom: 8px;';

    const autoHideRow = document.createElement('label');
    autoHideRow.style.cssText =
      'display: flex; align-items: center; gap: 6px; margin-bottom: 8px; cursor: pointer; font-weight: 600;';
    autoHideCheckbox = document.createElement('input');
    autoHideCheckbox.type = 'checkbox';
    autoHideCheckbox.checked = autoHidePlaying;
    autoHideLabelEl = document.createElement('span');
    autoHideRow.appendChild(autoHideCheckbox);
    autoHideRow.appendChild(autoHideLabelEl);

    const actionsRow = document.createElement('div');
    actionsRow.style.cssText = 'display: flex; flex-direction: column; gap: 5px;';

    hideSiteBtn = document.createElement('button');
    hideSiteBtn.type = 'button';
    hideSiteBtn.style.cssText =
      'width: 100%; padding: 5px 8px; border: 1px solid #d6d0c4; border-radius: 5px; font-family: inherit; font-size: 11px; font-weight: 600; cursor: pointer;';

    openAppBtn = document.createElement('button');
    openAppBtn.type = 'button';
    openAppBtn.style.cssText =
      'width: 100%; padding: 5px 8px; border: 0; border-radius: 5px; font-family: inherit; font-size: 11px; font-weight: 600; cursor: pointer;';

    actionsRow.appendChild(hideSiteBtn);
    actionsRow.appendChild(openAppBtn);
    helpPanel.appendChild(helpTitleEl);
    helpPanel.appendChild(helpDescEl);
    helpPanel.appendChild(autoHideRow);
    helpPanel.appendChild(actionsRow);
    pillWrap.appendChild(helpPanel);

    shadowRootRef.appendChild(pillWrap);

    pillWrap.addEventListener('mouseenter', () => {
      pointerInsidePill = true;
      clearHideTimers();
    });
    pillWrap.addEventListener('mouseleave', () => {
      pointerInsidePill = false;
      if (!helpOpen && activeVideo) {
        if (!activeVideo.paused) scheduleInactivityAutoHide(1800);
      }
    });

    pillBtn.addEventListener('click', (e) => {
      e.preventDefault();
      e.stopPropagation();
      helpOpen = false;
      if (helpPanel) helpPanel.style.display = 'none';
      void handleTriggerDownload();
    });

    helpBtn.addEventListener('click', (e) => {
      e.preventDefault();
      e.stopPropagation();
      helpOpen = !helpOpen;
      if (helpPanel) {
        helpPanel.style.display = helpOpen ? 'block' : 'none';
      }
      if (helpOpen) {
        clearHideTimers();
      } else {
        scheduleInactivityAutoHide(2200);
      }
    });

    closeBtn.addEventListener('click', (e) => {
      e.preventDefault();
      e.stopPropagation();
      if (activeVideo) {
        dismissedForKey = videoIdentityKey(activeVideo);
      } else {
        dismissedForKey = location.href;
      }
      helpOpen = false;
      if (helpPanel) helpPanel.style.display = 'none';
      hidePopoverSafe();
    });

    autoHideCheckbox.addEventListener('change', () => {
      autoHidePlaying = Boolean(autoHideCheckbox.checked);
      if (chrome.storage && chrome.storage.local) {
        chrome.storage.local.set({ [AUTO_HIDE_KEY]: autoHidePlaying }).catch(() => {});
      }
    });

    hideSiteBtn.addEventListener('click', (e) => {
      e.preventDefault();
      e.stopPropagation();
      const host = normalizedHost(location.hostname);
      if (host) {
        const next = Array.isArray(hiddenSites) ? hiddenSites.slice() : [];
        if (!next.includes(host)) next.push(host);
        hiddenSites = next;
        if (chrome.storage && chrome.storage.local) {
          chrome.storage.local.set({ [HIDDEN_SITES_KEY]: next }).catch(() => {});
        }
      }
      helpOpen = false;
      if (helpPanel) helpPanel.style.display = 'none';
      hidePopoverSafe();
    });

    openAppBtn.addEventListener('click', (e) => {
      e.preventDefault();
      e.stopPropagation();
      try {
        chrome.runtime.sendMessage({ action: 'open_app' }, () => {
          void chrome.runtime.lastError;
        });
      } catch (_) {}
      helpOpen = false;
      if (helpPanel) helpPanel.style.display = 'none';
    });

    const mountRoot = document.fullscreenElement || document.documentElement || document.body;
    if (mountRoot) {
      mountRoot.appendChild(hostEl);
    }
    applyPillThemeAndText();
  }

  function showPopoverSafe() {
    if (!pillWrap || isCurrentSiteHidden()) return;
    pillWrap.style.display = 'block';
    if (typeof pillWrap.showPopover === 'function') {
      try {
        if (!pillWrap.matches(':popover-open')) {
          pillWrap.showPopover();
        }
      } catch (_) {}
    }
  }

  function hidePopoverSafe() {
    if (!pillWrap) return;
    helpOpen = false;
    if (helpPanel) helpPanel.style.display = 'none';
    if (typeof pillWrap.hidePopover === 'function') {
      try {
        if (pillWrap.matches(':popover-open')) {
          pillWrap.hidePopover();
        }
      } catch (_) {}
    }
    pillWrap.style.display = 'none';
  }

  function isVideoEligible(video) {
    if (!video || !video.isConnected) return false;
    const rect = video.getBoundingClientRect();
    return (
      rect.width >= MIN_VIDEO_WIDTH &&
      rect.height >= MIN_VIDEO_HEIGHT &&
      rect.bottom > 0 &&
      rect.right > 0 &&
      rect.top < window.innerHeight &&
      rect.left < window.innerWidth
    );
  }

  function positionForVideo(video) {
    syncSpaNavigation();
    if (isCurrentSiteHidden() || !isVideoEligible(video)) {
      hidePopoverSafe();
      return;
    }
    const key = videoIdentityKey(video);
    if (dismissedForKey === key) {
      hidePopoverSafe();
      return;
    }

    ensureOverlay();
    const mountTarget = document.fullscreenElement || document.documentElement || document.body;
    if (mountTarget && hostEl && hostEl.parentElement !== mountTarget) {
      mountTarget.appendChild(hostEl);
    }

    const rect = video.getBoundingClientRect();
    const barWidth = capsuleEl ? Math.max(capsuleEl.offsetWidth || 210, 200) : 210;
    const top = Math.max(8, Math.min(window.innerHeight - 44, rect.top + 10));
    const left = Math.max(8, Math.min(window.innerWidth - barWidth - 10, rect.right - barWidth - 10));
    pillWrap.style.top = `${Math.round(top)}px`;
    pillWrap.style.left = `${Math.round(left)}px`;
    showPopoverSafe();
  }

  function setStatusMessage(text, tone) {
    if (!pillBtn) return;
    const p = resolveThemePalette();
    const label = pillBtn.querySelector('[data-hmdm-label]');
    const dot = pillBtn.querySelector('[data-hmdm-dot]');
    if (label) label.textContent = text;
    if (dot) {
      dot.style.background =
        tone === 'done' ? p.done : tone === 'error' ? p.danger : p.accent;
    }
  }

  const MAX_IN_TAB_BLOB_BYTES = 512 * 1024 * 1024;

  function resolveVideoSourceUrl(video) {
    if (!video) return '';
    if (video.currentSrc) return video.currentSrc;
    if (video.src) return video.src;
    const sourceEl = video.querySelector ? video.querySelector('source[src]') : null;
    return sourceEl && sourceEl.src ? sourceEl.src : '';
  }

  function parseContentRange(raw) {
    const match = String(raw || '').match(/^bytes\s+(\d+)-(\d+)\/(\d+|\*)$/i);
    if (!match) return null;
    const start = Number(match[1]);
    const end = Number(match[2]);
    const total = match[3] === '*' ? null : Number(match[3]);
    if (!Number.isFinite(start) || !Number.isFinite(end) || end < start) return null;
    if (total !== null && !Number.isFinite(total)) return null;
    return { start, end, total };
  }

  function triggerBlobDownload(blob, filename) {
    const saveUrl = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = saveUrl;
    link.download = filename;
    link.style.display = 'none';
    const parent = document.body || document.documentElement;
    if (parent) parent.appendChild(link);
    link.click();
    if (link.parentNode) link.parentNode.removeChild(link);
    setTimeout(() => URL.revokeObjectURL(saveUrl), 60000);
  }

  function triggerDirectAnchorDownload(url, filename) {
    const link = document.createElement('a');
    link.href = url;
    link.download = filename;
    link.rel = 'noopener';
    link.style.display = 'none';
    const parent = document.body || document.documentElement;
    if (parent) parent.appendChild(link);
    link.click();
    if (link.parentNode) link.parentNode.removeChild(link);
  }

  function makeLocalFilename(mimeType) {
    const rules = globalThis.HmdmMediaRules;
    if (rules && typeof rules.buildLocalVideoFilename === 'function') {
      return rules.buildLocalVideoFilename(document.title || '', location.hostname || '', mimeType, new Date());
    }
    return `video_${Date.now()}.mp4`;
  }

  async function tryInTabDirectSave(url) {
    if (!url || typeof url !== 'string') return { ok: false };
    try {
      const resp = await fetch(url, { credentials: 'include' });
      if (!resp.ok) return { ok: false };

      const contentType = (resp.headers.get('content-type') || '').toLowerCase();
      if (contentType.startsWith('text/html')) return { ok: false };

      let finalBlob = null;
      if (resp.status === 206) {
        const firstCr = parseContentRange(resp.headers.get('content-range'));
        if (!firstCr || (firstCr.total !== null && firstCr.total > MAX_IN_TAB_BLOB_BYTES)) {
          return { ok: false };
        }
        const firstBuf = await resp.arrayBuffer();
        const parts = [firstBuf];
        let nextOffset = firstCr.end + 1;
        const total = firstCr.total;
        let iterations = 0;

        while (total !== null && nextOffset < total) {
          iterations += 1;
          if (iterations > 1024) return { ok: false };

          const chunkResp = await fetch(url, {
            credentials: 'include',
            headers: { Range: `bytes=${nextOffset}-` },
          });
          if (chunkResp.status === 200) {
            finalBlob = await chunkResp.blob();
            break;
          }
          if (chunkResp.status !== 206) return { ok: false };
          const chunkCr = parseContentRange(chunkResp.headers.get('content-range'));
          const buf = await chunkResp.arrayBuffer();
          if (!chunkCr || chunkCr.end < nextOffset || buf.byteLength === 0) {
            return { ok: false };
          }
          parts.push(buf);
          nextOffset = Math.max(chunkCr.end + 1, nextOffset + buf.byteLength);
        }

        if (!finalBlob) {
          finalBlob = new Blob(parts, { type: contentType.split(';')[0] || 'video/mp4' });
        }
      } else {
        finalBlob = await resp.blob();
      }

      if (!finalBlob || finalBlob.size === 0) return { ok: false };
      const finalType = (finalBlob.type || contentType || '').toLowerCase();
      if (finalType.startsWith('text/html')) return { ok: false };

      const filename = makeLocalFilename(finalType || 'video/mp4');
      triggerBlobDownload(finalBlob, filename);
      return { ok: true, filename };
    } catch (_) {
      return { ok: false };
    }
  }

  function findSaveCandidateVideo() {
    if (activeVideo && resolveVideoSourceUrl(activeVideo)) {
      return activeVideo;
    }
    const candidates = Array.from(document.querySelectorAll('video')).filter((v) => {
      const rect = v.getBoundingClientRect();
      return rect.width >= MIN_VIDEO_WIDTH && rect.height >= MIN_VIDEO_HEIGHT && resolveVideoSourceUrl(v);
    });
    const playing = candidates.find((v) => !v.paused);
    if (playing) return playing;
    candidates.sort((a, b) => {
      const ra = a.getBoundingClientRect();
      const rb = b.getBoundingClientRect();
      return rb.width * rb.height - ra.width * ra.height;
    });
    return candidates[0] || null;
  }

  async function saveVideoFromTabContext(targetVideo, explicitUrl) {
    const rules = globalThis.HmdmMediaRules;
    const videoSrc = resolveVideoSourceUrl(targetVideo);
    const candidateUrl = videoSrc || explicitUrl || '';

    if (candidateUrl.startsWith('blob:')) {
      const saved = await tryInTabDirectSave(candidateUrl);
      if (saved.ok) return saved;
    }

    const swCandidate =
      rules && typeof rules.isEncryptedSwMediaUrl === 'function'
        ? rules.isEncryptedSwMediaUrl(videoSrc)
          ? videoSrc
          : rules.isEncryptedSwMediaUrl(explicitUrl)
            ? explicitUrl
            : ''
        : '';

    if (swCandidate) {
      const fetched = await tryInTabDirectSave(swCandidate);
      if (fetched.ok) return fetched;
      const fallbackName = makeLocalFilename('video/mp4');
      triggerDirectAnchorDownload(swCandidate, fallbackName);
      return { ok: true, filename: fallbackName };
    }

    return { ok: false };
  }

  async function handleTriggerDownload() {
    if (busy) return;
    busy = true;
    clearHideTimers();
    if (resetStatusTimeout) {
      clearTimeout(resetStatusTimeout);
      resetStatusTimeout = null;
    }

    const dict = STRINGS[uiLang] || STRINGS.en;
    const targetVideo = activeVideo;
    setStatusMessage(dict.sending, 'info');

    let succeeded = false;
    try {
      const rules = globalThis.HmdmMediaRules;
      const videoSrc = resolveVideoSourceUrl(targetVideo);

      if (videoSrc.startsWith('blob:')) {
        const savedBlob = await tryInTabDirectSave(videoSrc);
        if (savedBlob.ok) {
          succeeded = true;
          downloadedForKey = videoIdentityKey(targetVideo);
          setStatusMessage(dict.savedLocal, 'done');
          resetStatusTimeout = setTimeout(() => {
            busy = false;
            applyPillThemeAndText();
            if (!helpOpen) hidePopoverSafe();
          }, 1400);
          return;
        }
      }

      const tabInfo = await new Promise((resolve) => {
        chrome.runtime.sendMessage({ action: 'get_tab_media' }, (res) => {
          if (chrome.runtime.lastError) resolve({ ok: false });
          else resolve(res || { ok: false });
        });
      });

      if (tabInfo && tabInfo.topDrm && (!tabInfo.media || tabInfo.media.every((m) => m.isDrm))) {
        setStatusMessage(dict.drmBlocked, 'error');
        resetStatusTimeout = setTimeout(() => {
          busy = false;
          applyPillThemeAndText();
        }, 3000);
        return;
      }

      const playable = (tabInfo?.media || []).find((m) => !m.isDrm) || null;
      const isSwUrl = (u) => Boolean(u && rules && typeof rules.isEncryptedSwMediaUrl === 'function' && rules.isEncryptedSwMediaUrl(u));
      const swUrl = isSwUrl(videoSrc) ? videoSrc : isSwUrl(playable?.url) ? playable.url : '';

      if (swUrl) {
        const savedSw = await saveVideoFromTabContext(targetVideo, swUrl);
        if (savedSw.ok) {
          succeeded = true;
          downloadedForKey = videoIdentityKey(targetVideo);
          setStatusMessage(dict.savedLocal, 'done');
          resetStatusTimeout = setTimeout(() => {
            busy = false;
            applyPillThemeAndText();
            if (!helpOpen) hidePopoverSafe();
          }, 1400);
          return;
        }
      }

      const isEncryptedHost = Boolean(
        rules && typeof rules.isEncryptedWebAppHost === 'function' && rules.isEncryptedWebAppHost(location.hostname)
      );
      const videoHttpSrc =
        videoSrc && (videoSrc.startsWith('http://') || videoSrc.startsWith('https://')) && !isSwUrl(videoSrc)
          ? videoSrc
          : '';
      const playableExternal = playable && !isSwUrl(playable.url) ? playable : null;

      if (isEncryptedHost && !playableExternal && !videoHttpSrc) {
        setStatusMessage(dict.encryptedFallback, 'error');
        resetStatusTimeout = setTimeout(() => {
          busy = false;
          applyPillThemeAndText();
        }, 2800);
        return;
      }

      let targetUrl = '';
      let sourceKind = null;
      if (videoHttpSrc && (!playableExternal || !playableExternal.isManifest)) {
        targetUrl = videoHttpSrc;
        sourceKind = 'direct';
      } else if (playableExternal) {
        targetUrl = playableExternal.url;
        sourceKind = playableExternal.kind;
      } else if (videoHttpSrc) {
        targetUrl = videoHttpSrc;
        sourceKind = 'direct';
      } else {
        targetUrl = window.location.href;
        sourceKind = null;
      }

      const res = await new Promise((resolve) => {
        chrome.runtime.sendMessage(
          {
            action: 'download_media',
            url: targetUrl,
            page_url: window.location.href,
            title: document.title || '',
            source_kind: sourceKind,
            headers: playable?.headers || {},
            subtitles: playable?.subtitles || tabInfo?.subtitles || [],
          },
          (reply) => {
            if (chrome.runtime.lastError) {
              resolve({ ok: false, error: chrome.runtime.lastError.message });
            } else {
              resolve(reply || { ok: false });
            }
          }
        );
      });

      if (res && res.ok && res.response && res.response.type !== 'error') {
        succeeded = true;
        downloadedForKey = videoIdentityKey(targetVideo);
        setStatusMessage(dict.queued, 'done');
      } else {
        setStatusMessage(dict.failed, 'error');
      }
    } catch (_) {
      setStatusMessage(dict.failed, 'error');
    }

    resetStatusTimeout = setTimeout(() => {
      busy = false;
      applyPillThemeAndText();
      if (succeeded && !helpOpen) {
        hidePopoverSafe();
      }
    }, succeeded ? 1400 : 2800);
  }

  function scheduleReposition() {
    if (repositionRaf !== null) return;
    repositionRaf = requestAnimationFrame(() => {
      repositionRaf = null;
      if (pillWrap && pillWrap.style.display !== 'none' && activeVideo) {
        positionForVideo(activeVideo);
      }
    });
  }

  function isPointInRect(x, y, rect) {
    return x >= rect.left && x <= rect.right && y >= rect.top && y <= rect.bottom;
  }

  function isInTopRightCornerZone(x, y, rect) {
    return (
      x >= rect.right - 220 &&
      x <= rect.right &&
      y >= rect.top &&
      y <= rect.top + 64
    );
  }

  function evaluatePointerAt(x, y) {
    syncSpaNavigation();
    if (isCurrentSiteHidden()) {
      hidePopoverSafe();
      return;
    }

    if (pillWrap && pillWrap.style.display !== 'none') {
      const pRect = pillWrap.getBoundingClientRect();
      if (pRect.width > 0 && isPointInRect(x, y, pRect)) {
        pointerInsidePill = true;
        clearHideTimers();
        return;
      }
    }
    pointerInsidePill = false;
    if (helpOpen || busy) return;

    let hitVideo = null;
    const videos = document.querySelectorAll('video');
    for (const v of videos) {
      bindVideo(v);
      if (!isVideoEligible(v)) continue;
      const rect = v.getBoundingClientRect();
      if (isPointInRect(x, y, rect)) {
        hitVideo = v;
        break;
      }
    }

    if (hitVideo) {
      const key = videoIdentityKey(hitVideo);
      if (dismissedForKey === key) return;
      const rect = hitVideo.getBoundingClientRect();
      if (downloadedForKey === key && !isInTopRightCornerZone(x, y, rect)) {
        return;
      }
      if (hideTimeout) {
        clearTimeout(hideTimeout);
        hideTimeout = null;
      }
      activeVideo = hitVideo;
      positionForVideo(hitVideo);
      if (!hitVideo.paused) {
        scheduleInactivityAutoHide(2400);
      }
    } else if (pillWrap && pillWrap.style.display !== 'none') {
      if (!hideTimeout) {
        hideTimeout = setTimeout(() => {
          hideTimeout = null;
          if (!pointerInsidePill && !helpOpen && !busy) {
            hidePopoverSafe();
          }
        }, 1200);
      }
    }
  }

  function bindVideo(video) {
    if (video.__hmdmBound) return;
    video.__hmdmBound = true;

    video.addEventListener(
      'play',
      () => {
        syncSpaNavigation();
        if (isCurrentSiteHidden()) return;
        const key = videoIdentityKey(video);
        if (dismissedForKey === key || downloadedForKey === key) return;
        if (!isVideoEligible(video)) return;
        activeVideo = video;
        positionForVideo(video);
        scheduleInactivityAutoHide(2600);
      },
      { passive: true }
    );
  }

  function scanVideos() {
    syncSpaNavigation();
    const videos = document.querySelectorAll('video');
    for (const v of videos) {
      bindVideo(v);
    }
  }

  if (chrome.storage && chrome.storage.local) {
    chrome.storage.local.get([LANG_KEY, THEME_KEY, HIDDEN_SITES_KEY, AUTO_HIDE_KEY], (res) => {
      uiLang = res?.[LANG_KEY] === 'ar' ? 'ar' : 'en';
      uiTheme = res?.[THEME_KEY] || 'auto';
      hiddenSites = Array.isArray(res?.[HIDDEN_SITES_KEY]) ? res[HIDDEN_SITES_KEY] : [];
      autoHidePlaying = res?.[AUTO_HIDE_KEY] !== false;
      applyPillThemeAndText();
      if (isCurrentSiteHidden()) hidePopoverSafe();
    });
  }
  if (chrome.storage && chrome.storage.onChanged) {
    chrome.storage.onChanged.addListener((changes, area) => {
      if (area !== 'local') return;
      if (changes[LANG_KEY]) {
        uiLang = changes[LANG_KEY].newValue === 'ar' ? 'ar' : 'en';
      }
      if (changes[THEME_KEY]) {
        uiTheme = changes[THEME_KEY].newValue || 'auto';
      }
      if (changes[HIDDEN_SITES_KEY]) {
        hiddenSites = Array.isArray(changes[HIDDEN_SITES_KEY].newValue)
          ? changes[HIDDEN_SITES_KEY].newValue
          : [];
        if (isCurrentSiteHidden()) hidePopoverSafe();
      }
      if (changes[AUTO_HIDE_KEY]) {
        autoHidePlaying = changes[AUTO_HIDE_KEY].newValue !== false;
      }
      applyPillThemeAndText();
    });
  }

  document.addEventListener(
    'pointermove',
    (e) => {
      lastPointer.x = e.clientX;
      lastPointer.y = e.clientY;
      if (pointerRaf !== null) return;
      pointerRaf = requestAnimationFrame(() => {
        pointerRaf = null;
        evaluatePointerAt(lastPointer.x, lastPointer.y);
      });
    },
    { passive: true, capture: true }
  );

  document.addEventListener(
    'pointerdown',
    (e) => {
      if (!helpOpen || !pillWrap) return;
      const pRect = pillWrap.getBoundingClientRect();
      if (!isPointInRect(e.clientX, e.clientY, pRect)) {
        helpOpen = false;
        if (helpPanel) helpPanel.style.display = 'none';
      }
    },
    { passive: true, capture: true }
  );

  const observer = new MutationObserver(() => {
    scanVideos();
  });
  if (document.documentElement) {
    observer.observe(document.documentElement, { childList: true, subtree: true });
  }

  window.addEventListener('popstate', syncSpaNavigation, { passive: true });
  window.addEventListener('hashchange', syncSpaNavigation, { passive: true });
  window.addEventListener('scroll', scheduleReposition, { passive: true, capture: true });
  window.addEventListener('resize', scheduleReposition, { passive: true });
  document.addEventListener('fullscreenchange', () => {
    setTimeout(scheduleReposition, 80);
  });
  document.addEventListener('webkitfullscreenchange', () => {
    setTimeout(scheduleReposition, 80);
  });

  if (chrome.runtime && chrome.runtime.onMessage) {
    chrome.runtime.onMessage.addListener((message, _sender, sendResponse) => {
      if (message?.action !== 'save_in_tab_video') return false;
      const candidate = findSaveCandidateVideo();
      if (!candidate && window !== window.top) {
        return false;
      }
      void (async () => {
        const res = await saveVideoFromTabContext(candidate, message.url || '');
        if (res.ok) {
          sendResponse({ ok: true, savedLocally: true, filename: res.filename });
        } else {
          const dict = STRINGS[uiLang] || STRINGS.en;
          sendResponse({ ok: false, error: dict.encryptedFallback });
        }
      })();
      return true;
    });
  }

  scanVideos();
})();
