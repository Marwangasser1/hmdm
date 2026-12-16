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
    detailsSummary: 'Technical details',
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
    detailsSummary: 'تفاصيل تقنية',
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
  },
};

const LANG_KEY = 'hmdmUiLang';
const THEME_KEY = 'hmdmUiTheme';
const VALID_THEMES = ['auto', 'daylight', 'graphite'];

let currentLang = 'en';
let currentTheme = 'auto';

const brandSub = document.getElementById('brandSub');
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
const testBtn = document.getElementById('testBtn');
const pingBtn = document.getElementById('pingBtn');
const resultBanner = document.getElementById('resultBanner');
const detailsSummary = document.getElementById('detailsSummary');
const output = document.getElementById('output');

let lastState = { status: 'idle', detail: 'com.hmdm.host' };
let lastResultState = { kind: 'neutral', key: 'ready', extra: '' };

function t() {
  return STRINGS[currentLang] || STRINGS.en;
}

function setSettingsOpen(open) {
  settingsPanel.hidden = !open;
  settingsToggle.setAttribute('aria-expanded', open ? 'true' : 'false');
}

function renderStatus() {
  const dict = t();
  const stateKey = dict.statusMap[lastState.status] ? lastState.status : 'idle';
  statusDot.className = `dot ${stateKey}`;
  statusLabel.textContent = dict.statusMap[stateKey];
  statusDetail.textContent = lastState.detail || 'com.hmdm.host';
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

  themeAutoBtn.classList.toggle('active', currentTheme === 'auto');
  themeDaylightBtn.classList.toggle('active', currentTheme === 'daylight');
  themeGraphiteBtn.classList.toggle('active', currentTheme === 'graphite');
}

function applyLanguage(lang) {
  currentLang = lang === 'ar' ? 'ar' : 'en';
  document.documentElement.lang = currentLang;
  document.documentElement.dir = currentLang === 'ar' ? 'rtl' : 'ltr';

  langEnBtn.classList.toggle('active', currentLang === 'en');
  langArBtn.classList.toggle('active', currentLang === 'ar');

  const dict = t();
  brandSub.textContent = dict.brandSub;
  settingsToggle.title = dict.settingsTitle;
  settingsToggle.setAttribute('aria-label', dict.settingsTitle);
  labelLanguage.textContent = dict.labelLanguage;
  labelTheme.textContent = dict.labelTheme;
  testBtn.textContent = dict.connectBtn;
  pingBtn.textContent = dict.pingBtn;
  detailsSummary.textContent = dict.detailsSummary;
  themeAutoBtn.textContent = dict.themeAuto;
  themeDaylightBtn.textContent = dict.themeDaylight;
  themeGraphiteBtn.textContent = dict.themeGraphite;

  renderStatus();
  renderResultBanner();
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
  testBtn.disabled = true;
  pingBtn.disabled = true;
  lastResultState = { kind: 'neutral', key: pendingKey, extra: '' };
  renderResultBanner();

  chrome.runtime.sendMessage({ action }, (reply) => {
    testBtn.disabled = false;
    pingBtn.disabled = false;

    if (chrome.runtime.lastError) {
      const msg = chrome.runtime.lastError.message;
      lastResultState = { kind: 'err', key: 'failed', extra: msg };
      output.textContent = JSON.stringify({ ok: false, error: msg }, null, 2);
    } else if (reply && reply.ok) {
      lastResultState = { kind: 'ok', key: successKey, extra: '' };
      output.textContent = JSON.stringify(reply, null, 2);
    } else {
      const errText = (reply && reply.error) || '';
      lastResultState = { kind: 'err', key: 'failed', extra: errText };
      output.textContent = JSON.stringify(reply || {}, null, 2);
    }

    renderResultBanner();
    loadSessionPortStatus();
  });
}

settingsToggle.addEventListener('click', () => {
  setSettingsOpen(settingsPanel.hidden);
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

testBtn.addEventListener('click', () => {
  sendAction('send_hello', 'connecting', 'connectedOk');
});

pingBtn.addEventListener('click', () => {
  sendAction('ping', 'pinging', 'pingOk');
});

if (chrome.storage && chrome.storage.local) {
  chrome.storage.local.get([LANG_KEY, THEME_KEY], (res) => {
    const savedLang = res && res[LANG_KEY] ? res[LANG_KEY] : 'en';
    const savedTheme = res && res[THEME_KEY] ? res[THEME_KEY] : 'auto';
    applyTheme(savedTheme);
    applyLanguage(savedLang);
    loadSessionPortStatus();
  });
} else {
  applyTheme('auto');
  applyLanguage('en');
  loadSessionPortStatus();
}
