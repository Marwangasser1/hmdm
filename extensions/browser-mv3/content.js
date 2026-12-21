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
      downloadImage: 'Download Image with HMDM',
      sending: 'Sending...',
      queued: 'Started in HMDM ✓',
      savedInHmdm: 'Saved in HMDM ✓',
      savedImageInHmdm: 'Image saved in HMDM ✓',
      savedLocal: 'Saved video ✓',
      savedImageLocal: 'Saved image ✓',
      encryptedFallback: 'Play video fully and retry',
      failedImage: 'Could not save image',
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
      downloadImage: 'تحميل الصورة عبر HMDM',
      sending: 'جاري الإرسال...',
      queued: 'بدأ التحميل ✓',
      savedInHmdm: 'تم الحفظ في HMDM ✓',
      savedImageInHmdm: 'تم حفظ الصورة في HMDM ✓',
      savedLocal: 'تم حفظ الفيديو ✓',
      savedImageLocal: 'تم حفظ الصورة ✓',
      encryptedFallback: 'شغّل الفيديو بالكامل وحاول تاني',
      failedImage: 'تعذر حفظ الصورة',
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
  let activeImage = null;
  let activeMediaKind = 'video';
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

  function mediaIdentityKey(el, kind) {
    if (!el) return location.href;
    if (kind === 'image') {
      return `img|${location.href}|${el.currentSrc || el.src || ''}`;
    }
    const src = el.currentSrc || el.src || '';
    return `${location.href}|${src}`;
  }

  function videoIdentityKey(video) {
    return mediaIdentityKey(video, 'video');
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
      qualityBtn.style.display = activeMediaKind === 'image' ? 'none' : 'inline-flex';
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
    if (label && !busy) {
      label.textContent = activeMediaKind === 'image' ? dict.downloadImage : dict.download;
    }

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
      if (activeMediaKind === 'image' && activeImage) {
        dismissedForKey = mediaIdentityKey(activeImage, 'image');
      } else if (activeVideo) {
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

  function isImageElementCircular(img, rect) {
    try {
      const style = window.getComputedStyle(img);
      const br = String(style.borderRadius || '');
      if (br.includes('50%') || br.includes('9999px')) return true;
      const numeric = parseFloat(br);
      if (Number.isFinite(numeric) && rect.width > 0 && rect.height > 0) {
        const minDim = Math.min(rect.width, rect.height);
        if (numeric >= minDim / 2 - 2) return true;
      }
    } catch (_) {}
    return false;
  }

  function resolveBestImageUrl(img) {
    if (!img) return '';
    const rules = globalThis.HmdmMediaRules;
    const fallback = img.currentSrc || img.src || img.getAttribute('src') || '';
    const srcset = img.getAttribute('srcset') || img.srcset || '';
    if (rules && typeof rules.pickBestImageSrcFromSrcset === 'function') {
      return rules.pickBestImageSrcFromSrcset(srcset, fallback);
    }
    return fallback;
  }

  function isImageEligible(img) {
    if (!img || !img.isConnected) return false;
    const rect = img.getBoundingClientRect();
    if (rect.bottom <= 0 || rect.right <= 0 || rect.top >= window.innerHeight || rect.left >= window.innerWidth) {
      return false;
    }
    const src = resolveBestImageUrl(img);
    const metrics = {
      src,
      width: rect.width,
      height: rect.height,
      naturalWidth: img.naturalWidth || 0,
      naturalHeight: img.naturalHeight || 0,
      isCircular: isImageElementCircular(img, rect),
    };
    const rules = globalThis.HmdmMediaRules;
    if (rules && typeof rules.isEligibleMediaImage === 'function') {
      return rules.isEligibleMediaImage(metrics);
    }
    return metrics.width >= 200 && metrics.height >= 200 && metrics.naturalWidth >= 250 && metrics.naturalHeight >= 250;
  }

  function positionForTarget(el, kind) {
    syncSpaNavigation();
    const eligible = kind === 'image' ? isImageEligible(el) : isVideoEligible(el);
    if (isCurrentSiteHidden() || !eligible) {
      hidePopoverSafe();
      return;
    }
    const key = mediaIdentityKey(el, kind);
    if (dismissedForKey === key) {
      hidePopoverSafe();
      return;
    }

    activeMediaKind = kind;
    if (kind === 'image') {
      activeImage = el;
      activeVideo = null;
    } else {
      activeVideo = el;
      activeImage = null;
    }

    ensureOverlay();
    applyPillThemeAndText();
    const mountTarget = document.fullscreenElement || document.documentElement || document.body;
    if (mountTarget && hostEl && hostEl.parentElement !== mountTarget) {
      mountTarget.appendChild(hostEl);
    }

    const rect = el.getBoundingClientRect();
    const barWidth = capsuleEl ? Math.max(capsuleEl.offsetWidth || 220, 190) : 220;
    const top = Math.max(8, Math.min(window.innerHeight - 44, rect.top + 10));
    const left = Math.max(8, Math.min(window.innerWidth - barWidth - 10, rect.right - barWidth - 10));
    pillWrap.style.top = `${Math.round(top)}px`;
    pillWrap.style.left = `${Math.round(left)}px`;
    showPopoverSafe();
  }

  function positionForVideo(video) {
    positionForTarget(video, 'video');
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

  const MAX_IN_TAB_BLOB_BYTES = 256 * 1024 * 1024;
  const BLOB_CHUNK_BYTES = 512 * 1024;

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

  function arrayBufferToBase64(buffer) {
    const bytes = new Uint8Array(buffer);
    let binary = '';
    const sliceSize = 0x8000;
    for (let i = 0; i < bytes.length; i += sliceSize) {
      const sub = bytes.subarray(i, Math.min(i + sliceSize, bytes.length));
      binary += String.fromCharCode.apply(null, sub);
    }
    return btoa(binary);
  }

  async function sendBlobToHmdm(blob, filename, mimeType, categoryHint) {
    if (!blob || blob.size === 0) return { ok: false };
    if (blob.size > MAX_IN_TAB_BLOB_BYTES) {
      triggerBlobDownload(blob, filename);
      return { ok: true, savedLocally: true, filename };
    }

    const transferId = `${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 10)}`;
    const totalChunks = Math.max(1, Math.ceil(blob.size / BLOB_CHUNK_BYTES));

    for (let seq = 0; seq < totalChunks; seq += 1) {
      const start = seq * BLOB_CHUNK_BYTES;
      const end = Math.min(start + BLOB_CHUNK_BYTES, blob.size);
      const chunkBuf = await blob.slice(start, end).arrayBuffer();
      const dataBase64 = arrayBufferToBase64(chunkBuf);
      const isLast = seq === totalChunks - 1;

      const reply = await new Promise((resolve) => {
        try {
          chrome.runtime.sendMessage(
            {
              action: 'save_blob_chunk',
              transfer_id: transferId,
              seq,
              is_last: isLast,
              data_base64: dataBase64,
              filename,
              mime_type: mimeType || blob.type || '',
              page_url: location.href,
              title: document.title || '',
              category_hint: categoryHint || null,
            },
            (res) => {
              if (chrome.runtime.lastError) {
                resolve({ ok: false, error: chrome.runtime.lastError.message, bridgeDown: true });
              } else {
                resolve(res || { ok: false, bridgeDown: true });
              }
            }
          );
        } catch (err) {
          resolve({ ok: false, error: String(err), bridgeDown: true });
        }
      });

      if (!reply || !reply.ok || (reply.response && reply.response.type === 'error')) {
        // Only fall back to browser download when HMDM desktop bridge itself is unreachable.
        const errText = String((reply && (reply.error || reply.response?.message)) || '').toLowerCase();
        const unreachable =
          Boolean(reply?.bridgeDown) ||
          errText.includes('disconnected') ||
          errText.includes('failed to open') ||
          errText.includes('timed out') ||
          errText.includes('receiving end does not exist') ||
          errText.includes('message port closed');
        if (unreachable && seq === 0) {
          triggerBlobDownload(blob, filename);
          return { ok: true, savedLocally: true, filename };
        }
        return { ok: false, error: (reply && (reply.error || reply.response?.message)) || 'Failed to save to HMDM' };
      }

      if (isLast && reply.response && reply.response.type === 'download_accepted') {
        return { ok: true, savedInHmdm: true, filename: reply.response.filename || filename };
      }
    }

    return { ok: false, error: 'Transfer did not complete' };
  }

  function makeLocalFilename(mimeType, mediaKind) {
    const kind = mediaKind === 'image' ? 'image' : 'video';
    const rules = globalThis.HmdmMediaRules;
    if (rules && typeof rules.buildLocalMediaFilename === 'function') {
      return rules.buildLocalMediaFilename(document.title || '', location.hostname || '', mimeType, kind, new Date());
    }
    if (rules && typeof rules.buildLocalVideoFilename === 'function' && kind === 'video') {
      return rules.buildLocalVideoFilename(document.title || '', location.hostname || '', mimeType, new Date());
    }
    return `${kind}_${Date.now()}${kind === 'image' ? '.jpg' : '.mp4'}`;
  }

  async function tryInTabDirectSave(url, mediaKind) {
    if (!url || typeof url !== 'string') return { ok: false };
    const rules = globalThis.HmdmMediaRules;
    const isSw = Boolean(
      rules && typeof rules.isEncryptedSwMediaUrl === 'function' && rules.isEncryptedSwMediaUrl(url)
    );
    const kind = mediaKind === 'image' ? 'image' : 'video';
    try {
      let resp = await fetch(
        url,
        isSw
          ? { credentials: 'include', headers: { Range: 'bytes=0-' } }
          : { credentials: 'include' }
      );
      if (isSw && (resp.status === 400 || resp.status === 405)) {
        resp = await fetch(url, { credentials: 'include' });
      }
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
        if (firstBuf.byteLength === 0) return { ok: false };
        const parts = [firstBuf];
        let nextOffset = Math.max(firstCr.end + 1, firstCr.start + firstBuf.byteLength);
        const total = firstCr.total;
        let iterations = 0;

        while (total === null || nextOffset < total) {
          iterations += 1;
          if (iterations > 1024) return { ok: false };

          const chunkResp = await fetch(url, {
            credentials: 'include',
            headers: { Range: `bytes=${nextOffset}-` },
          });
          if (chunkResp.status === 416) {
            break;
          }
          if (chunkResp.status === 200) {
            finalBlob = await chunkResp.blob();
            break;
          }
          if (chunkResp.status !== 206) return { ok: false };
          const chunkCr = parseContentRange(chunkResp.headers.get('content-range'));
          const buf = await chunkResp.arrayBuffer();
          if (buf.byteLength === 0) {
            break;
          }
          parts.push(buf);
          nextOffset = chunkCr
            ? Math.max(chunkCr.end + 1, nextOffset + buf.byteLength)
            : nextOffset + buf.byteLength;
        }

        if (!finalBlob) {
          finalBlob = new Blob(parts, {
            type: contentType.split(';')[0] || (kind === 'image' ? 'image/jpeg' : 'video/mp4'),
          });
        }
      } else {
        finalBlob = await resp.blob();
      }

      if (!finalBlob || finalBlob.size === 0) return { ok: false };
      const finalType = (finalBlob.type || contentType || '').toLowerCase();
      if (finalType.startsWith('text/html')) return { ok: false };

      const filename = makeLocalFilename(
        finalType || (kind === 'image' ? 'image/jpeg' : 'video/mp4'),
        kind
      );
      return { ok: true, blob: finalBlob, filename, mimeType: finalType };
    } catch (_) {
      return { ok: false };
    }
  }

  function canvasToImageBlob(img) {
    return new Promise((resolve) => {
      try {
        if (!img || !img.complete || img.naturalWidth <= 0 || img.naturalHeight <= 0) {
          resolve(null);
          return;
        }
        const canvas = document.createElement('canvas');
        canvas.width = img.naturalWidth;
        canvas.height = img.naturalHeight;
        const ctx = canvas.getContext('2d');
        if (!ctx) {
          resolve(null);
          return;
        }
        ctx.drawImage(img, 0, 0);
        canvas.toBlob((blob) => resolve(blob || null), 'image/jpeg', 0.95);
      } catch (_) {
        resolve(null);
      }
    });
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

  function findSaveCandidateImage(explicitUrl) {
    if (activeImage && isImageEligible(activeImage)) {
      return activeImage;
    }
    const imgs = Array.from(document.querySelectorAll('img')).filter((img) => {
      const u = resolveBestImageUrl(img);
      if (explicitUrl && (u === explicitUrl || img.currentSrc === explicitUrl || img.src === explicitUrl)) {
        return true;
      }
      return isImageEligible(img);
    });
    imgs.sort((a, b) => {
      const ra = a.getBoundingClientRect();
      const rb = b.getBoundingClientRect();
      return rb.width * rb.height - ra.width * ra.height;
    });
    return imgs[0] || null;
  }

  async function saveVideoFromTabContext(targetVideo, explicitUrl) {
    const rules = globalThis.HmdmMediaRules;
    const liveVideo = targetVideo || findSaveCandidateVideo();
    const videoSrc = resolveVideoSourceUrl(liveVideo);
    const candidateUrl = videoSrc || explicitUrl || '';

    if (candidateUrl.startsWith('blob:')) {
      const saved = await tryInTabDirectSave(candidateUrl, 'video');
      if (saved.ok) {
        return await sendBlobToHmdm(saved.blob, saved.filename, saved.mimeType, 'video');
      }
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
      const fetched = await tryInTabDirectSave(swCandidate, 'video');
      if (fetched.ok) {
        return await sendBlobToHmdm(fetched.blob, fetched.filename, fetched.mimeType, 'video');
      }
    }

    return { ok: false };
  }

  async function saveImageFromTabContext(targetImg, explicitUrl) {
    const rules = globalThis.HmdmMediaRules;
    const imgEl = targetImg || findSaveCandidateImage(explicitUrl);
    const bestUrl = resolveBestImageUrl(imgEl) || explicitUrl || '';
    if (!bestUrl) return { ok: false };

    let fetched = await tryInTabDirectSave(bestUrl, 'image');
    if (!fetched.ok && imgEl) {
      const canvasBlob = await canvasToImageBlob(imgEl);
      if (canvasBlob && canvasBlob.size > 0) {
        fetched = {
          ok: true,
          blob: canvasBlob,
          filename: makeLocalFilename('image/jpeg', 'image'),
          mimeType: 'image/jpeg',
        };
      }
    }
    if (!fetched.ok) return { ok: false };

    const smartName =
      rules && typeof rules.buildSmartMediaFilename === 'function'
        ? rules.buildSmartMediaFilename(
            location.href,
            document.title || '',
            bestUrl,
            fetched.mimeType || 'image/jpeg',
            'image',
            new Date()
          )
        : fetched.filename;
    return await sendBlobToHmdm(fetched.blob, smartName, fetched.mimeType, 'images');
  }

  function collectVisibleImages() {
    const rules = globalThis.HmdmMediaRules;
    const seen = new Set();
    const out = [];
    const imgs = Array.from(document.querySelectorAll('img')).filter(isImageEligible);
    imgs.sort((a, b) => {
      const ra = a.getBoundingClientRect();
      const rb = b.getBoundingClientRect();
      return rb.width * rb.height - ra.width * ra.height;
    });

    for (const img of imgs) {
      if (out.length >= 8) break;
      const url = resolveBestImageUrl(img);
      if (!url || seen.has(url)) continue;
      seen.add(url);
      const rect = img.getBoundingClientRect();
      const filename =
        rules && typeof rules.buildSmartMediaFilename === 'function'
          ? rules.buildSmartMediaFilename(location.href, document.title || '', url, '', 'image', new Date())
          : makeLocalFilename('image/jpeg', 'image');
      out.push({
        url,
        filename,
        alt: String(img.alt || '').trim().slice(0, 80),
        width: Math.round(img.naturalWidth || rect.width),
        height: Math.round(img.naturalHeight || rect.height),
      });
    }
    return out;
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
      audioUrl: playableExternal?.audioUrl || null,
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
    const rules = globalThis.HmdmMediaRules;
    const targetKind = activeMediaKind;
    const targetVideo = activeVideo;
    const targetImage = activeImage;
    setStatusMessage(dict.sending, 'info');

    let succeeded = false;
    try {
      if (!opts.url && targetKind === 'image' && targetImage) {
        const bestImgUrl = resolveBestImageUrl(targetImage);
        const isBlobOrData = bestImgUrl.startsWith('blob:') || bestImgUrl.startsWith('data:');
        const isEncryptedHost = Boolean(
          rules && typeof rules.isEncryptedWebAppHost === 'function' && rules.isEncryptedWebAppHost(location.hostname)
        );
        const isSw = Boolean(
          rules && typeof rules.isEncryptedSwMediaUrl === 'function' && rules.isEncryptedSwMediaUrl(bestImgUrl)
        );

        if (isBlobOrData || isSw || isEncryptedHost || !bestImgUrl.startsWith('http')) {
          const savedImg = await saveImageFromTabContext(targetImage, bestImgUrl);
          if (savedImg.ok) {
            succeeded = true;
            downloadedForKey = mediaIdentityKey(targetImage, 'image');
            setStatusMessage(savedImg.savedInHmdm ? dict.savedImageInHmdm : dict.savedImageLocal, 'done');
            resetStatusTimeout = setTimeout(() => {
              busy = false;
              applyPillThemeAndText();
              if (!helpOpen && !qualityOpen) hidePopoverSafe();
            }, 1400);
            return;
          }
          setStatusMessage(dict.failedImage, 'error');
          resetStatusTimeout = setTimeout(() => {
            busy = false;
            applyPillThemeAndText();
          }, 2600);
          return;
        }

        const smartImgName =
          rules && typeof rules.buildSmartMediaFilename === 'function'
            ? rules.buildSmartMediaFilename(location.href, document.title || '', bestImgUrl, '', 'image', new Date())
            : makeLocalFilename('image/jpeg', 'image');
        const imgRes = await new Promise((resolve) => {
          chrome.runtime.sendMessage(
            {
              action: 'download_media',
              url: bestImgUrl,
              page_url: window.location.href,
              title: document.title || '',
              filename: smartImgName,
              source_kind: 'direct',
              headers: { Referer: window.location.href },
              subtitles: [],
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
        if (imgRes && imgRes.ok && imgRes.response && imgRes.response.type !== 'error') {
          succeeded = true;
          downloadedForKey = mediaIdentityKey(targetImage, 'image');
          setStatusMessage(dict.savedImageInHmdm, 'done');
        } else {
          setStatusMessage(dict.failedImage, 'error');
        }
        resetStatusTimeout = setTimeout(() => {
          busy = false;
          applyPillThemeAndText();
          if (succeeded && !helpOpen && !qualityOpen) {
            hidePopoverSafe();
          }
        }, succeeded ? 1400 : 2600);
        return;
      }

      let targetUrl = opts.url || '';
      let audioUrl = opts.audioUrl || null;
      let sourceKind = opts.sourceKind !== undefined ? opts.sourceKind : null;
      let headers = opts.headers || {};
      let subtitles = opts.subtitles || [];

      if (!targetUrl) {
        const resolved = await resolveMediaTarget(targetVideo);

        if (resolved.kind === 'blob') {
          const savedBlob = await tryInTabDirectSave(resolved.videoSrc, 'video');
          if (savedBlob.ok) {
            const uploaded = await sendBlobToHmdm(savedBlob.blob, savedBlob.filename, savedBlob.mimeType, 'video');
            if (uploaded.ok) {
              succeeded = true;
              downloadedForKey = videoIdentityKey(targetVideo);
              setStatusMessage(uploaded.savedInHmdm ? dict.savedInHmdm : dict.savedLocal, 'done');
              resetStatusTimeout = setTimeout(() => {
                busy = false;
                applyPillThemeAndText();
                if (!helpOpen && !qualityOpen) hidePopoverSafe();
              }, 1400);
              return;
            }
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
          audioUrl = fallbackTarget.audioUrl || null;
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
            setStatusMessage(savedSw.savedInHmdm ? dict.savedInHmdm : dict.savedLocal, 'done');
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
          audioUrl = resolved.audioUrl || null;
          sourceKind = resolved.sourceKind;
          headers = resolved.headers;
          subtitles = resolved.subtitles;
        }
      }

      let smartFilename = opts.filename || null;
      if (
        !smartFilename &&
        (targetUrl.includes('fbcdn.net') || targetUrl.includes('cdninstagram.com')) &&
        rules &&
        typeof rules.buildSmartMediaFilename === 'function'
      ) {
        smartFilename = rules.buildSmartMediaFilename(
          window.location.href,
          document.title || '',
          targetUrl,
          'video/mp4',
          'video',
          new Date()
        );
      }

      const res = await new Promise((resolve) => {
        chrome.runtime.sendMessage(
          {
            action: 'download_media',
            url: targetUrl,
            audio_url: audioUrl,
            page_url: window.location.href,
            title: document.title || '',
            filename: smartFilename,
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
      if (pillWrap && pillWrap.style.display !== 'none') {
        if (activeMediaKind === 'image' && activeImage) {
          positionForTarget(activeImage, 'image');
        } else if (activeVideo) {
          positionForTarget(activeVideo, 'video');
        }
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
      positionForTarget(hitVideo, 'video');
      if (!hitVideo.paused) {
        scheduleInactivityAutoHide(2400);
      }
      return;
    }

    // No video under cursor: scan eligible images by bounding rect (pierces transparent overlays like Instagram _aagw).
    let hitImage = null;
    let bestImgArea = 0;
    const images = document.querySelectorAll('img');
    for (const img of images) {
      if (!isImageEligible(img)) continue;
      const rect = img.getBoundingClientRect();
      if (isPointInRect(x, y, rect)) {
        const area = rect.width * rect.height;
        if (area >= bestImgArea) {
          bestImgArea = area;
          hitImage = img;
        }
      }
    }

    if (hitImage) {
      const key = mediaIdentityKey(hitImage, 'image');
      if (dismissedForKey === key) return;
      const rect = hitImage.getBoundingClientRect();
      if (downloadedForKey === key && !isInTopRightCornerZone(x, y, rect)) {
        return;
      }
      if (hideTimeout) {
        clearTimeout(hideTimeout);
        hideTimeout = null;
      }
      positionForTarget(hitImage, 'image');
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

      if (message?.action === 'get_visible_images') {
        if (window !== window.top) return false;
        sendResponse({ ok: true, images: collectVisibleImages() });
        return false;
      }

      if (message?.action === 'save_in_tab_image') {
        const candidateImg = findSaveCandidateImage(message.url || '');
        if (!candidateImg && window !== window.top) {
          return false;
        }
        void (async () => {
          const res = await saveImageFromTabContext(candidateImg, message.url || '');
          if (res.ok) {
            sendResponse({
              ok: true,
              savedInHmdm: Boolean(res.savedInHmdm),
              savedLocally: Boolean(res.savedLocally),
              filename: res.filename,
            });
          } else {
            const dict = STRINGS[uiLang] || STRINGS.en;
            sendResponse({ ok: false, error: dict.failedImage });
          }
        })();
        return true;
      }

      if (message?.action !== 'save_in_tab_video') return false;
      const candidate = findSaveCandidateVideo();
      if (!candidate && window !== window.top) {
        return false;
      }
      void (async () => {
        const res = await saveVideoFromTabContext(candidate, message.url || '');
        if (res.ok) {
          sendResponse({
            ok: true,
            savedInHmdm: Boolean(res.savedInHmdm),
            savedLocally: Boolean(res.savedLocally),
            filename: res.filename,
          });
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
