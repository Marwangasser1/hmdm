export type Lang = 'en' | 'ar';

export interface UiDictionary {
  subtitle: string;
  winMinimize: string;
  winMaximize: string;
  winRestore: string;
  winClose: string;
  themeAuto: string;
  themeDaylight: string;
  themeGraphite: string;
  tbAddUrl: string;
  tbResume: string;
  tbStop: string;
  tbStopAll: string;
  tbDelete: string;
  tbOptions: string;
  instantPillOn: string;
  instantPillOff: string;
  instantPillTip: string;
  searchPlaceholder: string;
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
  statusProbing: string;
  statusMuxing: string;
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
  // Download Dialog
  dlgAddTitle: string;
  dlgCaptureTitle: string;
  dlgUrlLabel: string;
  dlgUrlPlaceholder: string;
  dlgProbeBtn: string;
  dlgProbingMsg: string;
  dlgFastBadge: string;
  dlgDrmWarning: string;
  dlgQualitiesLabel: string;
  dlgPresetFallbackLabel: string;
  dlgFileNameLabel: string;
  dlgSaveToLabel: string;
  dlgBrowseBtn: string;
  dlgFreeSpace: string;
  dlgCategoryLabel: string;
  dlgResumableYes: string;
  dlgResumableNo: string;
  dlgStartNowBtn: string;
  dlgLaterBtn: string;
  cancelBtn: string;
  // Details Modal
  detailsTitle: string;
  detailsUrl: string;
  detailsSavePath: string;
  detailsDownloaded: string;
  detailsSpeed: string;
  detailsEta: string;
  detailsByteMap: string;
  detailsConnections: string;
  detailsConnColIdx: string;
  detailsConnColRange: string;
  detailsConnColDownloaded: string;
  detailsConnColSpeed: string;
  detailsConnColState: string;
  detailsNoSegments: string;
  // Context menu
  ctxOpenFile: string;
  ctxOpenFolder: string;
  ctxResume: string;
  ctxPause: string;
  ctxDetails: string;
  ctxCopyUrl: string;
  ctxDeleteEntry: string;
  ctxDeleteWithFile: string;
  // Options Modal
  optionsTitle: string;
  tabGeneral: string;
  tabConnection: string;
  tabBrowser: string;
  tabTools: string;
  optDownloadDirLabel: string;
  optDownloadDirDesc: string;
  optLowDiskWarning: string;
  optUseDrive: string;
  optSubfoldersLabel: string;
  optSubfoldersDesc: string;
  optOneClickTitle: string;
  optOneClickDesc: string;
  optDefaultFormatLabel: string;
  optDefaultFormatDesc: string;
  optThemeLabel: string;
  optLangLabel: string;
  optAutostartTitle: string;
  optAutostartDesc: string;
  optConnectionsLabel: string;
  optConnectionsDesc: string;
  optMaxConcurrentLabel: string;
  optMaxConcurrentDesc: string;
  optSpeedLimitLabel: string;
  optSpeedLimitDesc: string;
  optSpeedUnlimited: string;
  optSpeedUnitKbps: string;
  optAutoUpdateToolsTitle: string;
  optAutoUpdateToolsDesc: string;
  closeIconLabel: string;
  ipcHeading: string;
  ipcDesc: string;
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
  statusActiveCount: string;
  statusTotalSpeed: string;
  statusSaveDir: string;
}

export const DICTIONARY: Record<Lang, UiDictionary> = {
  en: {
    subtitle: 'Hany Mansi Download Manager',
    winMinimize: 'Minimize',
    winMaximize: 'Maximize',
    winRestore: 'Restore',
    winClose: 'Close to Tray',
    themeAuto: 'Auto',
    themeDaylight: 'Daylight',
    themeGraphite: 'Graphite',
    tbAddUrl: 'Add URL',
    tbResume: 'Resume',
    tbStop: 'Stop',
    tbStopAll: 'Stop All',
    tbDelete: 'Delete',
    tbOptions: 'Options',
    instantPillOn: '1-Click Instant: ON',
    instantPillOff: '1-Click Instant: OFF',
    instantPillTip: 'Click to toggle 1-Click Instant browser downloads',
    searchPlaceholder: 'Search downloads (Ctrl+F)...',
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
    emptyDesc: 'Click Add URL above or capture a download from the browser extension.',
    legendHeading: 'Multi-Segment Acceleration',
    legendDone: 'Completed',
    legendActive: 'Downloading',
    legendPending: 'Pending',
    statusQueued: 'Queued',
    statusDownloading: 'Downloading',
    statusProbing: 'Analyzing',
    statusMuxing: 'Merging Video & Audio',
    statusPaused: 'Paused',
    statusCompleted: 'Complete',
    statusFailed: 'Failed',
    statusNeedsRefresh: 'Link Expired',
    openVideoBtn: 'Open',
    openFolderBtn: 'Folder',
    completedBannerPrefix: 'Download finished:',
    dismissBtn: 'Dismiss',
    copyDiagBtn: 'Copy Diagnostic Report',
    copyDiagDone: 'Report Copied',
    dlgAddTitle: 'Add New Download',
    dlgCaptureTitle: 'Download File Info',
    dlgUrlLabel: 'Address (URL)',
    dlgUrlPlaceholder: 'https://example.com/file.mp4',
    dlgProbeBtn: 'Check Formats',
    dlgProbingMsg: 'Detecting file size & available video qualities...',
    dlgFastBadge: 'Fast Multi-Connection',
    dlgDrmWarning: 'DRM protection detected on this stream; downloading is not permitted.',
    dlgQualitiesLabel: 'Available Qualities & Formats',
    dlgPresetFallbackLabel: 'Format & Quality Preset',
    dlgFileNameLabel: 'Save File Name',
    dlgSaveToLabel: 'Save To Folder',
    dlgBrowseBtn: 'Browse...',
    dlgFreeSpace: 'free',
    dlgCategoryLabel: 'Category',
    dlgResumableYes: 'Resume Supported',
    dlgResumableNo: 'Single Stream',
    dlgStartNowBtn: 'Start Download',
    dlgLaterBtn: 'Download Later',
    cancelBtn: 'Cancel',
    detailsTitle: 'Download Progress & Connections',
    detailsUrl: 'Source URL',
    detailsSavePath: 'Save Path',
    detailsDownloaded: 'Downloaded',
    detailsSpeed: 'Speed',
    detailsEta: 'Time Left',
    detailsByteMap: 'File Segments Map',
    detailsConnections: 'Active Connections',
    detailsConnColIdx: '#',
    detailsConnColRange: 'Byte Range',
    detailsConnColDownloaded: 'Downloaded',
    detailsConnColSpeed: 'Speed',
    detailsConnColState: 'Status',
    detailsNoSegments: 'Single-stream or sidecar transfer active.',
    ctxOpenFile: 'Open File',
    ctxOpenFolder: 'Open Folder',
    ctxResume: 'Resume Download',
    ctxPause: 'Pause Download',
    ctxDetails: 'Download Details',
    ctxCopyUrl: 'Copy Source URL',
    ctxDeleteEntry: 'Remove from List',
    ctxDeleteWithFile: 'Delete Entry & File on Disk',
    optionsTitle: 'HMDM Options',
    tabGeneral: 'General',
    tabConnection: 'Speed & Connections',
    tabBrowser: 'Browser Bridge',
    tabTools: 'Tools & Updates',
    optDownloadDirLabel: 'Default Download Folder',
    optDownloadDirDesc: 'Choose where HMDM saves your downloads by default.',
    optLowDiskWarning: 'Low disk space on this drive',
    optUseDrive: 'Use',
    optSubfoldersLabel: 'Organize into category subfolders',
    optSubfoldersDesc: 'Save inside Video, Music, Documents, Compressed, and Programs folders.',
    optOneClickTitle: '1-Click Instant Download (No Popups)',
    optOneClickDesc:
      'When ON, browser captures start immediately. Turn OFF to always show the quality & save folder dialog.',
    optDefaultFormatLabel: 'Default Quality (for 1-Click Mode)',
    optDefaultFormatDesc: 'Used automatically when 1-Click Instant Download starts a video.',
    optThemeLabel: 'Theme',
    optLangLabel: 'Language',
    optAutostartTitle: 'Launch HMDM automatically with Windows',
    optAutostartDesc: 'Starts silently in the system tray so browser captures work anytime.',
    optConnectionsLabel: 'Max Connections Per Download',
    optConnectionsDesc:
      'Higher values accelerate direct downloads and YouTube/video streams using dynamic segment splitting.',
    optMaxConcurrentLabel: 'Max Simultaneous Downloads',
    optMaxConcurrentDesc: 'Maximum number of active jobs running at once.',
    optSpeedLimitLabel: 'Global Speed Limiter',
    optSpeedLimitDesc: 'Set 0 for unlimited full-bandwidth speed, or cap in KB/s.',
    optSpeedUnlimited: 'Unlimited',
    optSpeedUnitKbps: 'KB/s (0 = Unlimited)',
    optAutoUpdateToolsTitle: 'Update download engines automatically in background',
    optAutoUpdateToolsDesc:
      'Automatically keeps yt-dlp, deno, N_m3u8DL-RE, and ffmpeg up to date without manual clicks.',
    closeIconLabel: 'Close',
    ipcHeading: 'Browser Native Messaging',
    ipcDesc: 'Connect Edge or Chrome using the HMDM Browser Integration extension.',
    refreshBtn: 'Refresh',
    pipeLabel: 'Named Pipe',
    waitingIpc: 'Waiting for first message from the browser extension...',
    messageFrom: 'Source',
    toolsHeading: 'Managed Engines (SHA-256 Verified)',
    loadingTools: 'Loading tool manifest...',
    toolInstalled: 'Verified',
    toolCorrupted: 'Corrupted',
    toolMissing: 'Not Installed',
    toolsPreparingMsg: 'Updating download tools silently in background...',
    toolsUpdateBtn: 'Check Now',
    toolsUpdatingBtn: 'Updating...',
    statusActiveCount: 'Active',
    statusTotalSpeed: 'Total Speed',
    statusSaveDir: 'Save Folder',
  },
  ar: {
    subtitle: 'هاني منسي داونلود مانجر',
    winMinimize: 'تصغير',
    winMaximize: 'تكبير',
    winRestore: 'استعادة',
    winClose: 'إخفاء في شريط النظام',
    themeAuto: 'تلقائي',
    themeDaylight: 'نهاري',
    themeGraphite: 'داكن',
    tbAddUrl: 'إضافة رابط',
    tbResume: 'استئناف',
    tbStop: 'إيقاف',
    tbStopAll: 'إيقاف الكل',
    tbDelete: 'حذف',
    tbOptions: 'الإعدادات',
    instantPillOn: 'التحميل الفوري: مفعّل',
    instantPillOff: 'التحميل الفوري: متوقف',
    instantPillTip: 'اضغط للتبديل بين التحميل الفوري أو نافذة اختيار الجودة والمكان',
    searchPlaceholder: 'ابحث في التحميلات (Ctrl+F)...',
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
    legendHeading: 'تسريع التحميل متعدد الأجزاء',
    legendDone: 'مكتمل',
    legendActive: 'جاري التحميل',
    legendPending: 'في الانتظار',
    statusQueued: 'في الانتظار',
    statusDownloading: 'جاري التحميل',
    statusProbing: 'جاري الفحص',
    statusMuxing: 'جاري دمج الصوت والصورة',
    statusPaused: 'متوقف',
    statusCompleted: 'مكتمل',
    statusFailed: 'فشل',
    statusNeedsRefresh: 'انتهت صلاحية الرابط',
    openVideoBtn: 'فتح',
    openFolderBtn: 'المجلد',
    completedBannerPrefix: 'اكتمل التحميل:',
    dismissBtn: 'إخفاء',
    copyDiagBtn: 'نسخ تقرير تشخيصي',
    copyDiagDone: 'تم نسخ التقرير',
    dlgAddTitle: 'إضافة رابط تحميل جديد',
    dlgCaptureTitle: 'تفاصيل التحميل والجودة',
    dlgUrlLabel: 'الرابط (URL)',
    dlgUrlPlaceholder: 'https://example.com/video.mp4',
    dlgProbeBtn: 'فحص الجودات',
    dlgProbingMsg: 'جاري فحص حجم الملف والجودات المتاحة...',
    dlgFastBadge: 'تسريع متعدد الاتصالات',
    dlgDrmWarning: 'هذا الفيديو محمي بتقنية DRM ولا يمكن تحميله.',
    dlgQualitiesLabel: 'الجودات والصيغ المتاحة',
    dlgPresetFallbackLabel: 'الجودة والصيغة',
    dlgFileNameLabel: 'اسم الملف عند الحفظ',
    dlgSaveToLabel: 'مجلد الحفظ',
    dlgBrowseBtn: 'تغيير المجلد...',
    dlgFreeSpace: 'متاح',
    dlgCategoryLabel: 'التصنيف',
    dlgResumableYes: 'يدعم الاستئناف',
    dlgResumableNo: 'اتصال واحد',
    dlgStartNowBtn: 'بدء التحميل الآن',
    dlgLaterBtn: 'تحميل لاحقًا',
    cancelBtn: 'إلغاء',
    detailsTitle: 'تفاصيل التحميل والاتصالات',
    detailsUrl: 'رابط المصدر',
    detailsSavePath: 'مسار الحفظ',
    detailsDownloaded: 'تم تحميل',
    detailsSpeed: 'السرعة',
    detailsEta: 'الوقت المتبقي',
    detailsByteMap: 'خريطة أجزاء الملف',
    detailsConnections: 'الاتصالات النشطة',
    detailsConnColIdx: '#',
    detailsConnColRange: 'نطاق البايت',
    detailsConnColDownloaded: 'المُحمّل',
    detailsConnColSpeed: 'السرعة',
    detailsConnColState: 'الحالة',
    detailsNoSegments: 'جاري التحميل عبر مسار مفرد أو أداة مدمجة.',
    ctxOpenFile: 'فتح الملف',
    ctxOpenFolder: 'فتح المجلد وتحديد الملف',
    ctxResume: 'استئناف التحميل',
    ctxPause: 'إيقاف مؤقت',
    ctxDetails: 'تفاصيل الاتصالات والتقدم',
    ctxCopyUrl: 'نسخ رابط المصدر',
    ctxDeleteEntry: 'حذف من القائمة فقط',
    ctxDeleteWithFile: 'حذف من القائمة ومن القرص',
    optionsTitle: 'إعدادات HMDM',
    tabGeneral: 'عام والمجلد',
    tabConnection: 'السرعة والاتصالات',
    tabBrowser: 'ربط المتصفح',
    tabTools: 'المحركات والتحديثات',
    optDownloadDirLabel: 'مجلد التحميل الافتراضي',
    optDownloadDirDesc: 'اختر المكان الأساسي لحفظ ملفاتك المحملة.',
    optLowDiskWarning: 'المساحة الفارغة على هذا القرص منخفضة',
    optUseDrive: 'اختيار',
    optSubfoldersLabel: 'تنظيم الملفات داخل مجلدات فرعية حسب التصنيف',
    optSubfoldersDesc: 'يحفظ تلقائيًا داخل مجلدات Video وMusic وDocuments وغيرها.',
    optOneClickTitle: 'التحميل الفوري بضغطة واحدة (بدون نوافذ)',
    optOneClickDesc:
      'عند تفعيله يبدأ التحميل فورًا من المتصفح. أوقفه لتظهر نافذة اختيار الجودة والمكان قبل كل تحميل.',
    optDefaultFormatLabel: 'الجودة الافتراضية (لوضع الضغطة الواحدة)',
    optDefaultFormatDesc: 'تُستخدم تلقائيًا عندما يبدأ التحميل الفوري بضغطة واحدة.',
    optThemeLabel: 'الثيم',
    optLangLabel: 'اللغة',
    optAutostartTitle: 'تشغيل HMDM تلقائيًا مع بدء الويندوز',
    optAutostartDesc: 'يعمل في الخلفية بشريط النظام ليكون جاهزًا لأي تحميل من المتصفح.',
    optConnectionsLabel: 'عدد الاتصالات لكل تحميل',
    optConnectionsDesc:
      'كلما زاد العدد مع التقسيم الديناميكي زادت سرعة التحميل للملفات والفيديوهات.',
    optMaxConcurrentLabel: 'أقصى عدد للتحميلات المتزامنة',
    optMaxConcurrentDesc: 'عدد الملفات التي يمكن تحميلها في نفس الوقت.',
    optSpeedLimitLabel: 'تحديد أقصى سرعة للتحميل',
    optSpeedLimitDesc: 'اتركه 0 للسرعة الكاملة دون قيود، أو حدد السرعة بالكيلوبايت/ثانية.',
    optSpeedUnlimited: 'بلا حدود',
    optSpeedUnitKbps: 'KB/s (0 = بلا حدود)',
    optAutoUpdateToolsTitle: 'تحديث محركات التحميل تلقائيًا في الخلفية',
    optAutoUpdateToolsDesc:
      'يحدّث yt-dlp وdeno وN_m3u8DL-RE وffmpeg تلقائيًا دون الحاجة لأي تدخل يدوي.',
    closeIconLabel: 'إغلاق',
    ipcHeading: 'اتصال إضافة المتصفح',
    ipcDesc: 'حالة الربط المباشر مع إضافة HMDM في Edge أو Chrome.',
    refreshBtn: 'تحديث',
    pipeLabel: 'قناة الاتصال',
    waitingIpc: 'في انتظار أول رسالة من إضافة المتصفح...',
    messageFrom: 'المصدر',
    toolsHeading: 'المحركات المعتمدة (SHA-256)',
    loadingTools: 'جاري تحميل قائمة الأدوات...',
    toolInstalled: 'مثبّت وموثّق',
    toolCorrupted: 'تالف',
    toolMissing: 'غير مثبّت',
    toolsPreparingMsg: 'جاري تحديث محركات التحميل تلقائيًا في الخلفية...',
    toolsUpdateBtn: 'فحص الآن',
    toolsUpdatingBtn: 'جاري التحديث...',
    statusActiveCount: 'نشط',
    statusTotalSpeed: 'السرعة الكلية',
    statusSaveDir: 'مجلد الحفظ',
  },
};
