export type Lang = 'en' | 'ar';

export interface UiDictionary {
  subtitle: string;
  quickSettingsTitle: string;
  themeAuto: string;
  themeDaylight: string;
  themeGraphite: string;
  tbAddUrl: string;
  tbResume: string;
  tbStop: string;
  tbDelete: string;
  tbOptions: string;
  instantPillOn: string;
  instantPillOff: string;
  categoriesHeading: string;
  catAll: string;
  catVideo: string;
  catCompressed: string;
  catDocuments: string;
  catMusic: string;
  catPrograms: string;
  catUnfinished: string;
  catFinished: string;
  colFileName: string;
  colSize: string;
  colProgress: string;
  colSpeed: string;
  colTimeLeft: string;
  emptyTitle: string;
  emptyDesc: string;
  legendHeading: string;
  legendDone: string;
  legendActive: string;
  legendPending: string;
  statusQueued: string;
  statusDownloading: string;
  statusPaused: string;
  statusCompleted: string;
  statusFailed: string;
  statusNeedsRefresh: string;
  openVideoBtn: string;
  openFolderBtn: string;
  completedBannerPrefix: string;
  dismissBtn: string;
  copyDiagBtn: string;
  copyDiagDone: string;
  addUrlTitle: string;
  addUrlPlaceholder: string;
  addUrlFormatLabel: string;
  addUrlSubmit: string;
  cancelBtn: string;
  optionsTitle: string;
  optOneClickTitle: string;
  optOneClickDesc: string;
  optDefaultFormatLabel: string;
  optDefaultFormatDesc: string;
  optThemeLabel: string;
  optLangLabel: string;
  optSummaryLabel: string;
  optSummaryEnabled: string;
  optSummaryDisabled: string;
  closeBtn: string;
  diagToggle: string;
  ipcHeading: string;
  refreshBtn: string;
  pipeLabel: string;
  waitingIpc: string;
  messageFrom: string;
  toolsHeading: string;
  loadingTools: string;
  toolInstalled: string;
  toolCorrupted: string;
  toolMissing: string;
  toolsPreparingMsg: string;
  toolsUpdateBtn: string;
  toolsUpdatingBtn: string;
}

export const DICTIONARY: Record<Lang, UiDictionary> = {
  en: {
    subtitle: 'Hany Mansi Download Manager',
    quickSettingsTitle: 'Language & Theme',
    themeAuto: 'Auto',
    themeDaylight: 'Daylight',
    themeGraphite: 'Graphite',
    tbAddUrl: 'Add URL',
    tbResume: 'Resume',
    tbStop: 'Stop',
    tbDelete: 'Delete',
    tbOptions: 'Options',
    instantPillOn: '1-Click Instant: ON',
    instantPillOff: '1-Click Instant: OFF',
    categoriesHeading: 'Categories',
    catAll: 'All Downloads',
    catVideo: 'Video',
    catCompressed: 'Compressed',
    catDocuments: 'Documents',
    catMusic: 'Music',
    catPrograms: 'Programs',
    catUnfinished: 'Unfinished',
    catFinished: 'Finished',
    colFileName: 'File Name',
    colSize: 'Size',
    colProgress: 'Progress',
    colSpeed: 'Speed',
    colTimeLeft: 'Time Left',
    emptyTitle: 'No downloads in this category yet',
    emptyDesc: 'Click Add URL above or trigger a download from the browser extension.',
    legendHeading: 'Segment Progress Colors',
    legendDone: 'Completed',
    legendActive: 'Downloading',
    legendPending: 'Pending',
    statusQueued: 'Queued',
    statusDownloading: 'Downloading',
    statusPaused: 'Paused',
    statusCompleted: 'Complete',
    statusFailed: 'Failed',
    statusNeedsRefresh: 'Link Expired',
    openVideoBtn: 'Open Video',
    openFolderBtn: 'Folder',
    completedBannerPrefix: 'Download finished:',
    dismissBtn: 'Dismiss',
    copyDiagBtn: 'Copy Diagnostic Report',
    copyDiagDone: 'Report Copied',
    addUrlTitle: 'Add Download URL',
    addUrlPlaceholder: 'https://example.com/video.mp4',
    addUrlFormatLabel: 'Format',
    addUrlSubmit: 'Add Download',
    cancelBtn: 'Cancel',
    optionsTitle: 'Download Options',
    optOneClickTitle: '1-Click Instant Download (No Popups)',
    optOneClickDesc:
      'Starts browser captures immediately with zero confirmation dialogs and notifies on completion.',
    optDefaultFormatLabel: 'Default Download Format & Quality',
    optDefaultFormatDesc:
      'Used automatically for 1-click browser downloads and preselected when adding URLs.',
    optThemeLabel: 'Theme',
    optLangLabel: 'Language',
    optSummaryLabel: 'Active Behavior',
    optSummaryEnabled: 'Instant 1-click capture enabled (no popup prompts)',
    optSummaryDisabled: 'Standard confirmation dialogs enabled',
    closeBtn: 'Close',
    diagToggle: 'System Diagnostics & Managed Tools',
    ipcHeading: 'Browser Native Messaging',
    refreshBtn: 'Refresh',
    pipeLabel: 'Named Pipe',
    waitingIpc: 'Waiting for first message from the browser extension...',
    messageFrom: 'Source',
    toolsHeading: 'Managed Tools (SHA-256)',
    loadingTools: 'Loading tool manifest...',
    toolInstalled: 'Verified',
    toolCorrupted: 'Corrupted',
    toolMissing: 'Not Installed',
    toolsPreparingMsg: 'Preparing download tools in background for one-time setup...',
    toolsUpdateBtn: 'Check Tool Updates',
    toolsUpdatingBtn: 'Updating...',
  },
  ar: {
    subtitle: 'هاني منسي داونلود مانجر',
    quickSettingsTitle: 'اللغة والثيم',
    themeAuto: 'تلقائي',
    themeDaylight: 'نهاري',
    themeGraphite: 'داكن',
    tbAddUrl: 'إضافة رابط',
    tbResume: 'استئناف',
    tbStop: 'إيقاف',
    tbDelete: 'حذف',
    tbOptions: 'الإعدادات',
    instantPillOn: 'التحميل الفوري: مفعّل',
    instantPillOff: 'التحميل الفوري: متوقف',
    categoriesHeading: 'التصنيفات',
    catAll: 'كل التحميلات',
    catVideo: 'فيديو',
    catCompressed: 'ملفات مضغوطة',
    catDocuments: 'مستندات',
    catMusic: 'صوتيات',
    catPrograms: 'برامج',
    catUnfinished: 'غير مكتمل',
    catFinished: 'مكتمل',
    colFileName: 'اسم الملف',
    colSize: 'الحجم',
    colProgress: 'التقدم',
    colSpeed: 'السرعة',
    colTimeLeft: 'المتبقي',
    emptyTitle: 'لا توجد تحميلات في هذا التصنيف حاليًا',
    emptyDesc: 'اضغط على إضافة رابط بالأعلى أو ابدأ التحميل من إضافة المتصفح.',
    legendHeading: 'دليل ألوان شريط الأجزاء',
    legendDone: 'مكتمل',
    legendActive: 'جاري التحميل',
    legendPending: 'في الانتظار',
    statusQueued: 'في الانتظار',
    statusDownloading: 'جاري التحميل',
    statusPaused: 'متوقف',
    statusCompleted: 'مكتمل',
    statusFailed: 'فشل',
    statusNeedsRefresh: 'انتهت صلاحية الرابط',
    openVideoBtn: 'افتح الفيديو',
    openFolderBtn: 'المجلد',
    completedBannerPrefix: 'اكتمل التحميل:',
    dismissBtn: 'إخفاء',
    copyDiagBtn: 'نسخ تقرير تشخيصي',
    copyDiagDone: 'تم نسخ التقرير',
    addUrlTitle: 'إضافة رابط تحميل',
    addUrlPlaceholder: 'https://example.com/video.mp4',
    addUrlFormatLabel: 'الصيغة',
    addUrlSubmit: 'إضافة للتحميل',
    cancelBtn: 'إلغاء',
    optionsTitle: 'إعدادات التحميل',
    optOneClickTitle: 'التحميل الفوري بضغطة واحدة (بدون نوافذ)',
    optOneClickDesc:
      'يبدأ التحميل فورًا عند الضغط في المتصفح دون نوافذ منبثقة مزعجة مع إشعار عند الاكتمال.',
    optDefaultFormatLabel: 'الصيغة والجودة الافتراضية',
    optDefaultFormatDesc:
      'تُستخدم تلقائيًا عند التحميل السريع بضغطة واحدة ويمكن تغييرها عند إضافة رابط.',
    optThemeLabel: 'الثيم',
    optLangLabel: 'اللغة',
    optSummaryLabel: 'الوضع الحالي',
    optSummaryEnabled: 'التحميل الفوري بضغطة واحدة مفعّل بدون نوافذ',
    optSummaryDisabled: 'نوافذ التأكيد الكلاسيكية مفعّلة',
    closeBtn: 'إغلاق',
    diagToggle: 'التشخيص والأدوات المُدارة',
    ipcHeading: 'اتصال إضافة المتصفح',
    refreshBtn: 'تحديث',
    pipeLabel: 'قناة الاتصال',
    waitingIpc: 'في انتظار أول رسالة من إضافة المتصفح...',
    messageFrom: 'المصدر',
    toolsHeading: 'الأدوات المعتمدة',
    loadingTools: 'جاري تحميل قائمة الأدوات...',
    toolInstalled: 'مثبّت وموثّق',
    toolCorrupted: 'تالف',
    toolMissing: 'غير مثبّت',
    toolsPreparingMsg: 'جاري تجهيز وتثبيت أدوات التحميل في الخلفية لمرة واحدة...',
    toolsUpdateBtn: 'تحديث الأدوات',
    toolsUpdatingBtn: 'جاري التحديث...',
  },
};
