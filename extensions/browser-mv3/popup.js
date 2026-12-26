const STRINGS = {
  en: {
    brandSub: 'Desktop Integration',
    settingsTitle: 'Settings',
    labelLanguage: 'Language',
    labelTheme: 'Theme',
    connectBtn: 'Connect to HMDM',
    pingBtn: 'Quick Ping',
    connecting: 'Connecting to desktop app...',
    pinging: 'Checking connection...',
    ready: 'Ready to verify desktop link.',
    connectedOk: 'Connected to desktop app.',
    pingOk: 'Desktop app responded.',
    failed: 'Connection failed.',
    reloadHint: "Extension worker reloaded — click Reload on your browser's extensions page and retry.",
    bridgeFixHint: 'Open HMDM -> Options -> Browser -> Check & Fix All.',
    detailsSummary: 'Technical details',
    mediaHeading: 'Detected Media',
    mediaEmpty: 'No video streams captured on this tab yet.',
    mediaDownloadBtn: 'Download',
    qualitiesBtn: 'Qualities ▾',
    qualitiesLoading: 'Checking available qualities...',
    qualitiesEmpty: 'No separate qualities found.',
    qualitiesError: 'Could not probe qualities. Is HMDM open?',
    moreOptionsBtn: 'More options in HMDM...',
    grabLinksBtn: 'Grab all links on page',
    grabbingLinks: 'Collecting links from page...',
    grabLinksOk: 'Sent links to HMDM.',
    grabLinksEmpty: 'No downloadable links found on this page.',
    mediaQueuedOk: 'Queued download in HMDM.',
    mediaSavedInHmdm: 'Saved directly in HMDM.',
    mediaSavedLocal: 'Saved video directly from tab.',
    mediaPageBtn: 'Download Page Video',
    imagesHeading: 'Page Photos',
    downloadImageBtn: 'Download Photo',
    drmBlockedMsg: 'This stream is DRM-protected and cannot be downloaded.',
    safetyBlockedTitle: 'Content Safety Shield Active',
    safetyBlockedMsg:
      'Downloads are blocked on this site by HMDM\'s always-on Content Safety Shield (+18, Gambling, Malware & Phishing).',
    interceptLabel: 'Capture browser file downloads',
    unhideSiteBtn: 'Re-enable floating button on this site',
    themeAuto: 'Auto',
    themeDaylight: 'Daylight',
    themeGraphite: 'Graphite',
    statusMap: {
      connected: 'Status: Connected',
      connecting: 'Status: Connecting',
      disconnected: 'Status: Disconnected',
      error: 'Status: Error',
      idle: 'Status: Standby',
      unavailable: 'Status: Unavailable',
    },
    detailMap: {
      'com.hmdm.host': 'com.hmdm.host',
      'Port opened': 'Port opened',
      'Native host disconnected': 'Native host disconnected',
      'Failed to open Native Messaging port': 'Failed to open Native Messaging port',
      ok: 'Connected',
    },
  },
  ar: {
    brandSub: 'التكامل مع التطبيق',
    settingsTitle: 'الإعدادات',
    labelLanguage: 'اللغة',
    labelTheme: 'الثيم',
    connectBtn: 'الاتصال بالبرنامج',
    pingBtn: 'فحص سريع',
    connecting: 'جاري الاتصال بالبرنامج...',
    pinging: 'جاري فحص الاتصال...',
    ready: 'جاهز لاختبار الاتصال بالتطبيق.',
    connectedOk: 'تم الاتصال بالتطبيق بنجاح.',
    pingOk: 'التطبيق يعمل ويستجيب.',
    failed: 'تعذر الاتصال بالتطبيق.',
    reloadHint: 'انقطع منفذ الإضافة — اضغط تحديث (Reload) من صفحة الإضافات في المتصفح وحاول مرة أخرى.',
    bridgeFixHint: 'افتح HMDM -> الإعدادات -> المتصفح -> فحص وإصلاح الكل.',
    detailsSummary: 'تفاصيل تقنية',
    mediaHeading: 'الوسائط المكتشفة',
    mediaEmpty: 'لم يتم التقاط بث فيديو في هذا التبويب بعد.',
    mediaDownloadBtn: 'تحميل',
    qualitiesBtn: 'الجودات ▾',
    qualitiesLoading: 'جاري فحص الجودات المتاحة...',
    qualitiesEmpty: 'لم يتم العثور على جودات إضافية.',
    qualitiesError: 'تعذر فحص الجودات. تأكد أن برنامج HMDM يعمل.',
    moreOptionsBtn: 'خيارات أكثر في HMDM...',
    grabLinksBtn: 'جلب كل الروابط في الصفحة',
    grabbingLinks: 'جاري جمع الروابط من الصفحة...',
    grabLinksOk: 'تم إرسال الروابط إلى HMDM.',
    grabLinksEmpty: 'لم يتم العثور على روابط في هذه الصفحة.',
    mediaQueuedOk: 'تم إرسال التحميل إلى HMDM بنجاح.',
    mediaSavedInHmdm: 'تم الحفظ داخل HMDM بنجاح.',
    mediaSavedLocal: 'تم حفظ الفيديو مباشرة من المتصفح.',
    mediaPageBtn: 'تحميل فيديو الصفحة',
    imagesHeading: 'صور الصفحة',
    downloadImageBtn: 'تحميل الصورة',
    drmBlockedMsg: 'هذا البث محمي بتقنية DRM ولا يمكن تحميله.',
    safetyBlockedTitle: 'درع الأمان المدمج مفعّل',
    safetyBlockedMsg:
      'تم حظر التحميل من هذا الموقع تلقائيًا بواسطة درع الأمان المدمج في HMDM (محتوى +18 أو مقامرة أو برمجيات خبيثة/تصيّد).',
    interceptLabel: 'التقاط تحميلات المتصفح تلقائيًا',
    unhideSiteBtn: 'إظهار الزر العائم في هذا الموقع',
    themeAuto: 'تلقائي',
    themeDaylight: 'نهاري',
    themeGraphite: 'داكن',
    statusMap: {
      connected: 'الحالة: متصل',
      connecting: 'الحالة: جاري الاتصال',
      disconnected: 'الحالة: غير متصل',
      error: 'الحالة: خطأ',
      idle: 'الحالة: في وضع الاستعداد',
      unavailable: 'الحالة: غير متاح',
    },
    detailMap: {
      'com.hmdm.host': 'com.hmdm.host',
      'Port opened': 'تم فتح قناة الاتصال',
      'Native host disconnected': 'انقطع الاتصال بالتطبيق',
      'Failed to open Native Messaging port': 'تعذر فتح قناة الاتصال',
      ok: 'متصل',
    },
  },
};

const LANG_KEY = 'hmdmUiLang';
const THEME_KEY = 'hmdmUiTheme';
const INTERCEPT_KEY = 'hmdmInterceptDownloads';
const HIDDEN_SITES_KEY = 'hmdmHiddenSites';
const VALID_THEMES = ['auto', 'daylight', 'graphite'];

let currentLang = 'en';
let currentTheme = 'auto';
let hiddenSites = [];
let activeTabHostname = '';

const brandSub = document.getElementById('brandSub');
const gearMenuWrap = document.getElementById('gearMenuWrap');
const settingsToggle = document.getElementById('settingsToggle');
const settingsPanel = document.getElementById('settingsPanel');
const labelLanguage = document.getElementById('labelLanguage');
const labelTheme = document.getElementById('labelTheme');
const langEnBtn = document.getElementById('langEn');
const langArBtn = document.getElementById('langAr');
const themeAutoBtn = document.getElementById('themeAuto');
const themeDaylightBtn = document.getElementById('themeDaylight');
const themeGraphiteBtn = document.getElementById('themeGraphite');
const statusDot = document.getElementById('statusDot');
const statusLabel = document.getElementById('statusLabel');
const statusDetail = document.getElementById('statusDetail');
const grabLinksBtn = document.getElementById('grabLinksBtn');
const testBtn = document.getElementById('testBtn');
const pingBtn = document.getElementById('pingBtn');
const resultBanner = document.getElementById('resultBanner');
const detailsSummary = document.getElementById('detailsSummary');
const output = document.getElementById('output');
const mediaHeading = document.getElementById('mediaHeading');
const mediaContainer = document.getElementById('mediaContainer');
const interceptLabel = document.getElementById('interceptLabel');
const interceptToggle = document.getElementById('interceptToggle');
const unhideSiteBtn = document.getElementById('unhideSiteBtn');

let lastState = { status: 'idle', detail: 'com.hmdm.host' };
let lastResultState = { kind: 'neutral', key: 'ready', extra: '' };
let lastTabMedia = { media: [], subtitles: [], topDrm: null, pageUrl: null, pageTitle: null };
let lastTabImages = [];
let expandedQualityUrl = null;
let qualityProbeCache = new Map();

function t() {
  return STRINGS[currentLang] || STRINGS.en;
}

function setSettingsOpen(open) {
  settingsPanel.hidden = !open;
  settingsToggle.setAttribute('aria-expanded', open ? 'true' : 'false');
}

function localizeStatusDetail(rawDetail) {
  const detail = rawDetail || 'com.hmdm.host';
  const dict = t();
  if (dict.detailMap && dict.detailMap[detail]) {
    return dict.detailMap[detail];
  }
  return detail;
}

function renderStatus() {
  const dict = t();
  const stateKey = dict.statusMap[lastState.status] ? lastState.status : 'idle';
  statusDot.className = `dot ${stateKey}`;
  statusLabel.textContent = dict.statusMap[stateKey];
  statusDetail.textContent = localizeStatusDetail(lastState.detail);
}

function renderResultBanner() {
  const dict = t();
  const baseText = dict[lastResultState.key] || dict.ready;
  resultBanner.textContent = lastResultState.extra
    ? `${baseText} (${lastResultState.extra})`
    : baseText;
  resultBanner.className = 'result-banner';
  if (lastResultState.kind === 'ok') {
    resultBanner.classList.add('ok');
  } else if (lastResultState.kind === 'err') {
    resultBanner.classList.add('err');
  }
}

function applyTheme(theme) {
  currentTheme = VALID_THEMES.includes(theme) ? theme : 'auto';
  document.documentElement.setAttribute('data-theme', currentTheme);
  try {
    localStorage.setItem('hmdm_ui_theme', currentTheme);
  } catch (_) {}

  themeAutoBtn.classList.toggle('active', currentTheme === 'auto');
  themeDaylightBtn.classList.toggle('active', currentTheme === 'daylight');
  themeGraphiteBtn.classList.toggle('active', currentTheme === 'graphite');
}

function applyLanguage(lang) {
  currentLang = lang === 'ar' ? 'ar' : 'en';
  document.documentElement.lang = currentLang;
  document.documentElement.dir = currentLang === 'ar' ? 'rtl' : 'ltr';
  try {
    localStorage.setItem('hmdm_ui_lang', currentLang);
  } catch (_) {}

  langEnBtn.classList.toggle('active', currentLang === 'en');
  langArBtn.classList.toggle('active', currentLang === 'ar');

  const dict = t();
  brandSub.textContent = dict.brandSub;
  settingsToggle.title = dict.settingsTitle;
  settingsToggle.setAttribute('aria-label', dict.settingsTitle);
  settingsPanel.setAttribute('aria-label', dict.settingsTitle);
  labelLanguage.textContent = dict.labelLanguage;
  labelTheme.textContent = dict.labelTheme;
  if (grabLinksBtn) grabLinksBtn.textContent = dict.grabLinksBtn;
  testBtn.textContent = dict.connectBtn;
  pingBtn.textContent = dict.pingBtn;
  detailsSummary.textContent = dict.detailsSummary;
  if (mediaHeading) mediaHeading.textContent = dict.mediaHeading;
  if (interceptLabel) interceptLabel.textContent = dict.interceptLabel;
  if (unhideSiteBtn) unhideSiteBtn.textContent = dict.unhideSiteBtn;
  themeAutoBtn.textContent = dict.themeAuto;
  themeDaylightBtn.textContent = dict.themeDaylight;
  themeGraphiteBtn.textContent = dict.themeGraphite;

  renderStatus();
  renderResultBanner();
  renderDetectedMedia();
}

function saveLanguage(lang) {
  applyLanguage(lang);
  if (chrome.storage && chrome.storage.local) {
    chrome.storage.local.set({ [LANG_KEY]: currentLang }).catch(() => {});
  }
}

function saveTheme(theme) {
  applyTheme(theme);
  if (chrome.storage && chrome.storage.local) {
    chrome.storage.local.set({ [THEME_KEY]: currentTheme }).catch(() => {});
  }
}

function formatBridgeError(rawMsg) {
  const dict = t();
  const text = String(rawMsg || '');
  if (text.toLowerCase().includes('message port closed')) {
    return dict.reloadHint || text;
  }
  if (/forbidden|not found/i.test(text)) {
    const extId = chrome.runtime && chrome.runtime.id ? ` [ID: ${chrome.runtime.id}]` : '';
    const hint = dict.bridgeFixHint || '';
    return [text, hint + extId].filter(Boolean).join(' — ');
  }
  return text;
}

function setActionButtonsDisabled(disabled) {
  testBtn.disabled = disabled;
  pingBtn.disabled = disabled;
  if (grabLinksBtn) grabLinksBtn.disabled = disabled;
}

function triggerMediaDownload(item, extraOptions) {
  const opts = extraOptions && typeof extraOptions === 'object' ? extraOptions : {};
  setActionButtonsDisabled(true);
  lastResultState = { kind: 'neutral', key: 'connecting', extra: '' };
  renderResultBanner();

  const targetUrl = item ? item.url : lastTabMedia.pageUrl;
  const rules = globalThis.HmdmMediaRules;
  const isSw = Boolean(targetUrl && rules && typeof rules.isEncryptedSwMediaUrl === 'function' && rules.isEncryptedSwMediaUrl(targetUrl));
  const isEncryptedHost = Boolean(!item && rules && typeof rules.isEncryptedWebAppHost === 'function' && rules.isEncryptedWebAppHost(activeTabHostname));

  if ((isSw || isEncryptedHost) && chrome.tabs) {
    chrome.tabs.query({ active: true, currentWindow: true }, (tabs) => {
      const tab = tabs && tabs[0] ? tabs[0] : null;
      if (!tab || typeof tab.id !== 'number') {
        setActionButtonsDisabled(false);
        lastResultState = { kind: 'err', key: 'failed', extra: '' };
        renderResultBanner();
        return;
      }
      chrome.tabs.sendMessage(
        tab.id,
        { action: 'save_in_tab_video', url: item ? item.url : null },
        (reply) => {
          setActionButtonsDisabled(false);
          if (chrome.runtime.lastError) {
            const msg = chrome.runtime.lastError.message;
            lastResultState = { kind: 'err', key: 'failed', extra: msg };
            output.textContent = JSON.stringify({ ok: false, error: msg }, null, 2);
          } else if (reply && reply.ok) {
            lastResultState = {
              kind: 'ok',
              key: reply.savedInHmdm ? 'mediaSavedInHmdm' : 'mediaSavedLocal',
              extra: reply.filename || '',
            };
            output.textContent = JSON.stringify(reply, null, 2);
          } else {
            lastResultState = { kind: 'err', key: 'failed', extra: (reply && reply.error) || '' };
            output.textContent = JSON.stringify(reply || {}, null, 2);
          }
          renderResultBanner();
        }
      );
    });
    return;
  }

  chrome.runtime.sendMessage(
    {
      action: 'download_media',
      url: targetUrl,
      audio_url: (item && item.audioUrl) || null,
      page_url: lastTabMedia.pageUrl,
      title: lastTabMedia.pageTitle,
      filename: (item && item.filename) || opts.filename || null,
      source_kind: item ? item.kind : null,
      format_preset: opts.formatPreset || null,
      format_selector: opts.formatSelector || null,
      one_click: typeof opts.oneClick === 'boolean' ? opts.oneClick : null,
      headers: (item && item.headers) || {},
      subtitles: (item && item.subtitles) || lastTabMedia.subtitles || [],
    },
    (reply) => {
      setActionButtonsDisabled(false);
      if (chrome.runtime.lastError) {
        const msg = chrome.runtime.lastError.message;
        lastResultState = { kind: 'err', key: 'failed', extra: formatBridgeError(msg) };
        output.textContent = JSON.stringify({ ok: false, error: msg }, null, 2);
      } else if (reply && reply.ok && reply.response && reply.response.type !== 'error') {
        lastResultState = { kind: 'ok', key: 'mediaQueuedOk', extra: '' };
        output.textContent = JSON.stringify(reply, null, 2);
      } else {
        const errText = (reply && (reply.error || reply.response?.message)) || '';
        lastResultState = { kind: 'err', key: 'failed', extra: formatBridgeError(errText) };
        output.textContent = JSON.stringify(reply || {}, null, 2);
      }
      renderResultBanner();
      loadSessionPortStatus();
    }
  );
}

function toggleQualityListForTarget(targetItem, targetUrl) {
  if (!targetUrl) return;
  if (expandedQualityUrl === targetUrl) {
    expandedQualityUrl = null;
    renderDetectedMedia();
    return;
  }
  expandedQualityUrl = targetUrl;
  const cached = qualityProbeCache.get(targetUrl);
  if (cached && cached.status === 'done') {
    renderDetectedMedia();
    return;
  }
  qualityProbeCache.set(targetUrl, { status: 'loading', formats: [], isDrm: false, error: '' });
  renderDetectedMedia();

  chrome.runtime.sendMessage(
    {
      action: 'probe_media',
      url: targetUrl,
      page_url: lastTabMedia.pageUrl,
      headers: (targetItem && targetItem.headers) || {},
    },
    (reply) => {
      if (chrome.runtime.lastError) {
        qualityProbeCache.set(targetUrl, {
          status: 'error',
          formats: [],
          isDrm: false,
          error: chrome.runtime.lastError.message,
        });
      } else if (!reply || !reply.ok || !reply.response || reply.response.type === 'error') {
        qualityProbeCache.set(targetUrl, {
          status: 'error',
          formats: [],
          isDrm: false,
          error: (reply && (reply.error || reply.response?.message)) || '',
        });
      } else {
        const info = reply.response.info || reply.response;
        qualityProbeCache.set(targetUrl, {
          status: 'done',
          formats: Array.isArray(info?.formats) ? info.formats : [],
          isDrm: Boolean(info?.is_drm),
          error: '',
        });
      }
      if (expandedQualityUrl === targetUrl) {
        renderDetectedMedia();
      }
    }
  );
}

function buildQualityListElement(item, targetUrl) {
  const dict = t();
  const rules = globalThis.HmdmMediaRules;
  const entry = qualityProbeCache.get(targetUrl) || { status: 'loading', formats: [], isDrm: false };
  const wrap = document.createElement('div');
  wrap.className = 'media-qual-list';

  if (entry.status === 'loading') {
    const note = document.createElement('div');
    note.className = 'media-qual-note';
    note.textContent = dict.qualitiesLoading;
    wrap.appendChild(note);
  } else if (entry.status === 'error') {
    const note = document.createElement('div');
    note.className = 'media-qual-note err';
    note.textContent = dict.qualitiesError;
    wrap.appendChild(note);
  } else if (entry.isDrm) {
    const note = document.createElement('div');
    note.className = 'drm-banner';
    note.textContent = dict.drmBlockedMsg;
    wrap.appendChild(note);
    return wrap;
  } else if (!entry.formats || entry.formats.length === 0) {
    const note = document.createElement('div');
    note.className = 'media-qual-note';
    note.textContent = dict.qualitiesEmpty;
    wrap.appendChild(note);
  } else {
    for (const fmt of entry.formats) {
      const optBtn = document.createElement('button');
      optBtn.type = 'button';
      optBtn.className = 'media-qual-option';
      optBtn.dir = 'ltr';
      optBtn.textContent =
        rules && typeof rules.formatQualityOptionLabel === 'function'
          ? rules.formatQualityOptionLabel(fmt)
          : String(fmt?.label || fmt?.yt_dlp_selector || 'Best Available');
      optBtn.addEventListener('click', () => {
        const preset =
          rules && typeof rules.mapFormatToPreset === 'function'
            ? rules.mapFormatToPreset(fmt)
            : 'mp4_best';
        triggerMediaDownload(item, {
          formatSelector: fmt?.yt_dlp_selector || null,
          formatPreset: preset,
          oneClick: true,
        });
      });
      wrap.appendChild(optBtn);
    }
  }

  const moreBtn = document.createElement('button');
  moreBtn.type = 'button';
  moreBtn.className = 'media-qual-option';
  moreBtn.textContent = dict.moreOptionsBtn;
  moreBtn.addEventListener('click', () => triggerMediaDownload(item, { oneClick: false }));
  wrap.appendChild(moreBtn);

  return wrap;
}

function triggerGrabPageLinks() {
  if (!chrome.tabs || !chrome.runtime) return;
  setActionButtonsDisabled(true);
  lastResultState = { kind: 'neutral', key: 'grabbingLinks', extra: '' };
  renderResultBanner();

  chrome.tabs.query({ active: true, currentWindow: true }, (tabs) => {
    const tab = tabs && tabs[0] ? tabs[0] : null;
    if (!tab || typeof tab.id !== 'number') {
      setActionButtonsDisabled(false);
      lastResultState = { kind: 'err', key: 'failed', extra: '' };
      renderResultBanner();
      return;
    }

    chrome.tabs.sendMessage(
      tab.id,
      { action: 'collect_page_links' },
      { frameId: 0 },
      (collected) => {
        if (chrome.runtime.lastError || !collected || !collected.ok) {
          setActionButtonsDisabled(false);
          const msg = chrome.runtime.lastError
            ? chrome.runtime.lastError.message
            : (collected && collected.error) || '';
          lastResultState = { kind: 'err', key: 'failed', extra: formatBridgeError(msg) };
          output.textContent = JSON.stringify({ ok: false, error: msg }, null, 2);
          renderResultBanner();
          return;
        }

        const rawLinks = Array.isArray(collected.links) ? collected.links : [];
        if (rawLinks.length === 0) {
          setActionButtonsDisabled(false);
          lastResultState = { kind: 'neutral', key: 'grabLinksEmpty', extra: '' };
          renderResultBanner();
          return;
        }

        chrome.runtime.sendMessage(
          {
            action: 'open_page_links',
            page_url: collected.page_url || tab.url || '',
            page_title: collected.page_title || tab.title || '',
            links: rawLinks,
          },
          (reply) => {
            setActionButtonsDisabled(false);
            if (chrome.runtime.lastError) {
              const msg = chrome.runtime.lastError.message;
              lastResultState = { kind: 'err', key: 'failed', extra: formatBridgeError(msg) };
              output.textContent = JSON.stringify({ ok: false, error: msg }, null, 2);
            } else if (reply && reply.ok && (!reply.response || reply.response.type !== 'error')) {
              const count = typeof reply.count === 'number' ? String(reply.count) : String(rawLinks.length);
              lastResultState = { kind: 'ok', key: 'grabLinksOk', extra: count };
              output.textContent = JSON.stringify(reply, null, 2);
            } else {
              const errText = (reply && (reply.error || reply.response?.message)) || '';
              lastResultState = { kind: 'err', key: 'failed', extra: formatBridgeError(errText) };
              output.textContent = JSON.stringify(reply || {}, null, 2);
            }
            renderResultBanner();
            loadSessionPortStatus();
          }
        );
      }
    );
  });
}

function shortMediaLabel(url) {
  try {
    const parsed = new URL(url);
    const seg = parsed.pathname.split('/').filter(Boolean).pop();
    return seg || parsed.hostname;
  } catch (_) {
    return url;
  }
}

function isActiveTabSafetyBlocked() {
  const safety = globalThis.HmdmSafetyRules;
  if (!safety || typeof safety.isBlockedSafetyHost !== 'function') return false;
  if (!lastTabMedia.pageUrl) return false;
  return Boolean(safety.isBlockedSafetyHost(lastTabMedia.pageUrl).blocked);
}

function renderDetectedMedia() {
  if (!mediaContainer) return;
  const dict = t();
  mediaContainer.innerHTML = '';

  if (isActiveTabSafetyBlocked()) {
    const banner = document.createElement('div');
    banner.className = 'drm-banner';
    const titleEl = document.createElement('div');
    titleEl.textContent = `🛡 ${dict.safetyBlockedTitle}`;
    const bodyEl = document.createElement('div');
    bodyEl.style.fontWeight = '400';
    bodyEl.style.marginTop = '4px';
    bodyEl.textContent = dict.safetyBlockedMsg;
    banner.appendChild(titleEl);
    banner.appendChild(bodyEl);
    mediaContainer.appendChild(banner);
    if (grabLinksBtn) grabLinksBtn.disabled = true;
    return;
  }
  if (grabLinksBtn) grabLinksBtn.disabled = false;

  if (lastTabMedia.topDrm && lastTabMedia.media.every((m) => m.isDrm)) {
    const banner = document.createElement('div');
    banner.className = 'drm-banner';
    banner.textContent = dict.drmBlockedMsg;
    mediaContainer.appendChild(banner);
    return;
  }

  const rules = globalThis.HmdmMediaRules;
  const playable = (lastTabMedia.media || []).filter((m) => !m.isDrm).slice(0, 4);
  if (playable.length === 0) {
    if (lastTabMedia.pageUrl && lastTabMedia.pageUrl.startsWith('http')) {
      const isEncryptedHost = Boolean(
        rules && typeof rules.isEncryptedWebAppHost === 'function' && rules.isEncryptedWebAppHost(activeTabHostname)
      );
      const wrap = document.createElement('div');
      wrap.className = 'media-item';

      const actions = document.createElement('div');
      actions.className = 'media-page-actions';

      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'btn btn-secondary';
      btn.textContent = dict.mediaPageBtn;
      btn.addEventListener('click', () => triggerMediaDownload(null));
      actions.appendChild(btn);

      if (!isEncryptedHost) {
        const qBtn = document.createElement('button');
        qBtn.type = 'button';
        qBtn.className = 'media-qual-btn';
        qBtn.textContent = dict.qualitiesBtn;
        qBtn.addEventListener('click', () => toggleQualityListForTarget(null, lastTabMedia.pageUrl));
        actions.appendChild(qBtn);
      }

      wrap.appendChild(actions);
      if (!isEncryptedHost && expandedQualityUrl === lastTabMedia.pageUrl) {
        wrap.appendChild(buildQualityListElement(null, lastTabMedia.pageUrl));
      }
      mediaContainer.appendChild(wrap);
    } else {
      const empty = document.createElement('div');
      empty.className = 'media-empty';
      empty.textContent = dict.mediaEmpty;
      mediaContainer.appendChild(empty);
    }
    renderDetectedImagesSection();
    return;
  }

  for (const item of playable) {
    const row = document.createElement('div');
    row.className = 'media-item';

    const topRow = document.createElement('div');
    topRow.className = 'media-item-row';

    const meta = document.createElement('div');
    meta.className = 'media-meta';

    const name = document.createElement('div');
    name.className = 'media-name';
    name.dir = 'ltr';
    name.textContent = shortMediaLabel(item.url);

    const tags = document.createElement('div');
    tags.className = 'media-tags';

    const kindTag = document.createElement('span');
    kindTag.className = 'media-tag';
    kindTag.dir = 'ltr';
    kindTag.textContent = (item.kind || 'video').toUpperCase();
    tags.appendChild(kindTag);

    if (item.isDashPair) {
      const pairTag = document.createElement('span');
      pairTag.className = 'media-tag';
      pairTag.dir = 'ltr';
      pairTag.textContent = 'DASH+A';
      tags.appendChild(pairTag);
    }

    if (item.durationSeconds && item.durationSeconds > 0) {
      const durTag = document.createElement('span');
      durTag.className = 'media-tag';
      durTag.dir = 'ltr';
      const mins = Math.max(1, Math.round(item.durationSeconds / 60));
      durTag.textContent = `${mins}m`;
      tags.appendChild(durTag);
    }

    meta.appendChild(name);
    meta.appendChild(tags);

    const btnGroup = document.createElement('div');
    btnGroup.className = 'media-actions';

    const isSw = Boolean(
      item.url && rules && typeof rules.isEncryptedSwMediaUrl === 'function' && rules.isEncryptedSwMediaUrl(item.url)
    );
    if (!isSw) {
      const qualBtn = document.createElement('button');
      qualBtn.type = 'button';
      qualBtn.className = 'media-qual-btn';
      qualBtn.textContent = dict.qualitiesBtn;
      qualBtn.addEventListener('click', () => toggleQualityListForTarget(item, item.url));
      btnGroup.appendChild(qualBtn);
    }

    const dlBtn = document.createElement('button');
    dlBtn.type = 'button';
    dlBtn.className = 'media-dl-btn';
    dlBtn.textContent = dict.mediaDownloadBtn;
    dlBtn.addEventListener('click', () => triggerMediaDownload(item));
    btnGroup.appendChild(dlBtn);

    topRow.appendChild(meta);
    topRow.appendChild(btnGroup);
    row.appendChild(topRow);

    if (!isSw && expandedQualityUrl === item.url) {
      row.appendChild(buildQualityListElement(item, item.url));
    }

    mediaContainer.appendChild(row);
  }

  renderDetectedImagesSection();
}

function triggerImageDownload(imgItem) {
  if (!imgItem || !imgItem.url) return;
  const rules = globalThis.HmdmMediaRules;
  const url = imgItem.url;
  const isBlobOrData = url.startsWith('blob:') || url.startsWith('data:');
  const isSw = Boolean(rules && typeof rules.isEncryptedSwMediaUrl === 'function' && rules.isEncryptedSwMediaUrl(url));
  const isEncryptedHost = Boolean(
    rules && typeof rules.isEncryptedWebAppHost === 'function' && rules.isEncryptedWebAppHost(activeTabHostname)
  );

  if (isBlobOrData || isSw || isEncryptedHost) {
    setActionButtonsDisabled(true);
    lastResultState = { kind: 'neutral', key: 'connecting', extra: '' };
    renderResultBanner();
    chrome.tabs.query({ active: true, currentWindow: true }, (tabs) => {
      const tab = tabs && tabs[0] ? tabs[0] : null;
      if (!tab || typeof tab.id !== 'number') {
        setActionButtonsDisabled(false);
        lastResultState = { kind: 'err', key: 'failed', extra: '' };
        renderResultBanner();
        return;
      }
      chrome.tabs.sendMessage(tab.id, { action: 'save_in_tab_image', url }, (reply) => {
        setActionButtonsDisabled(false);
        if (chrome.runtime.lastError || !reply || !reply.ok) {
          const msg = chrome.runtime.lastError ? chrome.runtime.lastError.message : (reply && reply.error) || '';
          lastResultState = { kind: 'err', key: 'failed', extra: msg };
        } else {
          lastResultState = {
            kind: 'ok',
            key: reply.savedInHmdm ? 'mediaSavedInHmdm' : 'mediaSavedLocal',
            extra: reply.filename || '',
          };
        }
        renderResultBanner();
      });
    });
    return;
  }

  triggerMediaDownload({
    url,
    kind: 'direct',
    filename: imgItem.filename || null,
    headers: lastTabMedia.pageUrl ? { Referer: lastTabMedia.pageUrl } : {},
  });
}

function renderDetectedImagesSection() {
  if (!mediaContainer || !Array.isArray(lastTabImages) || lastTabImages.length === 0) return;
  const dict = t();
  const heading = document.createElement('div');
  heading.className = 'media-heading';
  heading.style.marginTop = '6px';
  heading.textContent = dict.imagesHeading;
  mediaContainer.appendChild(heading);

  for (const imgItem of lastTabImages.slice(0, 4)) {
    const row = document.createElement('div');
    row.className = 'media-item';
    const topRow = document.createElement('div');
    topRow.className = 'media-item-row';

    const meta = document.createElement('div');
    meta.className = 'media-meta';
    const name = document.createElement('div');
    name.className = 'media-name';
    name.dir = 'ltr';
    name.textContent = imgItem.filename || imgItem.alt || shortMediaLabel(imgItem.url);
    const tags = document.createElement('div');
    tags.className = 'media-tags';
    const tag = document.createElement('span');
    tag.className = 'media-tag';
    tag.dir = 'ltr';
    tag.textContent = `${imgItem.width}×${imgItem.height}`;
    tags.appendChild(tag);
    meta.appendChild(name);
    meta.appendChild(tags);

    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'media-dl-btn';
    btn.textContent = dict.downloadImageBtn;
    btn.addEventListener('click', () => triggerImageDownload(imgItem));

    topRow.appendChild(meta);
    topRow.appendChild(btn);
    row.appendChild(topRow);
    mediaContainer.appendChild(row);
  }
}

function refreshUnhideButton() {
  if (!unhideSiteBtn) return;
  const host = activeTabHostname.trim().toLowerCase().replace(/\.+$/, '');
  const isHidden =
    Boolean(host) &&
    Array.isArray(hiddenSites) &&
    hiddenSites.some((entry) => {
      const clean = String(entry || '').trim().toLowerCase().replace(/\.+$/, '');
      return Boolean(clean) && (host === clean || host.endsWith('.' + clean));
    });
  unhideSiteBtn.hidden = !isHidden;
}

function loadActiveTabMedia() {
  if (!chrome.tabs || !chrome.runtime) return;
  chrome.tabs.query({ active: true, currentWindow: true }, (tabs) => {
    const tab = tabs && tabs[0] ? tabs[0] : null;
    lastTabMedia.pageUrl = tab && tab.url ? tab.url : null;
    lastTabMedia.pageTitle = tab && tab.title ? tab.title : null;
    try {
      activeTabHostname = lastTabMedia.pageUrl ? new URL(lastTabMedia.pageUrl).hostname : '';
    } catch (_) {
      activeTabHostname = '';
    }
    refreshUnhideButton();
    chrome.runtime.sendMessage({ action: 'get_tab_media' }, (res) => {
      if (!chrome.runtime.lastError && res && res.ok) {
        lastTabMedia.media = res.media || [];
        lastTabMedia.subtitles = res.subtitles || [];
        lastTabMedia.topDrm = res.topDrm || null;
      }
      renderDetectedMedia();
    });
    if (tab && typeof tab.id === 'number') {
      chrome.tabs.sendMessage(tab.id, { action: 'get_visible_images' }, { frameId: 0 }, (imgRes) => {
        if (!chrome.runtime.lastError && imgRes && imgRes.ok && Array.isArray(imgRes.images)) {
          lastTabImages = imgRes.images;
          renderDetectedMedia();
        }
      });
    }
  });
}

function loadSessionPortStatus() {
  if (!chrome.storage || !chrome.storage.session) {
    lastState = { status: 'unavailable', detail: 'com.hmdm.host' };
    renderStatus();
    return;
  }
  chrome.storage.session.get(['hmdmStatus', 'hmdmDetail'], (data) => {
    if (chrome.runtime.lastError) {
      lastState = { status: 'error', detail: chrome.runtime.lastError.message };
      renderStatus();
      return;
    }
    const status = data && data.hmdmStatus ? data.hmdmStatus : 'idle';
    const detail = data && data.hmdmDetail ? data.hmdmDetail : 'com.hmdm.host';
    lastState = { status, detail };
    renderStatus();
  });
}

function sendAction(action, pendingKey, successKey) {
  setActionButtonsDisabled(true);
  lastResultState = { kind: 'neutral', key: pendingKey, extra: '' };
  renderResultBanner();

  chrome.runtime.sendMessage({ action }, (reply) => {
    setActionButtonsDisabled(false);

    if (chrome.runtime.lastError) {
      const msg = chrome.runtime.lastError.message;
      lastResultState = { kind: 'err', key: 'failed', extra: formatBridgeError(msg) };
      output.textContent = JSON.stringify({ ok: false, error: msg }, null, 2);
    } else if (reply && reply.ok) {
      lastResultState = { kind: 'ok', key: successKey, extra: '' };
      output.textContent = JSON.stringify(reply, null, 2);
    } else {
      const errText = (reply && reply.error) || '';
      lastResultState = { kind: 'err', key: 'failed', extra: formatBridgeError(errText) };
      output.textContent = JSON.stringify(reply || {}, null, 2);
    }

    renderResultBanner();
    loadSessionPortStatus();
  });
}

settingsToggle.addEventListener('click', (event) => {
  event.stopPropagation();
  setSettingsOpen(settingsPanel.hidden);
});

document.addEventListener('click', (event) => {
  if (!settingsPanel.hidden && gearMenuWrap && !gearMenuWrap.contains(event.target)) {
    setSettingsOpen(false);
  }
});

document.addEventListener('keydown', (event) => {
  if (event.key === 'Escape' && !settingsPanel.hidden) {
    setSettingsOpen(false);
  }
});

langEnBtn.addEventListener('click', () => saveLanguage('en'));
langArBtn.addEventListener('click', () => saveLanguage('ar'));
themeAutoBtn.addEventListener('click', () => saveTheme('auto'));
themeDaylightBtn.addEventListener('click', () => saveTheme('daylight'));
themeGraphiteBtn.addEventListener('click', () => saveTheme('graphite'));

if (grabLinksBtn) {
  grabLinksBtn.addEventListener('click', () => {
    triggerGrabPageLinks();
  });
}

testBtn.addEventListener('click', () => {
  sendAction('send_hello', 'connecting', 'connectedOk');
});

pingBtn.addEventListener('click', () => {
  sendAction('ping', 'pinging', 'pingOk');
});

if (interceptToggle) {
  interceptToggle.addEventListener('change', () => {
    if (chrome.storage && chrome.storage.local) {
      chrome.storage.local.set({ [INTERCEPT_KEY]: Boolean(interceptToggle.checked) }).catch(() => {});
    }
  });
}

if (unhideSiteBtn) {
  unhideSiteBtn.addEventListener('click', () => {
    const host = activeTabHostname.trim().toLowerCase().replace(/\.+$/, '');
    if (!host) return;
    hiddenSites = (hiddenSites || []).filter((entry) => {
      const clean = String(entry || '').trim().toLowerCase().replace(/\.+$/, '');
      return clean !== host && !host.endsWith('.' + clean);
    });
    if (chrome.storage && chrome.storage.local) {
      chrome.storage.local.set({ [HIDDEN_SITES_KEY]: hiddenSites }).catch(() => {});
    }
    refreshUnhideButton();
  });
}

if (chrome.storage && chrome.storage.local) {
  chrome.storage.local.get([LANG_KEY, THEME_KEY, INTERCEPT_KEY, HIDDEN_SITES_KEY], (res) => {
    const savedLang = res && res[LANG_KEY] ? res[LANG_KEY] : 'en';
    const savedTheme = res && res[THEME_KEY] ? res[THEME_KEY] : 'auto';
    if (interceptToggle) {
      interceptToggle.checked = res?.[INTERCEPT_KEY] !== false;
    }
    hiddenSites = Array.isArray(res?.[HIDDEN_SITES_KEY]) ? res[HIDDEN_SITES_KEY] : [];
    applyTheme(savedTheme);
    applyLanguage(savedLang);
    loadSessionPortStatus();
    loadActiveTabMedia();
    if (chrome.runtime && chrome.runtime.sendMessage) {
      chrome.runtime.sendMessage({ action: 'ping' }, () => {
        void chrome.runtime.lastError;
        loadSessionPortStatus();
      });
      chrome.runtime.sendMessage({ action: 'get_site_rules', refresh: true }, () => {
        void chrome.runtime.lastError;
      });
    }
  });
} else {
  applyTheme('auto');
  applyLanguage('en');
  loadSessionPortStatus();
  loadActiveTabMedia();
}
