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
      encryptedInTabHint: 'Encrypted web video — click Download to save directly in tab.',
      drmBlocked: 'DRM Protected (Cannot Download)',
      failed: 'Open HMDM desktop app first',
      qualitiesTip: 'Choose quality',
      qualitiesTitle: 'Available Qualities',
      loadingQualities: 'Checking available qualities...',
      noQualitiesFound: 'No separate qualities found. Use More options.',
      probeFailed: 'Could not probe qualities. Is HMDM open?',
      moreOptions: 'More options in HMDM...',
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
      encryptedInTabHint: 'فيديو ويب مشفّر — اضغط تحميل لحفظه مباشرة من التبويب.',
      drmBlocked: 'محمي DRM (غير مدعوم)',
      failed: 'شغّل برنامج HMDM أولاً',
      qualitiesTip: 'اختيار الجودة',
      qualitiesTitle: 'الجودات المتاحة',
      loadingQualities: 'جاري فحص الجودات المتاحة...',
      noQualitiesFound: 'لم يتم العثور على جودات إضافية. استخدم خيارات أكثر.',
      probeFailed: 'تعذر فحص الجودات. تأكد أن برنامج HMDM يعمل.',
      moreOptions: 'خيارات أكثر في HMDM...',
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
  let qualityBtn = null;
  let helpBtn = null;
  let closeBtn = null;
  let qualityPanel = null;
  let qualityTitleEl = null;
  let qualityListEl = null;
  let moreOptionsBtn = null;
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
  let qualityOpen = false;
  let qualityProbeSeq = 0;
  let lastProbeContext = null;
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

  function closeFloatingPanels() {
    helpOpen = false;
    qualityOpen = false;
    if (helpPanel) helpPanel.style.display = 'none';
    if (qualityPanel) qualityPanel.style.display = 'none';
  }

  function syncSpaNavigation() {
    if (location.href !== lastPageHref) {
      lastPageHref = location.href;
      dismissedForKey = null;
      downloadedForKey = null;
      lastProbeContext = null;
      qualityProbeSeq += 1;
      closeFloatingPanels();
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
          dark: true,
          bg: 'rgba(20, 21, 26, 0.94)',
          bgSubtle: '#22242e',
          hover: '#2a2d3a',
          border: '#35394d',
          divider: '#2e3140',
          text: '#eef0f6',
          muted: '#9aa0b4',
          accent: '#4c5ee8',
          accentFg: '#8c9cff',
          done: '#22c55e',
          danger: '#f87171',
          shadow:
            '0 8px 24px rgba(0, 0, 0, 0.52), 0 0 0 1px rgba(255, 255, 255, 0.06)',
        }
      : {
          dark: false,
          bg: 'rgba(246, 247, 251, 0.96)',
          bgSubtle: '#eef0f6',
          hover: '#e4e7f0',
          border: '#cfd5e5',
          divider: '#d8dce8',
          text: '#161822',
          muted: '#555b70',
          accent: '#4453d9',
          accentFg: '#3b49cc',
          done: '#16a34a',
          danger: '#dc2626',
          shadow:
            '0 8px 24px rgba(22, 24, 34, 0.22), 0 0 0 1px rgba(22, 24, 34, 0.06)',
        };
  }

  function applyPillThemeAndText() {
    if (!pillWrap || !capsuleEl || !pillBtn || !helpBtn || !closeBtn) return;
    const p = resolveThemePalette();
    const dict = STRINGS[uiLang] || STRINGS.en;
    if (hostEl) hostEl.style.colorScheme = p.dark ? 'dark' : 'light';
    pillWrap.dir = uiLang === 'ar' ? 'rtl' : 'ltr';

    capsuleEl.style.background = p.bg;
    capsuleEl.style.borderColor = p.border;
    capsuleEl.style.color = p.text;
    capsuleEl.style.boxShadow = p.shadow;

    pillBtn.style.color = p.text;
    if (qualityBtn) {
      qualityBtn.style.color = p.muted;
      qualityBtn.style.borderInlineStartColor = p.divider;
      qualityBtn.title = dict.qualitiesTip;
      qualityBtn.setAttribute('aria-label', dict.qualitiesTip);
      qualityBtn.setAttribute('aria-expanded', qualityOpen ? 'true' : 'false');
    }
    helpBtn.style.color = p.muted;
    helpBtn.style.borderInlineStartColor = p.divider;
    helpBtn.title = dict.helpTip;
    helpBtn.setAttribute('aria-label', dict.helpTip);

    closeBtn.style.color = p.muted;
    closeBtn.style.borderInlineStartColor = p.divider;
    closeBtn.title = dict.closeTip;
    closeBtn.setAttribute('aria-label', dict.closeTip);

    const dot = pillBtn.querySelector('[data-hmdm-dot]');
    if (dot && !busy) dot.style.background = p.accentFg;
    const label = pillBtn.querySelector('[data-hmdm-label]');
    if (label && !busy) label.textContent = dict.download;

    if (qualityPanel) {
      qualityPanel.style.background = p.bg;
      qualityPanel.style.borderColor = p.border;
      qualityPanel.style.color = p.text;
    }
    if (qualityTitleEl) {
      qualityTitleEl.textContent = dict.qualitiesTitle;
      qualityTitleEl.style.color = p.muted;
    }
    if (moreOptionsBtn) {
      moreOptionsBtn.textContent = dict.moreOptions;
      moreOptionsBtn.style.background = p.bgSubtle;
      moreOptionsBtn.style.borderColor = p.border;
      moreOptionsBtn.style.color = p.text;
    }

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
    if (!autoHidePlaying || helpOpen || qualityOpen || pointerInsidePill || busy) return;
    playHideTimeout = setTimeout(() => {
      playHideTimeout = null;
      if (!helpOpen && !qualityOpen && !pointerInsidePill && !busy && activeVideo && !activeVideo.paused) {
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

    qualityBtn = document.createElement('button');
    qualityBtn.type = 'button';
    qualityBtn.textContent = '▾';
    qualityBtn.setAttribute('aria-expanded', 'false');
    qualityBtn.style.cssText = iconBtnCss + '; font-size: 11px;';

    helpBtn = document.createElement('button');
    helpBtn.type = 'button';
    helpBtn.textContent = '?';
    helpBtn.style.cssText = iconBtnCss;

    closeBtn = document.createElement('button');
    closeBtn.type = 'button';
    closeBtn.textContent = '×';
    closeBtn.style.cssText = iconBtnCss + '; font-size: 15px;';

    capsuleEl.appendChild(pillBtn);
    capsuleEl.appendChild(qualityBtn);
    capsuleEl.appendChild(helpBtn);
    capsuleEl.appendChild(closeBtn);
    pillWrap.appendChild(capsuleEl);

    qualityPanel = document.createElement('div');
    qualityPanel.style.cssText = [
      'display: none',
      'margin-top: 6px',
      'width: 270px',
      'padding: 8px',
      'border: 1px solid #d6d0c4',
      'border-radius: 7px',
      'box-shadow: 0 10px 26px rgba(0, 0, 0, 0.32)',
      'font-size: 11px',
      'line-height: 1.4',
    ].join(';');

    qualityTitleEl = document.createElement('div');
    qualityTitleEl.style.cssText = 'font-weight: 700; font-size: 11px; margin-bottom: 6px;';

    qualityListEl = document.createElement('div');
    qualityListEl.style.cssText =
      'display: flex; flex-direction: column; gap: 4px; max-height: 220px; overflow-y: auto; margin-bottom: 6px;';

    moreOptionsBtn = document.createElement('button');
    moreOptionsBtn.type = 'button';
    moreOptionsBtn.style.cssText =
      'width: 100%; padding: 6px 8px; border: 1px solid #d6d0c4; border-radius: 5px; font-family: inherit; font-size: 11px; font-weight: 600; cursor: pointer;';

    qualityPanel.appendChild(qualityTitleEl);
    qualityPanel.appendChild(qualityListEl);
    qualityPanel.appendChild(moreOptionsBtn);
    pillWrap.appendChild(qualityPanel);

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
      if (!helpOpen && !qualityOpen && activeVideo) {
        if (!activeVideo.paused) scheduleInactivityAutoHide(1800);
      }
    });

    pillBtn.addEventListener('click', (e) => {
      e.preventDefault();
      e.stopPropagation();
      pillBtn.blur();
      closeFloatingPanels();
      void handleTriggerDownload();
    });

    qualityBtn.addEventListener('click', (e) => {
      e.preventDefault();
      e.stopPropagation();
      qualityBtn.blur();
      const willOpen = !qualityOpen;
      closeFloatingPanels();
      if (willOpen) {
        qualityOpen = true;
        if (qualityPanel) qualityPanel.style.display = 'block';
        qualityBtn.setAttribute('aria-expanded', 'true');
        clearHideTimers();
        void loadQualityDropdown();
      } else {
        qualityBtn.setAttribute('aria-expanded', 'false');
        scheduleInactivityAutoHide(2200);
      }
    });

    moreOptionsBtn.addEventListener('click', (e) => {
      e.preventDefault();
      e.stopPropagation();
      moreOptionsBtn.blur();
      const ctx = lastProbeContext;
      closeFloatingPanels();
      void handleTriggerDownload(
        ctx
          ? {
              url: ctx.url,
              sourceKind: ctx.sourceKind,
              headers: ctx.headers,
              subtitles: ctx.subtitles,
              oneClick: false,
            }
          : { oneClick: false }
      );
    });

    helpBtn.addEventListener('click', (e) => {
      e.preventDefault();
      e.stopPropagation();
      helpBtn.blur();
      const willOpen = !helpOpen;
      closeFloatingPanels();
      helpOpen = willOpen;
      if (qualityBtn) qualityBtn.setAttribute('aria-expanded', 'false');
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
      closeBtn.blur();
      if (activeVideo) {
        dismissedForKey = videoIdentityKey(activeVideo);
      } else {
        dismissedForKey = location.href;
      }
      closeFloatingPanels();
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
    closeFloatingPanels();
    if (qualityBtn) qualityBtn.setAttribute('aria-expanded', 'false');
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
    const barWidth = capsuleEl ? Math.max(capsuleEl.offsetWidth || 240, 226) : 240;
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

  function renderQualityNotice(message, tone) {
    if (!qualityListEl) return;
    const p = resolveThemePalette();
    qualityListEl.innerHTML = '';
    const note = document.createElement('div');
    note.style.cssText = 'padding: 6px 8px; border-radius: 5px; font-size: 11px;';
    note.style.color = tone === 'error' ? p.danger : p.muted;
    note.style.background = tone === 'error' ? 'rgba(220, 38, 38, 0.12)' : p.bgSubtle;
    note.textContent = message;
    qualityListEl.appendChild(note);
  }

  async function resolveMediaTarget(targetVideo) {
    const rules = globalThis.HmdmMediaRules;
    const videoSrc = resolveVideoSourceUrl(targetVideo);
    const isSwUrl = (u) =>
      Boolean(u && rules && typeof rules.isEncryptedSwMediaUrl === 'function' && rules.isEncryptedSwMediaUrl(u));

    if (videoSrc.startsWith('blob:')) {
      return { kind: 'blob', videoSrc };
    }

    const tabInfo = await new Promise((resolve) => {
      chrome.runtime.sendMessage({ action: 'get_tab_media' }, (res) => {
        if (chrome.runtime.lastError) resolve({ ok: false });
        else resolve(res || { ok: false });
      });
    });

    if (tabInfo && tabInfo.topDrm && (!tabInfo.media || tabInfo.media.every((m) => m.isDrm))) {
      return { kind: 'drm', tabInfo };
    }

    const playable = (tabInfo?.media || []).find((m) => !m.isDrm) || null;
    const swUrl = isSwUrl(videoSrc) ? videoSrc : isSwUrl(playable?.url) ? playable.url : '';
    if (swUrl) {
      return { kind: 'sw', swUrl, tabInfo };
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
      return { kind: 'encrypted_empty', tabInfo };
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

    return {
      kind: 'http',
      url: targetUrl,
      sourceKind,
      headers: playableExternal?.headers || playable?.headers || {},
      subtitles: playableExternal?.subtitles || playable?.subtitles || tabInfo?.subtitles || [],
      tabInfo,
    };
  }

  async function loadQualityDropdown() {
    if (!qualityListEl) return;
    const dict = STRINGS[uiLang] || STRINGS.en;
    const p = resolveThemePalette();
    const rules = globalThis.HmdmMediaRules;
    const seq = ++qualityProbeSeq;

    renderQualityNotice(dict.loadingQualities, 'info');

    const target = await resolveMediaTarget(activeVideo);
    if (seq !== qualityProbeSeq) return;

    if (target.kind === 'blob' || target.kind === 'sw' || target.kind === 'encrypted_empty') {
      lastProbeContext = null;
      renderQualityNotice(dict.encryptedInTabHint, 'info');
      return;
    }
    if (target.kind === 'drm') {
      lastProbeContext = null;
      renderQualityNotice(dict.drmBlocked, 'error');
      return;
    }

    lastProbeContext = target;
    const res = await new Promise((resolve) => {
      chrome.runtime.sendMessage(
        {
          action: 'probe_media',
          url: target.url,
          page_url: window.location.href,
          headers: target.headers || {},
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
    if (seq !== qualityProbeSeq) return;

    const payload = res && res.ok ? res.response : null;
    const info = payload && payload.info ? payload.info : payload;
    if (!res || !res.ok || !payload || payload.type === 'error') {
      renderQualityNotice(dict.probeFailed, 'error');
      return;
    }
    if (info && info.is_drm) {
      renderQualityNotice(dict.drmBlocked, 'error');
      return;
    }

    const formats = Array.isArray(info?.formats) ? info.formats : [];
    if (formats.length === 0) {
      renderQualityNotice(dict.noQualitiesFound, 'info');
      return;
    }

    qualityListEl.innerHTML = '';
    for (const fmt of formats) {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.dir = 'ltr';
      btn.textContent =
        rules && typeof rules.formatQualityOptionLabel === 'function'
          ? rules.formatQualityOptionLabel(fmt)
          : String(fmt?.label || fmt?.yt_dlp_selector || 'Best Available');
      btn.style.cssText = [
        'width: 100%',
        'text-align: start',
        'padding: 6px 8px',
        `border: 1px solid ${p.border}`,
        'border-radius: 5px',
        `background: ${p.bgSubtle}`,
        `color: ${p.text}`,
        'font-family: inherit',
        'font-size: 11px',
        'font-weight: 600',
        'cursor: pointer',
        'white-space: nowrap',
        'overflow: hidden',
        'text-overflow: ellipsis',
      ].join(';');
      btn.addEventListener('mouseenter', () => {
        btn.style.background = p.hover;
      });
      btn.addEventListener('mouseleave', () => {
        btn.style.background = p.bgSubtle;
      });
      btn.addEventListener('click', (e) => {
        e.preventDefault();
        e.stopPropagation();
        const preset =
          rules && typeof rules.mapFormatToPreset === 'function'
            ? rules.mapFormatToPreset(fmt)
            : 'mp4_best';
        closeFloatingPanels();
        void handleTriggerDownload({
          url: target.url,
          sourceKind: target.sourceKind,
          headers: target.headers,
          subtitles: target.subtitles,
          formatSelector: fmt?.yt_dlp_selector || null,
          formatPreset: preset,
          oneClick: true,
        });
      });
      qualityListEl.appendChild(btn);
    }
  }

  async function handleTriggerDownload(options) {
    if (busy) return;
    busy = true;
    clearHideTimers();
    if (resetStatusTimeout) {
      clearTimeout(resetStatusTimeout);
      resetStatusTimeout = null;
    }

    const opts = options && typeof options === 'object' ? options : {};
    const dict = STRINGS[uiLang] || STRINGS.en;
    const targetVideo = activeVideo;
    setStatusMessage(dict.sending, 'info');

    let succeeded = false;
    try {
      let targetUrl = opts.url || '';
      let sourceKind = opts.sourceKind !== undefined ? opts.sourceKind : null;
      let headers = opts.headers || {};
      let subtitles = opts.subtitles || [];

      if (!targetUrl) {
        const resolved = await resolveMediaTarget(targetVideo);

        if (resolved.kind === 'blob') {
          const savedBlob = await tryInTabDirectSave(resolved.videoSrc);
          if (savedBlob.ok) {
            succeeded = true;
            downloadedForKey = videoIdentityKey(targetVideo);
            setStatusMessage(dict.savedLocal, 'done');
            resetStatusTimeout = setTimeout(() => {
              busy = false;
              applyPillThemeAndText();
              if (!helpOpen && !qualityOpen) hidePopoverSafe();
            }, 1400);
            return;
          }
          // Fall through only if blob fetch failed and HTTP media exists.
          const fallbackTarget = await resolveMediaTarget(null);
          if (fallbackTarget.kind !== 'http') {
            setStatusMessage(dict.encryptedFallback, 'error');
            resetStatusTimeout = setTimeout(() => {
              busy = false;
              applyPillThemeAndText();
            }, 2800);
            return;
          }
          targetUrl = fallbackTarget.url;
          sourceKind = fallbackTarget.sourceKind;
          headers = fallbackTarget.headers;
          subtitles = fallbackTarget.subtitles;
        } else if (resolved.kind === 'drm') {
          setStatusMessage(dict.drmBlocked, 'error');
          resetStatusTimeout = setTimeout(() => {
            busy = false;
            applyPillThemeAndText();
          }, 3000);
          return;
        } else if (resolved.kind === 'sw') {
          const savedSw = await saveVideoFromTabContext(targetVideo, resolved.swUrl);
          if (savedSw.ok) {
            succeeded = true;
            downloadedForKey = videoIdentityKey(targetVideo);
            setStatusMessage(dict.savedLocal, 'done');
            resetStatusTimeout = setTimeout(() => {
              busy = false;
              applyPillThemeAndText();
              if (!helpOpen && !qualityOpen) hidePopoverSafe();
            }, 1400);
            return;
          }
          setStatusMessage(dict.encryptedFallback, 'error');
          resetStatusTimeout = setTimeout(() => {
            busy = false;
            applyPillThemeAndText();
          }, 2800);
          return;
        } else if (resolved.kind === 'encrypted_empty') {
          setStatusMessage(dict.encryptedFallback, 'error');
          resetStatusTimeout = setTimeout(() => {
            busy = false;
            applyPillThemeAndText();
          }, 2800);
          return;
        } else {
          targetUrl = resolved.url;
          sourceKind = resolved.sourceKind;
          headers = resolved.headers;
          subtitles = resolved.subtitles;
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
            format_preset: opts.formatPreset || null,
            format_selector: opts.formatSelector || null,
            headers: headers || {},
            subtitles: subtitles || [],
            one_click: typeof opts.oneClick === 'boolean' ? opts.oneClick : null,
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
      if (succeeded && !helpOpen && !qualityOpen) {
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
    if (helpOpen || qualityOpen || busy) return;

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
          if (!pointerInsidePill && !helpOpen && !qualityOpen && !busy) {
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
      if ((!helpOpen && !qualityOpen) || !pillWrap) return;
      const pRect = pillWrap.getBoundingClientRect();
      if (!isPointInRect(e.clientX, e.clientY, pRect)) {
        closeFloatingPanels();
        if (qualityBtn) qualityBtn.setAttribute('aria-expanded', 'false');
      }
    },
    { passive: true, capture: true }
  );

  function findClosestAnchorFromEvent(event) {
    if (event && typeof event.composedPath === 'function') {
      const path = event.composedPath();
      for (const node of path) {
        if (node && node.tagName && String(node.tagName).toLowerCase() === 'a' && node.getAttribute('href')) {
          return node;
        }
      }
    }
    const target = event && event.target && typeof event.target.closest === 'function' ? event.target : null;
    return target ? target.closest('a[href]') : null;
  }

  function handleAltClickBypass(event) {
    if (!event || !event.altKey) return;
    const anchor = findClosestAnchorFromEvent(event);
    if (!anchor) return;
    const rawHref = anchor.getAttribute('href') || anchor.href || '';
    if (!rawHref) return;
    let resolved = '';
    try {
      const parsed = new URL(rawHref, location.href);
      if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') return;
      resolved = parsed.href;
    } catch (_) {
      return;
    }
    try {
      chrome.runtime.sendMessage({ action: 'bypass_next_download', url: resolved }, () => {
        void chrome.runtime.lastError;
      });
    } catch (_) {}
  }

  document.addEventListener('click', handleAltClickBypass, { capture: true, passive: true });
  document.addEventListener('auxclick', handleAltClickBypass, { capture: true, passive: true });

  function collectRenderedPageLinks() {
    const raw = [];
    const anchors = document.querySelectorAll('a[href]');
    for (const a of anchors) {
      raw.push({
        url: a.getAttribute('href') || a.href || '',
        text: a.innerText || a.textContent || a.title || '',
        tag: 'a',
      });
    }
    const images = document.querySelectorAll('img[src]');
    for (const img of images) {
      raw.push({
        url: img.currentSrc || img.getAttribute('src') || img.src || '',
        text: img.alt || img.title || '',
        tag: 'img',
      });
    }
    const videos = document.querySelectorAll('video[src]');
    for (const v of videos) {
      raw.push({
        url: v.currentSrc || v.getAttribute('src') || v.src || '',
        text: v.title || document.title || '',
        tag: 'video',
      });
    }
    const audios = document.querySelectorAll('audio[src]');
    for (const au of audios) {
      raw.push({
        url: au.currentSrc || au.getAttribute('src') || au.src || '',
        text: au.title || '',
        tag: 'audio',
      });
    }
    const sources = document.querySelectorAll('source[src]');
    for (const s of sources) {
      raw.push({
        url: s.getAttribute('src') || s.src || '',
        text: (s.parentElement && s.parentElement.title) || '',
        tag: 'source',
      });
    }

    const rules = globalThis.HmdmMediaRules;
    if (rules && typeof rules.filterAndDedupePageLinks === 'function') {
      return rules.filterAndDedupePageLinks(raw, location.href, 2000);
    }
    return raw;
  }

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
      if (message?.action === 'collect_page_links') {
        if (window !== window.top) return false;
        sendResponse({
          ok: true,
          page_url: location.href,
          page_title: document.title || '',
          links: collectRenderedPageLinks(),
        });
        return false;
      }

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
