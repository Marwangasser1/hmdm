(() => {
  try {
    const t = localStorage.getItem('hmdm_ui_theme');
    if (t === 'auto' || t === 'daylight' || t === 'graphite') {
      document.documentElement.dataset.theme = t;
    }
    const l = localStorage.getItem('hmdm_ui_lang');
    if (l === 'ar' || l === 'en') {
      document.documentElement.lang = l;
      document.documentElement.dir = l === 'ar' ? 'rtl' : 'ltr';
    }
  } catch (_) {}
})();
