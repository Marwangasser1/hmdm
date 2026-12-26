(function () {
  if (window.__hmdmContentInjected) return;
  window.__hmdmContentInjected = true;

  const MIN_VIDEO_WIDTH = 220;
  const MIN_VIDEO_HEIGHT = 130;
  const LANG_KEY = 'hmdmUiLang';
  const THEME_KEY = 'hmdmUiTheme';
  const HIDDEN_SITES_KEY = 'hmdmHiddenSites';
  const SITE_RULES_KEY = 'hmdmSiteRules';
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
      encryptedFallback: 'Story still loading — play it through and retry',
      wakingApp: 'Starting HMDM...',
      savedInFallbackFolder: 'Saved in Downloads\\HMDM (HMDM was closed)',
      igUnresolved: 'Could not identify this media — play it briefly and retry',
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
      encryptedFallback: 'الستوري لسه بتتحمّل — شغّلها للآخر وحاول تاني',
      wakingApp: 'جاري تشغيل HMDM...',
      savedInFallbackFolder: 'تم الحفظ في Downloads\\HMDM (البرنامج كان مقفول)',
      igUnresolved: 'تعذر تحديد الوسائط — شغّل الفيديو لحظة وحاول تاني',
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
  let siteRules = [];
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
  let cachedSafetyHref = null;
  let cachedPageBlocked = false;

  const IS_GOOGLE_HOST = /(^|\.)google\./i.test(location.hostname || '');

  function collectPageMetaTags() {
    const out = [];
    try {
      const metas = document.querySelectorAll('meta');
      for (const m of metas) {
        const name = m.getAttribute('name') || '';
        const property = m.getAttribute('property') || '';
        const content = m.getAttribute('content') || '';
        if (name || property || content) {
          out.push({ name, property, content });
        }
      }
    } catch (_) {}
    return out;
  }

  function isCurrentPageSafetyBlocked(forceRefresh) {
    const safety = globalThis.HmdmSafetyRules;
    if (!safety || typeof safety.evaluatePageSafety !== 'function') {
      return false;
    }
    if (!forceRefresh && cachedSafetyHref === location.href) {
      return cachedPageBlocked;
    }
    const result = safety.evaluatePageSafety({
      pageUrl: location.href,
      metaTags: collectPageMetaTags(),
    });
    cachedSafetyHref = location.href;
    cachedPageBlocked = Boolean(result && result.blocked);
    return cachedPageBlocked;
  }

  function buildElementSafetyDescriptor(el, sourceUrl) {
    let computedFilter = '';
    try {
      const style = window.getComputedStyle(el);
      computedFilter = (style && (style.filter || style.webkitFilter)) || '';
    } catch (_) {}
    const dataset = {};
    try {
      if (el.dataset) {
        for (const key of Object.keys(el.dataset)) {
          dataset[key] = el.dataset[key];
        }
      }
      if (el.attributes) {
        for (const attr of el.attributes) {
          if (attr && attr.name && attr.name.startsWith('data-')) {
            dataset[attr.name] = attr.value;
          }
        }
      }
    } catch (_) {}
    let overlayText = '';
    try {
      if (el.tagName !== 'IMG' && el.textContent) {
        overlayText = String(el.textContent).trim().slice(0, 300);
      }
    } catch (_) {}
    return {
      computedFilter,
      ariaLabel: el.getAttribute ? el.getAttribute('aria-label') || '' : '',
      overlayText,
      title: el.getAttribute ? el.getAttribute('title') || '' : '',
      className: typeof el.className === 'string' ? el.className : '',
      dataset,
      sourceUrl: sourceUrl || '',
      href: el.getAttribute ? el.getAttribute('href') || '' : '',
      imgUrl: el.getAttribute ? el.getAttribute('src') || '' : '',
      dataIurl: el.getAttribute ? el.getAttribute('data-iurl') || '' : '',
      referrerUrl: location.href,
    };
  }

  function isGoogleSafeSearchBlurredImg(img, resolvedSrc) {
    const safety = globalThis.HmdmSafetyRules;
    if (!safety || typeof safety.isGoogleSafeSearchBlurredElement !== 'function') {
      return false;
    }
    if (!IS_GOOGLE_HOST || !img) return false;
    let node = img;
    for (let depth = 0; node && depth < 6 && node !== document.body && node !== document.documentElement; depth++) {
      const desc = buildElementSafetyDescriptor(node, depth === 0 ? resolvedSrc : '');
      if (safety.isGoogleSafeSearchBlurredElement(desc)) {
        return true;
      }
      node = node.parentElement;
    }
    return false;
  }

  function normalizedHost(host) {
    return String(host || '').trim().toLowerCase().replace(/\.+$/, '');
  }

  function matchSiteRuleForCurrentHost() {
    const target = normalizedHost(location.hostname);
    if (!target || !Array.isArray(siteRules) || siteRules.length === 0) return null;
    const rulesApi = globalThis.HmdmMediaRules;
    if (rulesApi && typeof rulesApi.matchBrowserSiteRule === 'function') {
      return rulesApi.matchBrowserSiteRule(siteRules, target);
    }
    let best = null;
    let bestIsExact = false;
    let bestLen = -1;
    for (let i = 0; i < siteRules.length; i++) {
      const r = siteRules[i];
      if (!r || typeof r.host_pattern !== 'string') continue;
      const pattern = normalizedHost(r.host_pattern);
      if (!pattern) continue;
      let isExact = false;
      let matchLen = 0;
      if (pattern.startsWith('*.')) {
        const suffix = pattern.slice(2);
        if (!suffix || target.length <= suffix.length + 1 || !target.endsWith('.' + suffix)) continue;
        matchLen = suffix.length;
      } else {
        if (target !== pattern) continue;
        isExact = true;
        matchLen = pattern.length;
      }
      if (best === null || (isExact && !bestIsExact) || (isExact === bestIsExact && matchLen > bestLen)) {
        best = r;
        bestIsExact = isExact;
        bestLen = matchLen;
      }
    }
    return best;
  }

  function isCurrentSiteHidden() {
    const matchedRule = matchSiteRuleForCurrentHost();
    if (matchedRule && matchedRule.disable_floating_button) {
      return true;
    }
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
      cachedSafetyHref = null;
      cachedPageBlocked = false;
      dismissedForKey = null;
      downloadedForKey = null;
      lastProbeContext = null;
      qualityProbeSeq += 1;
      closeFloatingPanels();
      hidePopoverSafe();
      if (typeof hideMinimalAnchor === 'function') hideMinimalAnchor();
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
      'box-sizing: border-box',
      'margin-top: 6px',
      'width: 280px',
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
      'display: flex; flex-direction: column; gap: 5px; max-height: 260px; overflow-y: auto; padding-inline-end: 2px; margin-bottom: 6px; box-sizing: border-box;';

    moreOptionsBtn = document.createElement('button');
    moreOptionsBtn.type = 'button';
    moreOptionsBtn.style.cssText =
      'box-sizing: border-box; flex: 0 0 auto; width: 100%; padding: 6px 8px; border: 1px solid #d6d0c4; border-radius: 5px; font-family: inherit; font-size: 11px; font-weight: 600; cursor: pointer;';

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

    const onPillEnter = () => {
      pointerInsidePill = true;
      clearHideTimers();
    };
    const onPillLeave = () => {
      pointerInsidePill = false;
      if (!helpOpen && !qualityOpen && activeVideo && !activeVideo.paused) {
        scheduleInactivityAutoHide(1800);
      }
    };
    pillWrap.addEventListener('pointerenter', onPillEnter);
    pillWrap.addEventListener('mouseenter', onPillEnter);
    pillWrap.addEventListener('pointerleave', onPillLeave);
    pillWrap.addEventListener('mouseleave', onPillLeave);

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
    if (!pillWrap || isCurrentSiteHidden() || isCurrentPageSafetyBlocked()) return;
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
    if (isCurrentPageSafetyBlocked()) return false;
    const rect = img.getBoundingClientRect();
    if (rect.bottom <= 0 || rect.right <= 0 || rect.top >= window.innerHeight || rect.left >= window.innerWidth) {
      return false;
    }
    const src = resolveBestImageUrl(img);
    const safety = globalThis.HmdmSafetyRules;
    if (safety && typeof safety.isBlockedSafetyHost === 'function' && src && safety.isBlockedSafetyHost(src).blocked) {
      return false;
    }
    if (isGoogleSafeSearchBlurredImg(img, src)) {
      return false;
    }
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
    if (isMinimalSite) return;
    if (isCurrentPageSafetyBlocked()) {
      hidePopoverSafe();
      return;
    }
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

  async function fallbackSaveViaBrowserInHmdm(blob, filename) {
    const blobUrl = URL.createObjectURL(blob);
    const res = await new Promise((resolve) => {
      try {
        chrome.runtime.sendMessage(
          { action: 'fallback_save_in_hmdm_dir', url: blobUrl, filename },
          (reply) => {
            if (chrome.runtime.lastError) resolve({ ok: false });
            else resolve(reply || { ok: false });
          }
        );
      } catch (_) {
        resolve({ ok: false });
      }
    });
    setTimeout(() => URL.revokeObjectURL(blobUrl), 60000);
    if (res && res.ok) {
      return { ok: true, savedLocally: true, savedInHmdmFolder: true, filename: res.filename || filename };
    }
    return { ok: false, error: 'Could not save file' };
  }

  async function validateBlobIntegrity(blob, categoryHint) {
    const rules = globalThis.HmdmMediaRules;
    if (!blob || blob.size === 0) return { ok: false, reason: 'empty' };
    const lowerMime = String(blob.type || '').toLowerCase();
    const isImage = categoryHint === 'images' || lowerMime.startsWith('image/');
    if (isImage) {
      if (rules && typeof rules.validateImageMagicBytes === 'function') {
        const head = await blob.slice(0, 32).arrayBuffer();
        return rules.validateImageMagicBytes(new Uint8Array(head));
      }
      return { ok: true };
    }
    if (lowerMime.includes('mp4') || categoryHint === 'video') {
      if (rules && typeof rules.validateMp4BlobBoxes === 'function') {
        return await rules.validateMp4BlobBoxes(blob);
      }
    }
    return { ok: true };
  }

  async function sendBlobToHmdm(blob, filename, mimeType, categoryHint, onStatus) {
    if (!blob || blob.size === 0) return { ok: false };
    const dict = STRINGS[uiLang] || STRINGS.en;

    const valid = await validateBlobIntegrity(blob, categoryHint);
    if (!valid || !valid.ok) {
      return { ok: false, invalidMedia: true, error: dict.encryptedFallback };
    }

    if (blob.size > MAX_IN_TAB_BLOB_BYTES) {
      return await fallbackSaveViaBrowserInHmdm(blob, filename);
    }

    // Wake HMDM cleanly with 22s budget before uploading chunks so cold boots never drop into Downloads\.
    if (typeof onStatus === 'function') onStatus(dict.wakingApp, 'info');
    const pingReply = await new Promise((resolve) => {
      try {
        chrome.runtime.sendMessage({ action: 'ping_wake' }, (res) => {
          if (chrome.runtime.lastError) resolve({ ok: false });
          else resolve(res || { ok: false });
        });
      } catch (_) {
        resolve({ ok: false });
      }
    });
    if (!pingReply || !pingReply.ok || (pingReply.response && pingReply.response.type === 'error')) {
      return await fallbackSaveViaBrowserInHmdm(blob, filename);
    }

    if (typeof onStatus === 'function') onStatus(dict.sending, 'info');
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
        const errText = String((reply && (reply.error || reply.response?.message)) || '').toLowerCase();
        const unreachable =
          Boolean(reply?.bridgeDown) ||
          errText.includes('disconnected') ||
          errText.includes('failed to open') ||
          errText.includes('timed out') ||
          errText.includes('receiving end does not exist') ||
          errText.includes('message port closed');
        if (unreachable && seq === 0) {
          return await fallbackSaveViaBrowserInHmdm(blob, filename);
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
    if (isCurrentPageSafetyBlocked()) return [];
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

    const isEncryptedHost = Boolean(
      rules && typeof rules.isEncryptedWebAppHost === 'function' && rules.isEncryptedWebAppHost(location.hostname)
    );
    // Only encrypted web messaging apps treat MSE/blob: URLs as in-tab blobs.
    // Standard video sites use MSE blob: URLs backed by page URLs / manifests that probe_media handles.
    if (videoSrc.startsWith('blob:') && isEncryptedHost) {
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
        'box-sizing: border-box',
        'flex: 0 0 auto',
        'width: 100%',
        'min-height: 30px',
        'text-align: start',
        'padding: 6px 9px',
        `border: 1px solid ${p.border}`,
        'border-radius: 5px',
        `background: ${p.bgSubtle}`,
        `color: ${p.text}`,
        'font-family: inherit',
        'font-size: 11px',
        'font-weight: 600',
        'line-height: 1.35',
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
      if (isMinimalSite) {
        if (minHost && minHost.style.display !== 'none' && minActiveContainer && minActiveFrame) {
          if (!minActiveFrame.isConnected) {
            hideMinimalAnchor();
            return;
          }
          applyMinimalAnchorPosition(minActiveContainer, minActiveFrame);
        }
        return;
      }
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

  // Background probe pre-warming for capsule video sites (reuses Rust 300s probe_cache).
  const prewarmedUrls = new Map();
  let prewarmTimer = null;

  function scheduleProbePrewarm(videoEl) {
    const rules = globalThis.HmdmMediaRules;
    if (rules && typeof rules.isEncryptedWebAppHost === 'function' && rules.isEncryptedWebAppHost(location.hostname)) {
      return;
    }
    if (prewarmTimer) clearTimeout(prewarmTimer);
    prewarmTimer = setTimeout(() => {
      prewarmTimer = null;
      void (async () => {
        const target = await resolveMediaTarget(videoEl);
        if (!target || target.kind !== 'http' || !target.url) return;
        const now = Date.now();
        const last = prewarmedUrls.get(target.url) || 0;
        if (now - last < 240000) return;
        prewarmedUrls.set(target.url, now);
        if (prewarmedUrls.size > 40) {
          const oldest = prewarmedUrls.keys().next().value;
          if (oldest !== undefined) prewarmedUrls.delete(oldest);
        }
        try {
          chrome.runtime.sendMessage(
            {
              action: 'probe_media',
              url: target.url,
              page_url: location.href,
              headers: target.headers || {},
            },
            () => {
              void chrome.runtime.lastError;
            }
          );
        } catch (_) {}
      })();
    }, 350);
  }

  // =========================================================================
  // Minimal Story-Arrow Adapter for Instagram & WhatsApp Web
  // =========================================================================
  const rulesRef = globalThis.HmdmMediaRules;
  const minimalSiteKey =
    rulesRef && typeof rulesRef.detectMinimalSiteKey === 'function'
      ? rulesRef.detectMinimalSiteKey(location.hostname)
      : null;
  const siteUiMode =
    rulesRef && typeof rulesRef.detectSiteUiMode === 'function'
      ? rulesRef.detectSiteUiMode(location.hostname)
      : 'capsule';
  const isMinimalSite = siteUiMode === 'minimal_icon';
  const isInstagramSite = minimalSiteKey === 'instagram';
  const isThreadsSite = minimalSiteKey === 'threads';
  const isWhatsAppSite = minimalSiteKey === 'whatsapp';
  const isEncryptedMinimalHost = Boolean(
    rulesRef && typeof rulesRef.isEncryptedWebAppHost === 'function' && rulesRef.isEncryptedWebAppHost(location.hostname)
  );

  let minHost = null;
  let minShadow = null;
  let minBtn = null;
  let minToast = null;
  let minActiveFrame = null;
  let minActiveContainer = null;
  let minBusy = false;
  let minToastTimer = null;
  const minResolvedCache = new WeakMap();

  function ensureMinimalAnchor() {
    if (minHost && minShadow && minBtn) return;
    minHost = document.createElement('hmdm-anchor');
    minHost.style.cssText = [
      'all: initial',
      'position: absolute',
      'inset-block-start: 10px',
      'inset-inline-end: 10px',
      'z-index: 2147483640',
      'pointer-events: auto',
      'display: none',
    ].join(';');
    minShadow = minHost.attachShadow({ mode: 'closed' });

    minBtn = document.createElement('button');
    minBtn.type = 'button';
    minBtn.setAttribute('aria-label', (STRINGS[uiLang] || STRINGS.en).download);
    minBtn.title = (STRINGS[uiLang] || STRINGS.en).download;
    minBtn.style.cssText = [
      'all: initial',
      'width: 34px',
      'height: 34px',
      'border-radius: 9999px',
      'display: inline-flex',
      'align-items: center',
      'justify-content: center',
      'background: rgba(15, 17, 23, 0.56)',
      'border: 1px solid rgba(255, 255, 255, 0.22)',
      'backdrop-filter: blur(6px)',
      '-webkit-backdrop-filter: blur(6px)',
      'color: #ffffff',
      'cursor: pointer',
      'box-shadow: 0 2px 10px rgba(0, 0, 0, 0.35)',
      'transition: background 140ms ease, transform 120ms ease, border-color 140ms ease',
    ].join(';');

    const setArrowIcon = (kind) => {
      if (kind === 'done') {
        minBtn.innerHTML =
          '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#4ade80" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"><path d="M5 13l4 4L19 7"/></svg>';
      } else if (kind === 'spin') {
        minBtn.innerHTML =
          '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#8c9cff" stroke-width="2.4" stroke-linecap="round"><path d="M12 3a9 9 0 0 1 9 9"/></svg>';
      } else if (kind === 'err') {
        minBtn.innerHTML =
          '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#f87171" stroke-width="2.6" stroke-linecap="round"><path d="M12 8v5M12 16.5v.5"/></svg>';
      } else {
        minBtn.innerHTML =
          '<svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2.3" stroke-linecap="round" stroke-linejoin="round"><path d="M12 4v11"/><path d="M7 11l5 5 5-5"/><path d="M5 20h14"/></svg>';
      }
    };
    minBtn.__setIcon = setArrowIcon;
    setArrowIcon('idle');

    minToast = document.createElement('div');
    minToast.style.cssText = [
      'display: none',
      'position: absolute',
      'inset-block-start: 40px',
      'inset-inline-end: 0',
      'max-width: 240px',
      'padding: 5px 9px',
      'border-radius: 6px',
      'background: rgba(15, 17, 23, 0.92)',
      'border: 1px solid rgba(255, 255, 255, 0.16)',
      'color: #eef0f6',
      'font-family: "Segoe UI", Tahoma, Arial, sans-serif',
      'font-size: 11px',
      'line-height: 1.35',
      'white-space: nowrap',
      'box-shadow: 0 6px 18px rgba(0,0,0,0.45)',
    ].join(';');

    minBtn.addEventListener('mouseenter', () => {
      minBtn.style.background = 'rgba(15, 17, 23, 0.84)';
      minBtn.style.borderColor = 'rgba(140, 156, 255, 0.72)';
      minBtn.style.transform = 'scale(1.06)';
    });
    minBtn.addEventListener('mouseleave', () => {
      minBtn.style.background = 'rgba(15, 17, 23, 0.56)';
      minBtn.style.borderColor = 'rgba(255, 255, 255, 0.22)';
      minBtn.style.transform = 'scale(1)';
    });

    const swallow = (e) => {
      e.preventDefault();
      e.stopPropagation();
      if (typeof e.stopImmediatePropagation === 'function') e.stopImmediatePropagation();
    };
    minBtn.addEventListener('pointerdown', swallow);
    minBtn.addEventListener('dblclick', swallow);
    minBtn.addEventListener('click', (e) => {
      swallow(e);
      void handleMinimalAnchorClick();
    });

    minShadow.appendChild(minBtn);
    minShadow.appendChild(minToast);
  }

  function showMinimalToast(text, tone) {
    if (!minToast) return;
    if (minToastTimer) clearTimeout(minToastTimer);
    minToast.textContent = text;
    minToast.dir = uiLang === 'ar' ? 'rtl' : 'ltr';
    minToast.style.color = tone === 'done' ? '#4ade80' : tone === 'error' ? '#fca5a5' : '#eef0f6';
    minToast.style.display = 'block';
    minToastTimer = setTimeout(() => {
      if (minToast) minToast.style.display = 'none';
    }, 2600);
  }

  function closestAcrossShadow(target, event, selector) {
    if (target && typeof target.closest === 'function') {
      const hit = target.closest(selector);
      if (hit) return hit;
    }
    if (event && typeof event.composedPath === 'function') {
      const path = event.composedPath();
      for (const node of path) {
        if (node && node.nodeType === 1 && typeof node.matches === 'function') {
          try {
            if (node.matches(selector)) return node;
          } catch (_) {}
        }
      }
    }
    return null;
  }

  function isWhatsAppStatusViewer(el) {
    if (!isWhatsAppSite || !el || typeof el.querySelectorAll !== 'function') return false;
    const rect = el.getBoundingClientRect();
    if (rect.width < window.innerWidth * 0.55 || rect.height < window.innerHeight * 0.55) {
      return false;
    }
    if (el.querySelector('[role="progressbar"], [data-testid*="status-progress"], [data-testid*="status-v3"]')) {
      return true;
    }
    // Heuristic for Status/Story top segmented progress bars
    const topBars = Array.from(el.querySelectorAll('div, span')).filter((n) => {
      if (minHost && minHost.contains(n)) return false;
      const r = n.getBoundingClientRect();
      return (
        r.height >= 1 &&
        r.height <= 8 &&
        r.width >= 40 &&
        r.top - rect.top >= 0 &&
        r.top - rect.top <= 48
      );
    });
    if (topBars.length >= 2) return true;

    // Or a compact horizontal top-controls row (menu / mute / pause) under the progress bar
    const rowBtns = Array.from(el.querySelectorAll('button, [role="button"], a[role="button"]')).filter((b) => {
      if (minHost && minHost.contains(b)) return false;
      const r = b.getBoundingClientRect();
      const topRel = r.top - rect.top;
      return r.width >= 18 && r.width <= 56 && r.height >= 18 && r.height <= 56 && topRel >= 12 && topRel <= 130;
    });
    return rowBtns.length >= 2;
  }

  function findMinimalContainer(target, event) {
    if (!target) return null;
    if (minHost && (target === minHost || (typeof minHost.contains === 'function' && minHost.contains(target)))) {
      return minActiveContainer;
    }
    const c = (sel) => closestAcrossShadow(target, event, sel);

    if (minimalSiteKey === 'instagram') {
      const article = c('article');
      if (article) return article;
      const dialog = c('[role="dialog"]');
      if (dialog) return dialog;
      const sec = c('section');
      if (sec) {
        const r = sec.getBoundingClientRect();
        if (r.width >= 240 && r.height >= 260) return sec;
      }
      const media = c('video, img');
      return media ? media.parentElement : null;
    }

    if (minimalSiteKey === 'whatsapp') {
      const viewer = c('[data-animate-media-viewer], [data-testid="media-viewer"], [data-testid="status-v3-viewer"], [role="dialog"]');
      if (viewer && isWhatsAppStatusViewer(viewer)) return viewer;
      const media = c('video, img');
      if (media && (isVideoEligible(media) || isImageEligible(media))) {
        return media.parentElement || media;
      }
      if (viewer) return viewer;
      return null;
    }

    if (minimalSiteKey === 'facebook') {
      const el = c('[role="dialog"], [data-pagelet*="Reel"], [role="article"], article');
      if (el) return el;
      const media = c('video, img');
      return media ? media.parentElement : null;
    }

    if (minimalSiteKey === 'threads') {
      const el = c('[data-pressable-container="true"], [role="dialog"], article');
      if (el) return el;
      const media = c('video, img');
      return media ? media.parentElement : null;
    }

    if (minimalSiteKey === 'x') {
      const el = c('[data-testid="tweetPhoto"], [data-testid="videoPlayer"], [role="dialog"], article[data-testid="tweet"]');
      if (el) return el;
      const media = c('video, img');
      return media ? media.parentElement : null;
    }

    if (minimalSiteKey === 'tiktok') {
      const el = c('[class*="DivVideoContainer"], [class*="VideoWrapper"], [data-e2e="browse-video"], [data-e2e="recommend-list-item-container"], [role="dialog"], article');
      if (el) return el;
      const media = c('video, img');
      return media ? media.parentElement : null;
    }

    if (minimalSiteKey === 'telegram') {
      const el = c('.media-viewer-whole, #MediaViewer, .MediaViewer, [class*="MediaViewer"], [role="dialog"], .media-container, .attachment');
      if (el) return el;
      const media = c('video, img');
      return media ? media.parentElement : null;
    }

    if (minimalSiteKey === 'pinterest') {
      const el = c('[data-test-id="closeup-body-image-container"], [data-test-id="closeup-image"], [data-test-id="pinWrapper"], [data-test-id="pin"], [role="listitem"]');
      if (el) return el;
      const media = c('video, img');
      return media ? media.parentElement : null;
    }

    if (minimalSiteKey === 'reddit') {
      const el = c('shreddit-media-lightbox, gallery-carousel, shreddit-player, shreddit-post, [data-testid="post-container"], [role="dialog"], article');
      if (el) return el;
      const media = c('video, img');
      return media ? media.parentElement : null;
    }

    const media = c('video, img');
    return media ? media.parentElement : null;
  }

  function getClippingFrame(container) {
    if (!container || typeof container.querySelector !== 'function') return null;
    if (isWhatsAppSite && isWhatsAppStatusViewer(container)) {
      return container;
    }
    // Prefer the largest visible media element inside the container, then climb to its overflow:hidden clipping frame.
    const candidates = Array.from(container.querySelectorAll('video, img')).filter((el) => {
      const r = el.getBoundingClientRect();
      if (r.width < 180 || r.height < 160) return false;
      if (r.bottom <= 0 || r.right <= 0 || r.top >= window.innerHeight || r.left >= window.innerWidth) return false;
      if (el.tagName === 'IMG' && !isImageEligible(el)) return false;
      return true;
    });
    if (candidates.length === 0) return null;

    // Pick the element whose center is most visible inside viewport (avoids clipped carousel Slide 2).
    const bestMedia = candidates
      .map((el) => {
        const r = el.getBoundingClientRect();
        const cx = r.left + r.width / 2;
        const cy = r.top + r.height / 2;
        const inView = cx >= 0 && cx <= window.innerWidth && cy >= 0 && cy <= window.innerHeight;
        return { el, area: r.width * r.height, inView };
      })
      .sort((a, b) => (Number(b.inView) - Number(a.inView)) || (b.area - a.area))[0].el;

    let frame = bestMedia.parentElement;
    while (frame && frame !== container && frame !== document.body) {
      try {
        const st = window.getComputedStyle(frame);
        const r = frame.getBoundingClientRect();
        if (
          r.width >= 180 &&
          r.height >= 160 &&
          (st.overflow === 'hidden' || st.overflowX === 'hidden' || st.overflow === 'clip')
        ) {
          return frame;
        }
      } catch (_) {}
      frame = frame.parentElement;
    }
    return bestMedia.parentElement || container;
  }

  function rectsOverlapWithMargin(a, b, margin) {
    return !(
      a.right + margin <= b.left ||
      a.left - margin >= b.right ||
      a.bottom + margin <= b.top ||
      a.top - margin >= b.bottom
    );
  }

  function collectFrameObstacles(container, frame, fRect) {
    const sel =
      'button, [role="button"], a[role="button"], [data-test-id*="Save"], [data-test-id*="save"], [data-testid*="close"], [class*="counter"]';
    const seen = new Set();
    const out = [];
    const roots = [frame];
    if (container && container !== frame && (minimalSiteKey === 'telegram' || minimalSiteKey === 'facebook' || minimalSiteKey === 'x' || minimalSiteKey === 'reddit' || minimalSiteKey === 'pinterest')) {
      roots.push(container);
    }
    for (const root of roots) {
      let nodes = [];
      try {
        nodes = Array.from(root.querySelectorAll(sel));
      } catch (_) {}
      for (const n of nodes) {
        if (seen.has(n)) continue;
        seen.add(n);
        if (minHost && (n === minHost || minHost.contains(n))) continue;
        const r = n.getBoundingClientRect();
        if (r.width <= 0 || r.height <= 0) continue;
        if (r.width > fRect.width * 0.65 || r.height > fRect.height * 0.65) continue;
        if (r.bottom <= fRect.top || r.top >= fRect.bottom || r.right <= fRect.left || r.left >= fRect.right) {
          continue;
        }
        out.push({
          left: r.left - fRect.left,
          top: r.top - fRect.top,
          right: r.right - fRect.left,
          bottom: r.bottom - fRect.top,
          width: r.width,
          height: r.height,
        });
      }
    }
    return out;
  }

  function computeWhatsAppStatusPosition(container, fRect) {
    const btns = Array.from(container.querySelectorAll('button, [role="button"], a[role="button"]'))
      .filter((b) => {
        if (minHost && minHost.contains(b)) return false;
        const r = b.getBoundingClientRect();
        const topRel = r.top - fRect.top;
        return r.width >= 18 && r.width <= 56 && r.height >= 18 && r.height <= 56 && topRel >= 12 && topRel <= 130;
      })
      .map((b) => {
        const r = b.getBoundingClientRect();
        return {
          left: r.left,
          right: r.right,
          top: r.top,
          bottom: r.bottom,
          cx: r.left + r.width / 2,
          cy: r.top + r.height / 2,
        };
      });

    if (btns.length === 0) {
      return { mode: 'physical', top: 44, left: Math.max(8, Math.round(fRect.width - 44)) };
    }

    // Group buttons into horizontal rows (within ±18px centerY)
    const clusters = [];
    for (const btn of btns) {
      let group = clusters.find((g) => Math.abs(g.cy - btn.cy) <= 18);
      if (!group) {
        group = { items: [], cy: btn.cy };
        clusters.push(group);
      }
      group.items.push(btn);
      group.cy = group.items.reduce((sum, x) => sum + x.cy, 0) / group.items.length;
    }
    // Prefer the top-most row with >= 2 icons (e.g. [⋮][🔊][⏸]), else top-most cluster
    clusters.sort((a, b) => {
      const aMulti = a.items.length >= 2 ? 0 : 1;
      const bMulti = b.items.length >= 2 ? 0 : 1;
      if (aMulti !== bMulti) return aMulti - bMulti;
      return a.cy - b.cy;
    });
    const row = clusters[0];
    const clusterLeft = Math.min(...row.items.map((i) => i.left));
    const clusterRight = Math.max(...row.items.map((i) => i.right));
    const clusterCenterX = (clusterLeft + clusterRight) / 2;
    const top = Math.round(Math.max(8, Math.min(fRect.height - 42, row.cy - fRect.top - 17)));

    const onLeftHalf = clusterCenterX < fRect.left + fRect.width / 2;
    let left;
    if (onLeftHalf) {
      // Arabic RTL: [⋮] [🔊] [⏸] on the left side -> sit ~10px to the left of ⋮; fallback right of ⏸ if tight
      if (clusterLeft - fRect.left >= 50) {
        left = Math.round(clusterLeft - fRect.left - 44);
      } else {
        left = Math.round(clusterRight - fRect.left + 10);
      }
    } else {
      // English LTR: [⏸] [🔊] [⋮] on the right side -> sit ~10px to the right of ⋮; fallback left of ⏸ if tight
      if (fRect.right - clusterRight >= 50) {
        left = Math.round(clusterRight - fRect.left + 10);
      } else {
        left = Math.round(clusterLeft - fRect.left - 44);
      }
    }
    left = Math.max(8, Math.min(Math.round(fRect.width - 42), left));
    return { mode: 'physical', top, left };
  }

  function computeAnchorPosition(siteKey, container, frame) {
    // Keep regular WhatsApp chat media button placement unchanged.
    if (siteKey === 'whatsapp' && !isWhatsAppStatusViewer(container)) {
      return { mode: 'logical', offsetTop: 10, offsetEnd: 10 };
    }
    const fRect = frame.getBoundingClientRect();
    if (siteKey === 'whatsapp') {
      return computeWhatsAppStatusPosition(container, fRect);
    }

    const size = 34;
    const margin = 6;
    const w = fRect.width;
    const h = fRect.height;
    const obstacles = collectFrameObstacles(container, frame, fRect);

    const clamp = (left, top) => ({
      left: Math.round(Math.max(8, Math.min(w - size - 8, left))),
      top: Math.round(Math.max(8, Math.min(h - size - 8, top))),
    });
    const isClear = (left, top) => {
      if (left < 6 || top < 6 || left + size > w - 6 || top + size > h - 6) return false;
      const cand = { left, top, right: left + size, bottom: top + size };
      return obstacles.every((o) => !rectsOverlapWithMargin(cand, o, margin));
    };

    const topRightObs = obstacles.filter(
      (o) => o.top <= 72 && o.right >= w - 280 && o.left <= w && o.width <= 180
    );
    const trClusterLeft = topRightObs.length > 0 ? Math.min(...topRightObs.map((o) => o.left)) : w - 10;
    const trClusterTop =
      topRightObs.length > 0
        ? Math.max(8, Math.min(h - size - 8, Math.round(topRightObs[0].top + topRightObs[0].height / 2 - size / 2)))
        : 10;

    const topLeftObs = obstacles.filter(
      (o) => o.top <= 72 && o.left <= 180 && o.right >= 0 && o.width <= 180
    );
    const tlClusterRight = topLeftObs.length > 0 ? Math.max(...topLeftObs.map((o) => o.right)) : 0;

    const candidates = [];
    if (siteKey === 'pinterest') {
      // Avoid Pinterest's big top-right red Save button first.
      candidates.push(clamp(12, 12));
      if (tlClusterRight > 0) candidates.push(clamp(tlClusterRight + 10, 12));
      if (topRightObs.length > 0) candidates.push(clamp(trClusterLeft - size - 10, trClusterTop));
      candidates.push(clamp(12, h - size - 12));
      candidates.push(clamp(w - size - 10, 10));
    } else {
      candidates.push(clamp(w - size - 10, 10));
      if (topRightObs.length > 0) {
        candidates.push(clamp(trClusterLeft - size - 10, trClusterTop));
        candidates.push(clamp(trClusterLeft - size - 10, 10));
      }
      candidates.push(clamp(10, 10));
      if (tlClusterRight > 0) candidates.push(clamp(tlClusterRight + 10, 10));
      candidates.push(clamp(10, h - size - 12));
      if (topRightObs.length > 0) {
        const belowTop = Math.max(...topRightObs.map((o) => o.bottom)) + 10;
        candidates.push(clamp(w - size - 10, belowTop));
      }
    }

    for (const c of candidates) {
      if (isClear(c.left, c.top)) {
        return { mode: 'physical', top: c.top, left: c.left };
      }
    }
    const fallback = candidates[0] || clamp(10, 10);
    return { mode: 'physical', top: fallback.top, left: fallback.left };
  }

  function applyMinimalAnchorPosition(container, frame) {
    if (!minHost || !frame) return;
    const fRect = frame.getBoundingClientRect();
    const pos = computeAnchorPosition(minimalSiteKey, container, frame);
    if (pos.mode === 'logical') {
      minHost.style.top = '';
      minHost.style.left = '';
      minHost.style.right = '';
      minHost.style.insetBlockStart = `${pos.offsetTop}px`;
      minHost.style.insetInlineEnd = `${pos.offsetEnd}px`;
      if (minToast) {
        minToast.style.insetInlineEnd = '0';
        minToast.style.left = '';
        minToast.style.right = '';
      }
    } else {
      minHost.style.insetBlockStart = '';
      minHost.style.insetInlineEnd = '';
      minHost.style.right = 'auto';
      minHost.style.top = `${pos.top}px`;
      minHost.style.left = `${pos.left}px`;
      if (minToast) {
        minToast.style.insetInlineEnd = '';
        if (pos.left < fRect.width / 2) {
          minToast.style.left = '0';
          minToast.style.right = 'auto';
        } else {
          minToast.style.left = 'auto';
          minToast.style.right = '0';
        }
      }
    }
  }

  function mountMinimalAnchor(container, frame) {
    if (!frame || isCurrentSiteHidden()) return;
    ensureMinimalAnchor();
    minActiveContainer = container;
    minActiveFrame = frame;
    try {
      if (window.getComputedStyle(frame).position === 'static') {
        frame.style.position = 'relative';
      }
    } catch (_) {}
    if (minHost.parentElement !== frame) {
      frame.appendChild(minHost);
    }
    applyMinimalAnchorPosition(container, frame);
    minHost.style.display = 'block';
    const dict = STRINGS[uiLang] || STRINGS.en;
    minBtn.title = dict.download;
    minBtn.setAttribute('aria-label', dict.download);
  }

  function hideMinimalAnchor() {
    if (minHost) minHost.style.display = 'none';
    minActiveFrame = null;
    minActiveContainer = null;
  }

  function pickActiveSlideInFrame(container, frame) {
    const fRect = frame.getBoundingClientRect();
    const els = Array.from(container.querySelectorAll('video, img')).filter((el) => {
      const r = el.getBoundingClientRect();
      if (r.width < 160 || r.height < 140) return false;
      const cx = r.left + r.width / 2;
      const cy = r.top + r.height / 2;
      return cx >= fRect.left - 8 && cx <= fRect.right + 8 && cy >= fRect.top - 8 && cy <= fRect.bottom + 8;
    });
    const vid = els.find((el) => el.tagName === 'VIDEO');
    if (vid) return { kind: 'video', el: vid };
    const img = els.find((el) => el.tagName === 'IMG' && isImageEligible(el));
    if (img) return { kind: 'image', el: img };
    return null;
  }

  function lookupInstagramObserver(code, storyId) {
    if (!code && !storyId) return Promise.resolve(null);
    return new Promise((resolve) => {
      const reqId = `ig_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 8)}`;
      let settled = false;
      const timer = setTimeout(() => {
        if (!settled) {
          settled = true;
          window.removeEventListener('message', onMsg);
          resolve(null);
        }
      }, 450);
      function onMsg(ev) {
        if (ev.source !== window || !ev.data || ev.data.type !== 'hmdm_ig_lookup_result') return;
        if (ev.data.reqId !== reqId) return;
        if (!settled) {
          settled = true;
          clearTimeout(timer);
          window.removeEventListener('message', onMsg);
          resolve(ev.data.item || null);
        }
      }
      window.addEventListener('message', onMsg);
      window.postMessage({ type: 'hmdm_ig_lookup', reqId, code: code || null, storyId: storyId || null }, '*');
    });
  }

  function resolveSocialPermalink(container) {
    if (!container || typeof container.querySelector !== 'function') return location.href;
    const pick = (sel) => {
      const a = container.querySelector(sel);
      if (a && a.href && /^https?:\/\//i.test(a.href)) return a.href;
      return null;
    };
    if (minimalSiteKey === 'facebook') {
      return (
        pick('a[href*="/reel/"], a[href*="/videos/"], a[href*="/watch"], a[href*="/share/v/"], a[href*="/share/r/"]') ||
        location.href
      );
    }
    if (minimalSiteKey === 'x') {
      return pick('a[href*="/status/"]') || location.href;
    }
    if (minimalSiteKey === 'tiktok') {
      return pick('a[href*="/video/"], a[href*="/photo/"]') || location.href;
    }
    if (minimalSiteKey === 'pinterest') {
      return pick('a[href*="/pin/"]') || location.href;
    }
    if (minimalSiteKey === 'reddit') {
      const post = container.closest?.('shreddit-post') || container.querySelector('shreddit-post[permalink]');
      const perma = post && typeof post.getAttribute === 'function' ? post.getAttribute('permalink') : '';
      if (perma) {
        try {
          return new URL(perma, location.origin).href;
        } catch (_) {}
      }
      return pick('a[href*="/comments/"]') || location.href;
    }
    return location.href;
  }

  async function resolveSocialImageClick(active) {
    const rules = globalThis.HmdmMediaRules;
    const dict = STRINGS[uiLang] || STRINGS.en;
    const url = resolveBestImageUrl(active.el);
    if (url && /^https?:\/\//i.test(url)) {
      const filename =
        rules && typeof rules.buildSmartMediaFilename === 'function'
          ? rules.buildSmartMediaFilename(location.href, document.title || '', url, '', 'image', new Date())
          : makeLocalFilename('image/jpeg', 'image');
      const directRes = await new Promise((resolve) => {
        chrome.runtime.sendMessage(
          {
            action: 'download_media',
            url,
            page_url: location.href,
            title: document.title || '',
            filename,
            source_kind: 'direct',
            headers: { Referer: `${location.origin}/` },
            subtitles: [],
          },
          (reply) => {
            if (chrome.runtime.lastError || !reply || !reply.ok || reply.response?.type === 'error') {
              resolve({ ok: false });
            } else {
              resolve({ ok: true, savedInHmdm: true });
            }
          }
        );
      });
      if (directRes.ok) return directRes;
    }
    const fallback = await saveImageFromTabContext(active.el, url);
    if (fallback && fallback.ok) return fallback;
    return { ok: false, error: dict.failedImage };
  }

  async function resolveSocialVideoClick(container, active) {
    const rules = globalThis.HmdmMediaRules;
    const dict = STRINGS[uiLang] || STRINGS.en;
    const videoSrc = resolveVideoSourceUrl(active.el);
    const postUrl = resolveSocialPermalink(container);

    const sendReq = (payload) =>
      new Promise((resolve) => {
        chrome.runtime.sendMessage(payload, (reply) => {
          if (chrome.runtime.lastError || !reply || !reply.ok || reply.response?.type === 'error') {
            resolve({ ok: false, error: dict.failed });
          } else {
            resolve({ ok: true, savedInHmdm: true });
          }
        });
      });

    // 1. Direct progressive http(s) video src
    if (videoSrc && /^https?:\/\//i.test(videoSrc)) {
      const filename =
        rules && typeof rules.buildSmartMediaFilename === 'function'
          ? rules.buildSmartMediaFilename(postUrl, document.title || '', videoSrc, 'video/mp4', 'video', new Date())
          : makeLocalFilename('video/mp4', 'video');
      return await sendReq({
        action: 'download_media',
        url: videoSrc,
        page_url: postUrl,
        title: document.title || '',
        filename,
        source_kind: 'direct',
        headers: { Referer: `${location.origin}/` },
        subtitles: [],
      });
    }

    // 2. Facebook /stories/: prefer newest non-DRM paired Meta stream from tabMedia
    if (minimalSiteKey === 'facebook' && location.pathname.includes('/stories/')) {
      const tabInfo = await new Promise((resolve) => {
        chrome.runtime.sendMessage({ action: 'get_tab_media' }, (res) => {
          if (chrome.runtime.lastError) resolve({ ok: false });
          else resolve(res || { ok: false });
        });
      });
      const hit = (Array.isArray(tabInfo?.media) ? tabInfo.media : []).find((m) => m && !m.isDrm && m.url);
      if (hit) {
        const filename =
          rules && typeof rules.buildSmartMediaFilename === 'function'
            ? rules.buildSmartMediaFilename(postUrl, document.title || '', hit.url, 'video/mp4', 'video', new Date())
            : makeLocalFilename('video/mp4', 'video');
        return await sendReq({
          action: 'download_media',
          url: hit.url,
          audio_url: hit.audioUrl || null,
          page_url: postUrl,
          title: document.title || '',
          filename,
          source_kind: hit.kind || 'direct',
          headers: Object.assign({ Referer: `${location.origin}/` }, hit.headers || {}),
          subtitles: hit.subtitles || [],
        });
      }
    }

    // 3. Per-site permalink (routes through HMDM's video engine cleanly)
    if (postUrl && /^https?:\/\//i.test(postUrl)) {
      const res = await sendReq({
        action: 'download_media',
        url: postUrl,
        page_url: postUrl,
        title: document.title || '',
        source_kind: null,
        headers: { Referer: `${location.origin}/` },
        subtitles: [],
      });
      if (res.ok) return res;
    }

    // 4. Fallback: newest non-DRM tabMedia manifest/stream
    const tabInfo = await new Promise((resolve) => {
      chrome.runtime.sendMessage({ action: 'get_tab_media' }, (res) => {
        if (chrome.runtime.lastError) resolve({ ok: false });
        else resolve(res || { ok: false });
      });
    });
    const fallbackMedia = (Array.isArray(tabInfo?.media) ? tabInfo.media : []).find((m) => m && !m.isDrm && m.url);
    if (fallbackMedia) {
      return await sendReq({
        action: 'download_media',
        url: fallbackMedia.url,
        audio_url: fallbackMedia.audioUrl || null,
        page_url: postUrl || location.href,
        title: document.title || '',
        source_kind: fallbackMedia.kind || null,
        headers: Object.assign({ Referer: `${location.origin}/` }, fallbackMedia.headers || {}),
        subtitles: fallbackMedia.subtitles || [],
      });
    }
    return { ok: false, error: dict.failed };
  }

  async function resolveInstagramClick(container, frame, active) {
    const rules = globalThis.HmdmMediaRules;
    const dict = STRINGS[uiLang] || STRINGS.en;

    if (active.kind === 'image') {
      const url = resolveBestImageUrl(active.el);
      if (!url || !url.startsWith('http')) return { ok: false, error: dict.failedImage };
      const filename =
        rules && typeof rules.buildSmartMediaFilename === 'function'
          ? rules.buildSmartMediaFilename(location.href, document.title || '', url, '', 'image', new Date())
          : makeLocalFilename('image/jpeg', 'image');
      return await new Promise((resolve) => {
        chrome.runtime.sendMessage(
          {
            action: 'download_media',
            url,
            page_url: location.href,
            title: document.title || '',
            filename,
            source_kind: 'direct',
            headers: { Referer: `${location.origin}/` },
            subtitles: [],
          },
          (reply) => {
            if (chrome.runtime.lastError || !reply || !reply.ok || reply.response?.type === 'error') {
              resolve({ ok: false, error: dict.failedImage });
            } else {
              resolve({ ok: true, savedInHmdm: true });
            }
          }
        );
      });
    }

    // Video: element-first via shortcode/storyId + ig_observer.js progressive video_versions[0].url
    let postHref = location.href;
    const postLink = container && container.querySelector ? container.querySelector('a[href*="/p/"], a[href*="/reel/"], a[href*="/reels/"], a[href*="/post/"]') : null;
    if (postLink && postLink.href) postHref = postLink.href;
    const parsedCode =
      rules && typeof rules.extractInstagramShortcode === 'function'
        ? rules.extractInstagramShortcode(postHref) || rules.extractInstagramShortcode(location.href)
        : null;
    const obsItem = parsedCode
      ? await lookupInstagramObserver(parsedCode.code, parsedCode.storyId)
      : null;

    let videoUrl = null;
    if (obsItem) {
      if (Array.isArray(obsItem.carousel) && obsItem.carousel.length > 0) {
        const hit = obsItem.carousel.find((s) => s && s.videoUrl);
        if (hit) videoUrl = hit.videoUrl;
      }
      if (!videoUrl && obsItem.videoUrl) videoUrl = obsItem.videoUrl;
    }

    if (!videoUrl) {
      const directSrc = resolveVideoSourceUrl(active.el);
      if (directSrc && /^https?:\/\//i.test(directSrc)) {
        videoUrl = directSrc;
      }
    }

    if (videoUrl) {
      minResolvedCache.set(container, { url: videoUrl });
      const filename =
        rules && typeof rules.buildSmartMediaFilename === 'function'
          ? rules.buildSmartMediaFilename(postHref, document.title || '', videoUrl, 'video/mp4', 'video', new Date())
          : makeLocalFilename('video/mp4', 'video');
      return await new Promise((resolve) => {
        chrome.runtime.sendMessage(
          {
            action: 'download_media',
            url: videoUrl,
            page_url: postHref,
            title: document.title || '',
            filename,
            source_kind: 'direct',
            headers: { Referer: `${location.origin}/` },
            subtitles: [],
          },
          (reply) => {
            if (chrome.runtime.lastError || !reply || !reply.ok || reply.response?.type === 'error') {
              resolve({ ok: false, error: dict.failed });
            } else {
              resolve({ ok: true, savedInHmdm: true });
            }
          }
        );
      });
    }

    // Strict fallback: ONLY match tabMedia by efg assetId / storyId — never download random older clips.
    const tabInfo = await new Promise((resolve) => {
      chrome.runtime.sendMessage({ action: 'get_tab_media' }, (res) => {
        if (chrome.runtime.lastError) resolve({ ok: false });
        else resolve(res || { ok: false });
      });
    });
    const list = Array.isArray(tabInfo?.media) ? tabInfo.media : [];
    const exactMatch = parsedCode?.storyId
      ? list.find((m) => m && !m.isDrm && m.assetId && String(m.assetId) === String(parsedCode.storyId))
      : null;
    if (exactMatch && exactMatch.url) {
      const filename =
        rules && typeof rules.buildSmartMediaFilename === 'function'
          ? rules.buildSmartMediaFilename(postHref, document.title || '', exactMatch.url, 'video/mp4', 'video', new Date())
          : makeLocalFilename('video/mp4', 'video');
      return await new Promise((resolve) => {
        chrome.runtime.sendMessage(
          {
            action: 'download_media',
            url: exactMatch.url,
            audio_url: exactMatch.audioUrl || null,
            page_url: postHref,
            title: document.title || '',
            filename,
            source_kind: exactMatch.kind || 'direct',
            headers: Object.assign({ Referer: `${location.origin}/` }, exactMatch.headers || {}),
            subtitles: exactMatch.subtitles || [],
          },
          (reply) => {
            if (chrome.runtime.lastError || !reply || !reply.ok || reply.response?.type === 'error') {
              resolve({ ok: false, error: dict.failed });
            } else {
              resolve({ ok: true, savedInHmdm: true });
            }
          }
        );
      });
    }

    return { ok: false, error: dict.igUnresolved };
  }

  async function handleMinimalAnchorClick() {
    if (minBusy || !minActiveContainer || !minActiveFrame) return;
    minBusy = true;
    const dict = STRINGS[uiLang] || STRINGS.en;
    minBtn.__setIcon('spin');
    try {
      const active = pickActiveSlideInFrame(minActiveContainer, minActiveFrame);
      if (!active) {
        minBtn.__setIcon('err');
        showMinimalToast(dict.igUnresolved, 'error');
        return;
      }

      let res;
      if (isInstagramSite || isThreadsSite) {
        res = await resolveInstagramClick(minActiveContainer, minActiveFrame, active);
      } else if (isEncryptedMinimalHost) {
        if (active.kind === 'image') {
          res = await saveImageFromTabContext(active.el, resolveBestImageUrl(active.el));
        } else {
          const videoSrc = resolveVideoSourceUrl(active.el);
          const saved = await tryInTabDirectSave(videoSrc, 'video');
          if (saved.ok) {
            res = await sendBlobToHmdm(saved.blob, saved.filename, saved.mimeType, 'video', (txt, tone) => {
              showMinimalToast(txt, tone);
            });
          } else {
            res = { ok: false, error: dict.encryptedFallback };
          }
        }
      } else if (active.kind === 'image') {
        res = await resolveSocialImageClick(active);
      } else {
        res = await resolveSocialVideoClick(minActiveContainer, active);
      }

      if (res && res.ok) {
        minBtn.__setIcon('done');
        const msg = res.savedInHmdmFolder
          ? dict.savedInFallbackFolder
          : active.kind === 'image'
            ? (res.savedInHmdm ? dict.savedImageInHmdm : dict.savedImageLocal)
            : (res.savedInHmdm ? dict.savedInHmdm : dict.savedLocal);
        showMinimalToast(msg, 'done');
      } else {
        minBtn.__setIcon('err');
        showMinimalToast((res && res.error) || dict.encryptedFallback, 'error');
      }
    } catch (_) {
      minBtn.__setIcon('err');
      showMinimalToast(dict.failed, 'error');
    } finally {
      setTimeout(() => {
        minBusy = false;
        if (minBtn) minBtn.__setIcon('idle');
      }, 1500);
    }
  }

  function evaluateCapsuleHover(event) {
    syncSpaNavigation();
    if (isMinimalSite) return;
    if (isCurrentSiteHidden() || isCurrentPageSafetyBlocked()) {
      hidePopoverSafe();
      return;
    }

    const t = event && event.target;
    const path = event && typeof event.composedPath === 'function' ? event.composedPath() : null;
    if (
      hostEl &&
      (t === hostEl || (typeof hostEl.contains === 'function' && hostEl.contains(t)) || (path && path.includes(hostEl)))
    ) {
      pointerInsidePill = true;
      clearHideTimers();
      return;
    }

    pointerInsidePill = false;
    if (helpOpen || qualityOpen || busy) return;

    const x = event.clientX;
    const y = event.clientY;
    const pillVisible = Boolean(pillWrap && pillWrap.style.display !== 'none');

    // Element-anchored lookup (videos first, then images)
    let hitVideo = closestAcrossShadow(t, event, 'video');
    if (hitVideo) {
      bindVideo(hitVideo);
      if (!isVideoEligible(hitVideo)) hitVideo = null;
    }
    if (!hitVideo) {
      const videos = document.querySelectorAll('video');
      for (const v of videos) {
        bindVideo(v);
        if (!isVideoEligible(v)) continue;
        if (isPointInRect(x, y, v.getBoundingClientRect())) {
          hitVideo = v;
          break;
        }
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
      // Stability lock: do not re-anchor or flicker when cursor moves inside the already-anchored video.
      if (pillVisible && activeMediaKind === 'video' && activeVideo === hitVideo) {
        return;
      }
      positionForTarget(hitVideo, 'video');
      scheduleProbePrewarm(hitVideo);
      if (!hitVideo.paused) {
        scheduleInactivityAutoHide(2400);
      }
      return;
    }

    let hitImage = closestAcrossShadow(t, event, 'img');
    if (hitImage && !isImageEligible(hitImage)) hitImage = null;
    if (!hitImage) {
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
      if (pillVisible && activeMediaKind === 'image' && activeImage === hitImage) {
        return;
      }
      positionForTarget(hitImage, 'image');
      return;
    }

    if (pillVisible) {
      // Keep anchored when moving across overlaid player controls/subtitles inside active media rect.
      const currentEl = activeMediaKind === 'image' ? activeImage : activeVideo;
      if (currentEl && currentEl.isConnected && isPointInRect(x, y, currentEl.getBoundingClientRect())) {
        if (hideTimeout) {
          clearTimeout(hideTimeout);
          hideTimeout = null;
        }
        return;
      }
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
        if (isCurrentSiteHidden() || isCurrentPageSafetyBlocked()) return;
        const key = videoIdentityKey(video);
        if (dismissedForKey === key || downloadedForKey === key) return;
        if (!isVideoEligible(video)) return;
        if (isMinimalSite) {
          const container = findMinimalContainer(video, null);
          const frame = container ? getClippingFrame(container) : null;
          if (container && frame) mountMinimalAnchor(container, frame);
          return;
        }
        activeVideo = video;
        positionForVideo(video);
        scheduleProbePrewarm(video);
        scheduleInactivityAutoHide(2600);
      },
      { passive: true }
    );
  }

  function scanVideos() {
    syncSpaNavigation();
    if (isCurrentPageSafetyBlocked()) {
      hidePopoverSafe();
      if (typeof hideMinimalAnchor === 'function') hideMinimalAnchor();
      return;
    }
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
  function syncSiteRulesFromBackground() {
    if (!chrome.runtime || typeof chrome.runtime.sendMessage !== 'function') return;
    try {
      chrome.runtime.sendMessage({ action: 'get_site_rules' }, (res) => {
        void chrome.runtime.lastError;
        if (res && res.ok && Array.isArray(res.rules)) {
          siteRules = res.rules;
          if (isCurrentSiteHidden()) {
            hidePopoverSafe();
            if (typeof hideMinimalAnchor === 'function') hideMinimalAnchor();
          }
        }
      });
    } catch (_) {}
  }

  syncSiteRulesFromBackground();

  if (chrome.storage && chrome.storage.onChanged) {
    chrome.storage.onChanged.addListener((changes, area) => {
      if (area === 'session') {
        if (changes[SITE_RULES_KEY]) {
          siteRules = Array.isArray(changes[SITE_RULES_KEY].newValue)
            ? changes[SITE_RULES_KEY].newValue
            : [];
          if (isCurrentSiteHidden()) {
            hidePopoverSafe();
            if (typeof hideMinimalAnchor === 'function') hideMinimalAnchor();
          }
        }
        return;
      }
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

  if (isMinimalSite) {
    document.addEventListener(
      'pointerover',
      (e) => {
        syncSpaNavigation();
        if (isCurrentSiteHidden() || isCurrentPageSafetyBlocked() || minBusy) return;
        const t = e.target;
        if (minHost && (t === minHost || minHost.contains(t))) return;
        const container = findMinimalContainer(t, e);
        if (!container) return;
        const frame = getClippingFrame(container);
        if (!frame) return;
        mountMinimalAnchor(container, frame);
      },
      { passive: true, capture: true }
    );
  } else {
    document.addEventListener(
      'pointerover',
      (e) => {
        evaluateCapsuleHover(e);
      },
      { passive: true, capture: true }
    );
  }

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
    if (isCurrentPageSafetyBlocked()) return [];
    const raw = [];
    const safety = globalThis.HmdmSafetyRules;
    const anchors = document.querySelectorAll('a[href]');
    for (const a of anchors) {
      const href = a.getAttribute('href') || a.href || '';
      if (safety && typeof safety.isBlockedSafetyHost === 'function' && safety.isBlockedSafetyHost(href).blocked) {
        continue;
      }
      raw.push({
        url: href,
        text: a.innerText || a.textContent || a.title || '',
        tag: 'a',
      });
    }
    const images = document.querySelectorAll('img[src]');
    for (const img of images) {
      const imgUrl = img.currentSrc || img.getAttribute('src') || img.src || '';
      if (isGoogleSafeSearchBlurredImg(img, imgUrl)) continue;
      if (safety && typeof safety.isBlockedSafetyHost === 'function' && safety.isBlockedSafetyHost(imgUrl).blocked) {
        continue;
      }
      raw.push({
        url: imgUrl,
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
        if (isCurrentPageSafetyBlocked()) {
          sendResponse({ ok: false, blocked: true, error: 'Blocked by HMDM Content Safety Shield' });
          return false;
        }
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
      if (isCurrentPageSafetyBlocked()) {
        sendResponse({ ok: false, blocked: true, error: 'Blocked by HMDM Content Safety Shield' });
        return false;
      }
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
