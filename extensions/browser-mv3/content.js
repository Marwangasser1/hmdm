(function () {
  if (window.__hmdmContentInjected) return;
  window.__hmdmContentInjected = true;

  const MIN_VIDEO_WIDTH = 240;
  const MIN_VIDEO_HEIGHT = 140;
  const LANG_KEY = 'hmdmUiLang';
  const THEME_KEY = 'hmdmUiTheme';

  const STRINGS = {
    en: {
      download: 'Download with HMDM',
      sending: 'Sending...',
      queued: 'Started in HMDM',
      drmBlocked: 'DRM Protected (Cannot Download)',
      failed: 'Open HMDM desktop app first',
    },
    ar: {
      download: 'تحميل عبر HMDM',
      sending: 'جاري الإرسال...',
      queued: 'بدأ التحميل في HMDM',
      drmBlocked: 'محمي DRM (غير مدعوم)',
      failed: 'شغّل برنامج HMDM أولاً',
    },
  };

  let uiLang = 'en';
  let uiTheme = 'auto';
  let hostEl = null;
  let shadowRootRef = null;
  let pillWrap = null;
  let pillBtn = null;
  let activeVideo = null;
  let hideTimeout = null;
  let busy = false;
  let repositionRaf = null;

  function resolveThemePalette() {
    let dark = uiTheme === 'graphite';
    if (uiTheme === 'auto' && window.matchMedia) {
      dark = window.matchMedia('(prefers-color-scheme: dark)').matches;
    }
    return dark
      ? {
          bg: '#252526',
          border: '#3e3e42',
          text: '#e6e6e6',
          accent: '#3b9eff',
          done: '#3fb950',
          danger: '#f87171',
        }
      : {
          bg: '#ffffff',
          border: '#d6d0c4',
          text: '#18181b',
          accent: '#1d4ed8',
          done: '#15803d',
          danger: '#dc2626',
        };
  }

  function applyPillThemeAndText() {
    if (!pillBtn || !pillWrap) return;
    const p = resolveThemePalette();
    const dict = STRINGS[uiLang] || STRINGS.en;
    pillWrap.dir = uiLang === 'ar' ? 'rtl' : 'ltr';
    pillBtn.style.background = p.bg;
    pillBtn.style.borderColor = p.border;
    pillBtn.style.color = p.text;
    const dot = pillBtn.querySelector('[data-hmdm-dot]');
    if (dot) dot.style.background = p.accent;
    const label = pillBtn.querySelector('[data-hmdm-label]');
    if (label && !busy) {
      label.textContent = dict.download;
    }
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
    ].join(';');

    pillBtn = document.createElement('button');
    pillBtn.type = 'button';
    pillBtn.style.cssText = [
      'display: inline-flex',
      'align-items: center',
      'gap: 7px',
      'padding: 6px 11px',
      'border: 1px solid #d6d0c4',
      'border-radius: 6px',
      'font-family: "Segoe UI", Tahoma, Arial, sans-serif',
      'font-size: 12px',
      'font-weight: 600',
      'line-height: 1.2',
      'cursor: pointer',
      'box-shadow: 0 6px 16px rgba(0, 0, 0, 0.22)',
      'white-space: nowrap',
    ].join(';');

    const dot = document.createElement('span');
    dot.setAttribute('data-hmdm-dot', '1');
    dot.style.cssText = 'width: 8px; height: 8px; border-radius: 50%; flex-shrink: 0;';

    const label = document.createElement('span');
    label.setAttribute('data-hmdm-label', '1');

    pillBtn.appendChild(dot);
    pillBtn.appendChild(label);
    pillWrap.appendChild(pillBtn);
    shadowRootRef.appendChild(pillWrap);

    pillBtn.addEventListener('mouseenter', () => {
      if (hideTimeout) {
        clearTimeout(hideTimeout);
        hideTimeout = null;
      }
    });
    pillBtn.addEventListener('click', (e) => {
      e.preventDefault();
      e.stopPropagation();
      void handleTriggerDownload();
    });

    const mountRoot = document.fullscreenElement || document.documentElement || document.body;
    if (mountRoot) {
      mountRoot.appendChild(hostEl);
    }
    applyPillThemeAndText();
  }

  function showPopoverSafe() {
    if (!pillWrap) return;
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
    return rect.width >= MIN_VIDEO_WIDTH && rect.height >= MIN_VIDEO_HEIGHT && rect.bottom > 0 && rect.right > 0;
  }

  function positionForVideo(video) {
    if (!isVideoEligible(video)) {
      hidePopoverSafe();
      return;
    }
    ensureOverlay();
    const mountTarget = document.fullscreenElement || document.documentElement || document.body;
    if (mountTarget && hostEl && hostEl.parentElement !== mountTarget) {
      mountTarget.appendChild(hostEl);
    }

    const rect = video.getBoundingClientRect();
    const top = Math.max(8, Math.min(window.innerHeight - 40, rect.top + 10));
    const left = Math.max(8, Math.min(window.innerWidth - 200, rect.right - 180));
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

  async function handleTriggerDownload() {
    if (busy) return;
    busy = true;
    const dict = STRINGS[uiLang] || STRINGS.en;
    setStatusMessage(dict.sending, 'info');

    try {
      const tabInfo = await new Promise((resolve) => {
        chrome.runtime.sendMessage({ action: 'get_tab_media' }, (res) => {
          if (chrome.runtime.lastError) resolve({ ok: false });
          else resolve(res || { ok: false });
        });
      });

      if (tabInfo && tabInfo.topDrm && (!tabInfo.media || tabInfo.media.every((m) => m.isDrm))) {
        setStatusMessage(dict.drmBlocked, 'error');
        setTimeout(() => {
          busy = false;
          applyPillThemeAndText();
        }, 3200);
        return;
      }

      const playable = (tabInfo?.media || []).find((m) => !m.isDrm) || null;
      const videoSrc = activeVideo && activeVideo.currentSrc ? activeVideo.currentSrc : '';
      let targetUrl = playable ? playable.url : '';
      let sourceKind = playable ? playable.kind : null;

      if (!targetUrl) {
        if (videoSrc && (videoSrc.startsWith('http://') || videoSrc.startsWith('https://'))) {
          targetUrl = videoSrc;
          sourceKind = 'direct';
        } else {
          targetUrl = window.location.href;
          sourceKind = null;
        }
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
        setStatusMessage(dict.queued, 'done');
      } else {
        setStatusMessage(dict.failed, 'error');
      }
    } catch (_) {
      setStatusMessage(dict.failed, 'error');
    }

    setTimeout(() => {
      busy = false;
      applyPillThemeAndText();
    }, 2400);
  }

  function scheduleReposition() {
    if (repositionRaf !== null) return;
    repositionRaf = requestAnimationFrame(() => {
      repositionRaf = null;
      if (activeVideo) positionForVideo(activeVideo);
    });
  }

  function bindVideo(video) {
    if (video.__hmdmBound) return;
    video.__hmdmBound = true;

    const activate = () => {
      if (hideTimeout) {
        clearTimeout(hideTimeout);
        hideTimeout = null;
      }
      activeVideo = video;
      positionForVideo(video);
    };

    video.addEventListener('mouseenter', activate, { passive: true });
    video.addEventListener('play', activate, { passive: true });
    video.addEventListener('mouseleave', () => {
      if (hideTimeout) clearTimeout(hideTimeout);
      hideTimeout = setTimeout(() => {
        if (pillBtn && pillBtn.matches(':hover')) return;
        hidePopoverSafe();
      }, 2200);
    }, { passive: true });
  }

  function scanVideos() {
    const videos = document.querySelectorAll('video');
    for (const v of videos) {
      bindVideo(v);
      if (!activeVideo && isVideoEligible(v)) {
        activeVideo = v;
        positionForVideo(v);
      }
    }
  }

  if (chrome.storage && chrome.storage.local) {
    chrome.storage.local.get([LANG_KEY, THEME_KEY], (res) => {
      uiLang = res?.[LANG_KEY] === 'ar' ? 'ar' : 'en';
      uiTheme = res?.[THEME_KEY] || 'auto';
      applyPillThemeAndText();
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
      applyPillThemeAndText();
    });
  }

  const observer = new MutationObserver(() => {
    scanVideos();
  });
  if (document.documentElement) {
    observer.observe(document.documentElement, { childList: true, subtree: true });
  }

  window.addEventListener('scroll', scheduleReposition, { passive: true, capture: true });
  window.addEventListener('resize', scheduleReposition, { passive: true });
  document.addEventListener('fullscreenchange', () => {
    setTimeout(scheduleReposition, 80);
  });
  document.addEventListener('webkitfullscreenchange', () => {
    setTimeout(scheduleReposition, 80);
  });

  scanVideos();
})();
