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
  tbBatch: string;
  tbGrabber: string;
  tbScheduler: string;
  tbRefreshLink: string;
  tbMediaTools: string;
  tbMiniWindow: string;
  tbDensityToggle: string;
  tbThemeCycle: string;
  tbLangToggle: string;
  tbOneClickToggle: string;
  densityLabel: string;
  densityComfortable: string;
  densityCompact: string;
  instantPillOn: string;
  instantPillOff: string;
  instantPillTip: string;
  searchPlaceholder: string;
  categoriesHeading: string;
  catAll: string;
  catVideo: string;
  catImages: string;
  catCompressed: string;
  catDocuments: string;
  catMusic: string;
  catPrograms: string;
  catTorrent: string;
  catQueued: string;
  catUnfinished: string;
  catFinished: string;
  catNeedsRefresh: string;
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
  legendFailed: string;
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
  clipboardDetectedPrefix: string;
  clipboardAddBtn: string;
  clipboardKindFile: string;
  clipboardKindMedia: string;
  clipboardKindMagnet: string;
  copyDiagBtn: string;
  copyDiagDone: string;
  // Post Actions
  postActionLabel: string;
  postActionNone: string;
  postActionOpenFile: string;
  postActionOpenFolder: string;
  postActionLock: string;
  postActionSleep: string;
  postActionHibernate: string;
  postActionShutdown: string;
  postActionHint: string;
  // Download Dialog
  dlgAddTitle: string;
  dlgCaptureTitle: string;
  dlgUrlLabel: string;
  dlgUrlPlaceholder: string;
  dlgProbeBtn: string;
  dlgProbingMsg: string;
  dlgProbingTorrent: string;
  dlgFastBadge: string;
  dlgDrmWarning: string;
  dlgQualitiesLabel: string;
  dlgPresetFallbackLabel: string;
  dlgFileNameLabel: string;
  dlgSaveToLabel: string;
  dlgBrowseBtn: string;
  dlgFreeSpace: string;
  dlgSpaceInsufficient: string;
  dlgFat32Warning: string;
  dlgCategoryLabel: string;
  dlgCategoryDirRemembered: string;
  dlgQueueLabel: string;
  dlgMainQueueDefault: string;
  dlgConnectionsLabel: string;
  dlgPostActionLabel: string;
  dlgTorrentFilesLabel: string;
  dlgTorrentSelectedCount: string;
  dlgSelectAll: string;
  dlgSelectNone: string;
  dlgTorrentStopSeeding: string;
  dlgTorrentStopSeedingDesc: string;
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
  ctxRefreshLink: string;
  ctxMediaTools: string;
  ctxDeleteEntry: string;
  ctxDeleteWithFile: string;
  // Options Modal (6 Tabs)
  optionsTitle: string;
  tabGeneral: string;
  tabConnection: string;
  tabSecurity: string;
  tabBrowser: string;
  tabTools: string;
  tabAbout: string;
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
  optDensityLabel: string;
  optAutostartTitle: string;
  optAutostartDesc: string;
  // Smart Clipboard Monitor
  optClipboardTitle: string;
  optClipboardDesc: string;
  optClipboardEnableLabel: string;
  optClipboardEnableDesc: string;
  optClipboardDirectFilesLabel: string;
  optClipboardMediaUrlsLabel: string;
  optClipboardMagnetsLabel: string;
  optClipboardIgnoredDomainsLabel: string;
  optClipboardIgnoredDomainsPlaceholder: string;
  optClipboardDedupeTtlLabel: string;
  optClipboardSaveBtn: string;
  optClipboardSavingBtn: string;
  optClipboardSavedNotice: string;
  optClipboardSafetyNote: string;
  // Per-Site Custom Rules
  optSiteRulesTitle: string;
  optSiteRulesDesc: string;
  optSiteRulesEmpty: string;
  optSiteRulesAddHeading: string;
  optSiteRulesEditHeading: string;
  optSiteRulesHostLabel: string;
  optSiteRulesHostPlaceholder: string;
  optSiteRulesMaxConnLabel: string;
  optSiteRulesMaxConnPlaceholder: string;
  optSiteRulesSpeedLimitLabel: string;
  optSiteRulesSpeedLimitPlaceholder: string;
  optSiteRulesSaveDirLabel: string;
  optSiteRulesSaveDirPlaceholder: string;
  optSiteRulesHeadersLabel: string;
  optSiteRulesHeadersPlaceholder: string;
  optSiteRulesHeadersSavedHint: string;
  optSiteRulesHeadersClearLabel: string;
  optSiteRulesDisableFloatingLabel: string;
  optSiteRulesBypassInterceptLabel: string;
  optSiteRulesNotesLabel: string;
  optSiteRulesNotesPlaceholder: string;
  optSiteRulesSaveBtn: string;
  optSiteRulesUpdateBtn: string;
  optSiteRulesSavingBtn: string;
  optSiteRulesCancelEditBtn: string;
  optSiteRulesEditBtn: string;
  optSiteRulesDeleteBtn: string;
  optSiteRulesSavedNotice: string;
  optSiteRulesDeletedNotice: string;
  optSiteRulesBadgeFloatingOff: string;
  optSiteRulesBadgeBypass: string;
  optSiteRulesBadgeHeaders: string;
  optConnectionsLabel: string;
  optConnectionsDesc: string;
  optMaxConcurrentLabel: string;
  optMaxConcurrentDesc: string;
  optSpeedLimitLabel: string;
  optSpeedLimitDesc: string;
  optSpeedUnlimited: string;
  optSpeedUnitKbps: string;
  optDebridTimeoutLabel: string;
  optDebridTimeoutDesc: string;
  optSecondsUnit: string;
  optH264CompatTitle: string;
  optH264CompatDesc: string;
  optFallback404Title: string;
  optFallback404Desc: string;
  optSiteLimitsHeading: string;
  optSiteLimitsDesc: string;
  optSiteLimitsEmpty: string;
  optSiteColHost: string;
  optSiteColMaxConn: string;
  optSiteColOkCount: string;
  optSiteClearBtn: string;
  // Proxy & HTTP/2 Network Card
  optProxyTitle: string;
  optProxyDesc: string;
  optProxyModeLabel: string;
  optProxyModeSystem: string;
  optProxyModeDirect: string;
  optProxyModeManual: string;
  optProxySchemeLabel: string;
  optProxyHostLabel: string;
  optProxyPortLabel: string;
  optProxyUsernameLabel: string;
  optProxyPasswordLabel: string;
  optProxyPasswordSavedPlaceholder: string;
  optProxyPasswordPlaceholder: string;
  optProxyClearPasswordLabel: string;
  optProxyNoProxyLabel: string;
  optProxyNoProxyDesc: string;
  optProxyTorrentSocksNote: string;
  optProxySaveBtn: string;
  optProxySavingBtn: string;
  optProxySavedNotice: string;
  optProxyTestBtn: string;
  optProxyTestingBtn: string;
  optProxyLatencySuffix: string;
  optHttp2Title: string;
  optHttp2Desc: string;
  // Security & Torrent Tab
  optSafetyShieldTitle: string;
  optSafetyShieldDesc: string;
  optSafetyShieldBadge: string;
  optSafetyCatAdult: string;
  optSafetyCatGambling: string;
  optSafetyCatMalware: string;
  optSafetyCatMasquerading: string;
  optVisualNsfwTitle: string;
  optVisualNsfwDesc: string;
  optVisualNsfwInstalled: string;
  optVisualNsfwNotDownloaded: string;
  optVisualNsfwChecking: string;
  optVisualNsfwDownloadBtn: string;
  optVisualNsfwDownloadingBtn: string;
  optVisualNsfwOfflineNote: string;
  optSocialProtectTitle: string;
  optSocialProtectDesc: string;
  optSocialProtectBadge: string;
  optDefenderTitle: string;
  optDefenderDesc: string;
  optMotwTitle: string;
  optMotwDesc: string;
  optMotwActiveBadge: string;
  optTorrentSeedingTitle: string;
  optTorrentSeedingDesc: string;
  // Browser Integration Tab
  optBrowserDiagHeading: string;
  optBrowserDiagDesc: string;
  optBrowserRepairBtn: string;
  optBrowserRepairAllBtn: string;
  optBrowserRepairing: string;
  optBrowserRepaired: string;
  optBrowserStatusOk: string;
  optBrowserStatusNeedsRepair: string;
  optBrowserStatusNotInstalled: string;
  optBrowserNmh: string;
  optBrowserManifest: string;
  optBrowserBinary: string;
  optChromeGuideTitle: string;
  optChromeGuideBadge: string;
  optChromeGuideDesc: string;
  optChromeStep1: string;
  optChromeStep2: string;
  optChromeOpenFolderBtn: string;
  optFreeStoresHeading: string;
  optFreeStoresDesc: string;
  optStoreFreeBadge: string;
  // Tools & Updates Tab
  optAutoUpdateToolsTitle: string;
  optAutoUpdateToolsDesc: string;
  appUpdateHeading: string;
  appUpdateCurrentLabel: string;
  appUpdateInstalledBadge: string;
  appUpdatePortableBadge: string;
  appUpdateAutoCheckTitle: string;
  appUpdateAutoCheckDesc: string;
  appUpdateCheckBtn: string;
  appUpdateCheckingBtn: string;
  appUpdateUpToDate: string;
  appUpdateNoRelease: string;
  appUpdateAvailablePrefix: string;
  appUpdateInstallBtn: string;
  appUpdateDownloadPortableBtn: string;
  appUpdatePortableHint: string;
  appUpdateLaterBtn: string;
  appUpdateDetailsBtn: string;
  appUpdateDownloading: string;
  appUpdatePausing: string;
  appUpdateInstalling: string;
  appUpdateActiveWarnTitle: string;
  appUpdateConfirmPauseBtn: string;
  appUpdateReleaseNotesLabel: string;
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
  // About & Support Tab
  aboutTagline: string;
  aboutVersionLabel: string;
  aboutLicenseLabel: string;
  aboutLicenseValue: string;
  aboutPrivacyTitle: string;
  aboutPrivacyDesc: string;
  supportHeading: string;
  supportDesc: string;
  supportUsdtTitle: string;
  supportUsdtNetworkBadge: string;
  supportUsdtWarning: string;
  supportInstapayTitle: string;
  supportInstapayDesc: string;
  copyAddressBtn: string;
  copiedBtn: string;
  // Status Bar
  statusActiveCount: string;
  statusTotalSpeed: string;
  statusSaveDir: string;
  // Bottom Inspector
  inspectorTitle: string;
  inspectorCollapse: string;
  inspectorExpand: string;
  inspectorSelectHint: string;
  inspectorTabConnections: string;
  inspectorTabSpeed: string;
  inspectorTabInfo: string;
  inspectorTabCompletion: string;
  inspectorSpectralMap: string;
  inspectorSpeedCurrent: string;
  inspectorSpeedPeak: string;
  inspectorSpeedAvg: string;
  inspectorSpeedNoData: string;
  inspectorEngineLabel: string;
  inspectorAvLabel: string;
  inspectorAvClean: string;
  inspectorAvPending: string;
  inspectorAvThreat: string;
  inspectorAvSkipped: string;
  inspectorAvError: string;
  inspectorRefreshLinkBtn: string;
  inspectorMediaToolsBtn: string;
  inspectorMediaToolsDisabledTip: string;
  inspectorCopyUrlBtn: string;
  inspectorCopied: string;
  inspectorPeersLabel: string;
  inspectorUploadLabel: string;
  // Mini Window
  miniTitle: string;
  miniActiveJobs: string;
  miniIdle: string;
  miniExpandBtn: string;
  miniCloseBtn: string;
  miniPauseBtn: string;
  miniResumeBtn: string;
  miniNoActive: string;
  // Batch Modal
  batchTitle: string;
  batchTabPattern: string;
  batchTabPaste: string;
  batchFirstUrlLabel: string;
  batchFirstUrlPlaceholder: string;
  batchDetectedBanner: string;
  batchEndNumberLabel: string;
  batchApplySequenceBtn: string;
  batchPatternLabel: string;
  batchPatternPlaceholder: string;
  batchPatternHelp: string;
  batchSmartProbeBtn: string;
  batchSmartProbing: string;
  batchSmartProbeFound: string;
  batchPreviewHeading: string;
  batchTotalUrls: string;
  batchPasteLabel: string;
  batchPastePlaceholder: string;
  batchUniqueUrls: string;
  batchEnqueueBtn: string;
  batchEnqueuing: string;
  batchEmptyError: string;
  // Site Grabber Modal
  grabberTitle: string;
  grabberStep1: string;
  grabberStep2: string;
  grabberStep3: string;
  grabberStep4: string;
  grabberUrlLabel: string;
  grabberUrlPlaceholder: string;
  grabberDepthLabel: string;
  grabberDepth0: string;
  grabberDepth1: string;
  grabberDepth2: string;
  grabberScanBtn: string;
  grabberScanning: string;
  grabberFilterHeading: string;
  grabberFilterAll: string;
  grabberFilterVideo: string;
  grabberFilterDocs: string;
  grabberFilterAudio: string;
  grabberFilterArchives: string;
  grabberFilterImages: string;
  grabberFilterCustom: string;
  grabberCustomExtPlaceholder: string;
  grabberSearchPlaceholder: string;
  grabberSelectedCount: string;
  grabberNoLinks: string;
  grabberBackBtn: string;
  grabberNextBtn: string;
  grabberEnqueueBtn: string;
  grabberEnqueuing: string;
  grabberPageSource: string;
  // Scheduler Modal
  schedulerTitle: string;
  schedulerQueuesHeading: string;
  schedulerNewQueueBtn: string;
  schedulerDeleteQueueBtn: string;
  schedulerStartQueueBtn: string;
  schedulerStopQueueBtn: string;
  schedulerQueueNameLabel: string;
  schedulerMaxConcurrentLabel: string;
  schedulerEnableToggle: string;
  schedulerStartTimeLabel: string;
  schedulerStopTimeLabel: string;
  schedulerOvernightHint: string;
  schedulerDaysLabel: string;
  schedulerRetryLabel: string;
  schedulerMoveFailedLabel: string;
  schedulerPostActionLabel: string;
  schedulerSaveBtn: string;
  schedulerSaving: string;
  schedulerSaved: string;
  schedulerDaySun: string;
  schedulerDayMon: string;
  schedulerDayTue: string;
  schedulerDayWed: string;
  schedulerDayThu: string;
  schedulerDayFri: string;
  schedulerDaySat: string;
  // Refresh Link Modal
  refreshTitle: string;
  refreshDesc: string;
  refreshKeptProgress: string;
  refreshOpenPageBtn: string;
  refreshNewUrlLabel: string;
  refreshNewUrlPlaceholder: string;
  refreshPasteBtn: string;
  refreshOverlapNote: string;
  refreshApplyBtn: string;
  refreshApplying: string;
  // Media Tools Modal
  mediaTitle: string;
  mediaSourceFile: string;
  mediaTabConvert: string;
  mediaTabCompress: string;
  mediaPresetMp4: string;
  mediaPresetMp4Desc: string;
  mediaPresetMkv: string;
  mediaPresetMkvDesc: string;
  mediaPresetMp3: string;
  mediaPresetMp3Desc: string;
  mediaPresetM4a: string;
  mediaPresetM4aDesc: string;
  mediaCompressLight: string;
  mediaCompressLightDesc: string;
  mediaCompressBalanced: string;
  mediaCompressBalancedDesc: string;
  mediaCompressWhatsapp: string;
  mediaCompressWhatsappDesc: string;
  mediaRunBtn: string;
  mediaRunning: string;
  mediaDoneMsg: string;
  mediaOpenOutputBtn: string;
  mediaFailedMsg: string;
  // Remote ZIP Preview Modal
  dlgPreviewZipBtn: string;
  zipPreviewTitle: string;
  zipArchiveUrlLabel: string;
  zipTotalSizeLabel: string;
  zipFetchedSizeLabel: string;
  zipTotalEntriesLabel: string;
  zipSavedBandwidthBadge: string;
  zipLoadingMsg: string;
  zipRetryBtn: string;
  zipSearchPlaceholder: string;
  zipSelectAllBtn: string;
  zipSelectNoneBtn: string;
  zipColPath: string;
  zipColUncompressed: string;
  zipColCompressed: string;
  zipBadgeEncrypted: string;
  zipBadgeDirectory: string;
  zipEmptyFilter: string;
  zipEmptyArchive: string;
  zipSaveToLabel: string;
  zipDownloadSelectedBtn: string;
  zipFilesUnit: string;
  zipFileUnitSingular: string;
  zipExtractingMsg: string;
  zipExtractDonePrefix: string;
  zipExtractFailedSuffix: string;
  zipOpenFolderBtn: string;
  zipCloseBtn: string;
  zipSelectionEmptyError: string;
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
    tbBatch: 'Batch',
    tbGrabber: 'Site Grabber',
    tbScheduler: 'Scheduler',
    tbRefreshLink: 'Refresh Link',
    tbMediaTools: 'Media Tools',
    tbMiniWindow: 'Toggle Mini Status Window',
    tbDensityToggle: 'Switch Row Density (Comfortable / Compact)',
    tbThemeCycle: 'Cycle Theme (Auto / Daylight / Graphite)',
    tbLangToggle: 'Switch Language (EN / العربية)',
    tbOneClickToggle: 'Toggle 1-Click Instant Download',
    densityLabel: 'Table Density',
    densityComfortable: 'Comfortable',
    densityCompact: 'Compact',
    instantPillOn: '1-Click Instant: ON',
    instantPillOff: '1-Click Instant: OFF',
    instantPillTip: 'Click to toggle 1-Click Instant browser downloads',
    searchPlaceholder: 'Search downloads (Ctrl+F)...',
    categoriesHeading: 'Categories',
    catAll: 'All Downloads',
    catVideo: 'Video',
    catImages: 'Images',
    catCompressed: 'Compressed',
    catDocuments: 'Documents',
    catMusic: 'Music',
    catPrograms: 'Programs',
    catTorrent: 'Torrents',
    catQueued: 'Queued',
    catUnfinished: 'Unfinished',
    catFinished: 'Finished',
    catNeedsRefresh: 'Needs Refresh',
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
    legendFailed: 'Failed',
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
    clipboardDetectedPrefix: 'Download link detected in clipboard:',
    clipboardAddBtn: 'Add Download',
    clipboardKindFile: 'File',
    clipboardKindMedia: 'Media',
    clipboardKindMagnet: 'Magnet',
    copyDiagBtn: 'Copy Diagnostic Report',
    copyDiagDone: 'Report Copied',
    postActionLabel: 'Action On Completion',
    postActionNone: 'Do Nothing',
    postActionOpenFile: 'Open File',
    postActionOpenFolder: 'Open Folder',
    postActionLock: 'Lock PC',
    postActionSleep: 'Sleep PC',
    postActionHibernate: 'Hibernate PC',
    postActionShutdown: 'Shut Down PC (30s countdown)',
    postActionHint: 'Power actions run only when this download (or queue) completes cleanly.',
    dlgAddTitle: 'Add New Download',
    dlgCaptureTitle: 'Download File Info',
    dlgUrlLabel: 'Address (URL or Magnet)',
    dlgUrlPlaceholder: 'https://example.com/file.mp4 or magnet:?xt=urn:btih:...',
    dlgProbeBtn: 'Analyze',
    dlgProbingMsg: 'Detecting file size & available video qualities...',
    dlgProbingTorrent: 'Reading torrent metadata & file list...',
    dlgFastBadge: 'Fast Multi-Connection',
    dlgDrmWarning: 'DRM protection detected on this stream; downloading is not permitted.',
    dlgQualitiesLabel: 'Available Qualities & Formats',
    dlgPresetFallbackLabel: 'Format & Quality Preset',
    dlgFileNameLabel: 'Save File Name',
    dlgSaveToLabel: 'Save To Folder',
    dlgBrowseBtn: 'Browse...',
    dlgFreeSpace: 'free',
    dlgSpaceInsufficient: 'Insufficient free space on target drive for this download!',
    dlgFat32Warning: 'FAT32 drive detected: files larger than 4 GB cannot be saved on FAT32.',
    dlgCategoryLabel: 'Category',
    dlgCategoryDirRemembered: 'Folder remembered for category',
    dlgQueueLabel: 'Queue',
    dlgMainQueueDefault: 'Main Queue',
    dlgConnectionsLabel: 'Connections',
    dlgPostActionLabel: 'On Completion',
    dlgTorrentFilesLabel: 'Torrent Contents',
    dlgTorrentSelectedCount: 'selected',
    dlgSelectAll: 'Select All',
    dlgSelectNone: 'Select None',
    dlgTorrentStopSeeding: 'Stop seeding automatically at 100%',
    dlgTorrentStopSeedingDesc: 'Recommended: stops uploading as soon as all selected files finish.',
    dlgResumableYes: 'Resumable',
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
    ctxRefreshLink: 'Refresh Expired Link',
    ctxMediaTools: 'Convert / Compress (FFmpeg)',
    ctxDeleteEntry: 'Remove from List',
    ctxDeleteWithFile: 'Delete Entry & File on Disk',
    optionsTitle: 'HMDM Options',
    tabGeneral: 'General',
    tabConnection: 'Speed & Engine',
    tabSecurity: 'Security & Torrent',
    tabBrowser: 'Browser',
    tabTools: 'Tools & Updates',
    tabAbout: 'About & Support',
    optDownloadDirLabel: 'Default Download Folder',
    optDownloadDirDesc: 'Choose where HMDM saves your downloads by default.',
    optLowDiskWarning: 'Low disk space on this drive',
    optUseDrive: 'Use',
    optSubfoldersLabel: 'Organize into category subfolders',
    optSubfoldersDesc: 'Save inside Video, Images, Music, Documents, Compressed, and Programs folders.',
    optOneClickTitle: '1-Click Instant Download (No Popups)',
    optOneClickDesc:
      'When ON, browser captures start immediately. Turn OFF to always show the quality & save folder dialog.',
    optDefaultFormatLabel: 'Default Quality (for 1-Click Mode)',
    optDefaultFormatDesc: 'Used automatically when 1-Click Instant Download starts a video.',
    optThemeLabel: 'Theme',
    optLangLabel: 'Language',
    optDensityLabel: 'Density',
    optAutostartTitle: 'Launch HMDM automatically with Windows',
    optAutostartDesc: 'Starts silently in the system tray so browser captures work anytime.',
    optClipboardTitle: 'Smart Clipboard Monitor (Opt-In)',
    optClipboardDesc:
      'Watches your clipboard for downloadable file links, video pages, or magnet URIs and offers a 1-click banner inside HMDM. Off by default.',
    optClipboardEnableLabel: 'Monitor clipboard for downloadable URLs',
    optClipboardEnableDesc:
      'Never triggers on normal text or URLs copied from inside HMDM. Zero clipboard reads while turned off.',
    optClipboardDirectFilesLabel: 'Direct downloadable files (.zip, .mp4, .iso, .pdf, ...)',
    optClipboardMediaUrlsLabel: 'Media & streaming URLs (YouTube, Vimeo, HLS/DASH, ...)',
    optClipboardMagnetsLabel: 'BitTorrent Magnet links (magnet:?xt=urn:btih:...)',
    optClipboardIgnoredDomainsLabel: 'Ignored Domains (comma-separated)',
    optClipboardIgnoredDomainsPlaceholder: 'internal.corp, docs.example.com',
    optClipboardDedupeTtlLabel: 'Duplicate suppression window (seconds)',
    optClipboardSaveBtn: 'Save Clipboard Settings',
    optClipboardSavingBtn: 'Saving...',
    optClipboardSavedNotice: 'Clipboard monitor settings saved.',
    optClipboardSafetyNote:
      'Always protected by the built-in Content Safety Shield (+18, Gambling, Malware/Phishing, Masquerading Executables).',
    optSiteRulesTitle: 'Per-Site Custom Rules',
    optSiteRulesDesc:
      'Override connections, speed limits, save folder, DPAPI-encrypted request headers, or browser extension behavior per domain (exact host or *.domain wildcard).',
    optSiteRulesEmpty: 'No per-site custom rules configured yet.',
    optSiteRulesAddHeading: 'Add Site Rule',
    optSiteRulesEditHeading: 'Edit Site Rule',
    optSiteRulesHostLabel: 'Host Pattern',
    optSiteRulesHostPlaceholder: 'example.com or *.cdn.example.com',
    optSiteRulesMaxConnLabel: 'Max Connections (1–32)',
    optSiteRulesMaxConnPlaceholder: 'Default',
    optSiteRulesSpeedLimitLabel: 'Speed Limit (KB/s)',
    optSiteRulesSpeedLimitPlaceholder: 'Default',
    optSiteRulesSaveDirLabel: 'Custom Save Folder (optional)',
    optSiteRulesSaveDirPlaceholder: 'Use default download folder',
    optSiteRulesHeadersLabel: 'Custom Request Headers JSON (optional, DPAPI encrypted)',
    optSiteRulesHeadersPlaceholder: '{"X-Api-Key": "token", "User-Agent": "CustomUA/1.0"}',
    optSiteRulesHeadersSavedHint: 'Saved encrypted headers (leave blank to keep):',
    optSiteRulesHeadersClearLabel: 'Clear saved custom headers',
    optSiteRulesDisableFloatingLabel: 'Disable floating download button on this site',
    optSiteRulesBypassInterceptLabel: 'Bypass browser download interception & clipboard prompt',
    optSiteRulesNotesLabel: 'Notes (optional)',
    optSiteRulesNotesPlaceholder: 'Optional label or reason for this rule',
    optSiteRulesSaveBtn: 'Add Site Rule',
    optSiteRulesUpdateBtn: 'Update Site Rule',
    optSiteRulesSavingBtn: 'Saving...',
    optSiteRulesCancelEditBtn: 'Cancel Edit',
    optSiteRulesEditBtn: 'Edit',
    optSiteRulesDeleteBtn: 'Delete',
    optSiteRulesSavedNotice: 'Site rule saved.',
    optSiteRulesDeletedNotice: 'Site rule deleted.',
    optSiteRulesBadgeFloatingOff: 'No Floating Btn',
    optSiteRulesBadgeBypass: 'Bypass Intercept',
    optSiteRulesBadgeHeaders: 'Encrypted Headers',
    optConnectionsLabel: 'Max Connections Per Download',
    optConnectionsDesc:
      'Higher values accelerate direct downloads and video streams using dynamic in-half splitting (1–32).',
    optMaxConcurrentLabel: 'Max Simultaneous Downloads',
    optMaxConcurrentDesc: 'Maximum number of active jobs running at once.',
    optSpeedLimitLabel: 'Global Speed Limiter',
    optSpeedLimitDesc: 'Set 0 for unlimited full-bandwidth speed, or cap in KB/s.',
    optSpeedUnlimited: 'Unlimited',
    optSpeedUnitKbps: 'KB/s (0 = Unlimited)',
    optDebridTimeoutLabel: 'Debrid / Cloud Slow Server Header Timeout',
    optDebridTimeoutDesc:
      'Wait longer for cloud/debrid hosts that prepare links before sending response headers (default 120s).',
    optSecondsUnit: 'seconds',
    optH264CompatTitle: 'Prefer H.264 / AAC Video Compatibility',
    optH264CompatDesc:
      'Ensures downloaded MP4 videos play smoothly in Windows Media Player, phones, and WhatsApp.',
    optFallback404Title: 'Auto-Fallback to Browser on 404 / 410 One-Time Links',
    optFallback404Desc:
      'If a single-use link expires immediately at 0 bytes, bypass interception so the browser saves it directly.',
    optSiteLimitsHeading: 'Learned Per-Site Connection Limits',
    optSiteLimitsDesc:
      'HMDM automatically steps down connections for servers that throttle or return 429/503, and gradually recovers after clean finishes.',
    optSiteLimitsEmpty: 'No custom per-site connection limits learned yet.',
    optSiteColHost: 'Host',
    optSiteColMaxConn: 'Max Connections',
    optSiteColOkCount: 'Clean Finishes',
    optSiteClearBtn: 'Clear',
    optProxyTitle: 'Proxy & Network',
    optProxyDesc:
      'Route downloads, video probes, and sidecars through System, Direct, or Manual proxy with DPAPI-encrypted credentials.',
    optProxyModeLabel: 'Proxy Mode',
    optProxyModeSystem: 'System Proxy',
    optProxyModeDirect: 'Direct (No Proxy)',
    optProxyModeManual: 'Manual Proxy',
    optProxySchemeLabel: 'Scheme',
    optProxyHostLabel: 'Host',
    optProxyPortLabel: 'Port',
    optProxyUsernameLabel: 'Username (optional)',
    optProxyPasswordLabel: 'Password (optional)',
    optProxyPasswordSavedPlaceholder: '•••••••• (saved)',
    optProxyPasswordPlaceholder: 'Enter proxy password',
    optProxyClearPasswordLabel: 'Clear saved password',
    optProxyNoProxyLabel: 'Bypass / No Proxy',
    optProxyNoProxyDesc: 'Comma-separated hosts that bypass the proxy (e.g. localhost, 127.0.0.1, *.local).',
    optProxyTorrentSocksNote:
      'Note: BitTorrent (librqbit) only supports SOCKS5 proxies. HTTP/HTTPS manual proxies apply to HTTP downloads and video sidecars; BitTorrent will use direct/system connections.',
    optProxySaveBtn: 'Save Proxy',
    optProxySavingBtn: 'Saving...',
    optProxySavedNotice: 'Proxy settings saved.',
    optProxyTestBtn: 'Test Connection',
    optProxyTestingBtn: 'Testing...',
    optProxyLatencySuffix: 'ms',
    optHttp2Title: 'Enable HTTP/2 Multiplexing (Optional)',
    optHttp2Desc:
      'Off by default so HTTP/1.1 multi-connection segmentation delivers maximum throughput. Turn on only if a server or proxy specifically benefits from HTTP/2.',
    optSafetyShieldTitle: 'Content Safety Shield (Always-On)',
    optSafetyShieldDesc:
      'Built-in mandatory protection that blocks unsafe domains, age-restricted streams, and deceptive double-extension executables offline with zero telemetry. Cannot be disabled.',
    optSafetyShieldBadge: 'Always Active',
    optSafetyCatAdult: 'Adult +18',
    optSafetyCatGambling: 'Gambling',
    optSafetyCatMalware: 'Malware & Phishing',
    optSafetyCatMasquerading: 'Masquerading Executables',
    optVisualNsfwTitle: 'Local Visual AI Filter (ONNX)',
    optVisualNsfwDesc:
      'Scans completed raster images 100% locally on your CPU using an offline quantized ONNX vision model and automatically deletes explicit (+18) images.',
    optVisualNsfwInstalled: 'Installed',
    optVisualNsfwNotDownloaded: 'Not Downloaded',
    optVisualNsfwChecking: 'Checking...',
    optVisualNsfwDownloadBtn: 'Download Local AI Model',
    optVisualNsfwDownloadingBtn: 'Downloading & Verifying SHA-256...',
    optVisualNsfwOfflineNote: '100% offline local inference — no images ever leave your PC.',
    optSocialProtectTitle: 'Social Account Lock Protection (ACCOUNT_LOCK_SITES)',
    optSocialProtectDesc:
      'HMDM never forwards browser session cookies to yt-dlp on sensitive social networks so your accounts stay safe from suspicious-activity locks.',
    optSocialProtectBadge: 'Always Protected',
    optDefenderTitle: 'Automatic Windows Defender Scan on Completion',
    optDefenderDesc:
      'Runs an asynchronous, non-blocking MpCmdRun.exe file scan after each download finishes (gracefully skipped if Defender is disabled).',
    optMotwTitle: 'Windows Mark-of-the-Web (Zone.Identifier)',
    optMotwDesc:
      'Mandatory Windows security stream applied to every completed file so SmartScreen protects you before execution.',
    optMotwActiveBadge: 'Active (Mandatory)',
    optTorrentSeedingTitle: 'BitTorrent: Stop Seeding Automatically at 100%',
    optTorrentSeedingDesc:
      'Default setting for new Magnet/Torrent downloads. Prevents background upload bandwidth use once finished.',
    optBrowserDiagHeading: 'Installed Browser Integration Diagnostics',
    optBrowserDiagDesc:
      'Inspects Native Messaging registration, manifest files, and binary health for every installed browser.',
    optBrowserRepairBtn: 'Repair',
    optBrowserRepairAllBtn: 'Repair All',
    optBrowserRepairing: 'Repairing...',
    optBrowserRepaired: 'Repaired',
    optBrowserStatusOk: 'Healthy',
    optBrowserStatusNeedsRepair: 'Needs Repair',
    optBrowserStatusNotInstalled: 'Not Installed',
    optBrowserNmh: 'NMH',
    optBrowserManifest: 'Manifest',
    optBrowserBinary: 'Binary',
    optChromeGuideTitle: 'Chrome / Brave / Vivaldi — Free 2-Step Extension Setup',
    optChromeGuideBadge: '$0 Free • Bundled',
    optChromeGuideDesc:
      'HMDM ships the exact same MV3 extension locally and auto-updates it with every app update — no paid store fee needed.',
    optChromeStep1: '1. Open chrome://extensions (or brave://extensions / vivaldi://extensions) and enable Developer mode.',
    optChromeStep2: '2. Click "Load unpacked" and choose the bundled HMDM extension folder below.',
    optChromeOpenFolderBtn: 'Open Extension Folder',
    optFreeStoresHeading: 'Official Free Browser Stores ($0)',
    optFreeStoresDesc: 'Install directly with 1 click on Edge, Firefox, and Opera:',
    optStoreFreeBadge: 'Free Store',
    optAutoUpdateToolsTitle: 'Update download engines automatically in background',
    optAutoUpdateToolsDesc:
      'Automatically keeps yt-dlp, deno, N_m3u8DL-RE, and ffmpeg up to date without manual clicks.',
    appUpdateHeading: 'HMDM App Updates',
    appUpdateCurrentLabel: 'Current version',
    appUpdateInstalledBadge: 'Installed',
    appUpdatePortableBadge: 'Portable',
    appUpdateAutoCheckTitle: 'Check for HMDM updates automatically',
    appUpdateAutoCheckDesc:
      'Quietly reads static GitHub Releases latest.json with zero telemetry. Never restarts during active downloads.',
    appUpdateCheckBtn: 'Check for App Updates',
    appUpdateCheckingBtn: 'Checking...',
    appUpdateUpToDate: 'You are on the latest version.',
    appUpdateNoRelease: 'No published GitHub Release found yet.',
    appUpdateAvailablePrefix: 'New version available:',
    appUpdateInstallBtn: 'Update & Restart',
    appUpdateDownloadPortableBtn: 'Download Portable Update',
    appUpdatePortableHint:
      'Portable mode detected — update by downloading the latest ZIP from GitHub Releases and keeping your data/ folder.',
    appUpdateLaterBtn: 'Later',
    appUpdateDetailsBtn: 'Details',
    appUpdateDownloading: 'Downloading & verifying update...',
    appUpdatePausing: 'Pausing active downloads safely before restarting...',
    appUpdateInstalling: 'Launching installer and restarting HMDM...',
    appUpdateActiveWarnTitle: 'Active downloads will be paused and saved safely before restarting:',
    appUpdateConfirmPauseBtn: 'Pause & Update Now',
    appUpdateReleaseNotesLabel: 'Release notes',
    closeIconLabel: 'Close',
    ipcHeading: 'Browser Native Messaging Log',
    ipcDesc: 'Live messages received over the local Windows Named Pipe from the HMDM extension.',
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
    aboutTagline: 'Open-source Windows download manager — fast, private, built with Rust & Svelte 5.',
    aboutVersionLabel: 'Version',
    aboutLicenseLabel: 'License',
    aboutLicenseValue: 'MIT Open Source',
    aboutPrivacyTitle: 'Privacy Guarantee',
    aboutPrivacyDesc:
      'Zero telemetry, zero analytics, zero cloud accounts. Transient browser cookies are DPAPI-encrypted locally and wiped immediately upon completion.',
    supportHeading: 'Support HMDM Development',
    supportDesc:
      'HMDM is 100% free and open source. If HMDM saves you time every day, you can support ongoing development directly:',
    supportUsdtTitle: 'International — USDT (Crypto)',
    supportUsdtNetworkBadge: 'BSC / BEP20 Network ONLY — Do NOT send on opBNB!',
    supportUsdtWarning: 'Double-check network before sending: BNB Smart Chain (BEP20) only.',
    supportInstapayTitle: 'Egypt — InstaPay',
    supportInstapayDesc: 'Instant zero-fee transfer from any Egyptian bank app or InstaPay:',
    copyAddressBtn: 'Copy',
    copiedBtn: 'Copied!',
    statusActiveCount: 'Active',
    statusTotalSpeed: 'Total Speed',
    statusSaveDir: 'Save Folder',
    inspectorTitle: 'Download Inspector',
    inspectorCollapse: 'Collapse Inspector',
    inspectorExpand: 'Expand Inspector',
    inspectorSelectHint: 'Select a download row above to inspect live connections, speed graph, and tools.',
    inspectorTabConnections: 'Connections & Spectral Map',
    inspectorTabSpeed: 'Speed Graph (60s)',
    inspectorTabInfo: 'File Info & Tools',
    inspectorTabCompletion: 'On Completion',
    inspectorSpectralMap: 'Spectral Byte Map',
    inspectorSpeedCurrent: 'Current',
    inspectorSpeedPeak: 'Peak (60s)',
    inspectorSpeedAvg: 'Average (60s)',
    inspectorSpeedNoData: 'Start a download to view the live 60-second speed curve.',
    inspectorEngineLabel: 'Engine',
    inspectorAvLabel: 'Defender Scan',
    inspectorAvClean: 'Clean',
    inspectorAvPending: 'Scanning...',
    inspectorAvThreat: 'Threat Detected!',
    inspectorAvSkipped: 'Skipped',
    inspectorAvError: 'Scan Error',
    inspectorRefreshLinkBtn: 'Refresh Link',
    inspectorMediaToolsBtn: 'Convert / Compress',
    inspectorMediaToolsDisabledTip: 'Available once download is completed',
    inspectorCopyUrlBtn: 'Copy URL',
    inspectorCopied: 'Copied',
    inspectorPeersLabel: 'Peers',
    inspectorUploadLabel: 'Upload',
    miniTitle: 'HMDM Mini',
    miniActiveJobs: 'active',
    miniIdle: 'Idle',
    miniExpandBtn: 'Open Main Window',
    miniCloseBtn: 'Close Mini Window',
    miniPauseBtn: 'Pause',
    miniResumeBtn: 'Resume',
    miniNoActive: 'No active downloads right now.',
    batchTitle: 'Batch Download',
    batchTabPattern: 'Pattern [001-100]',
    batchTabPaste: 'Paste List',
    batchFirstUrlLabel: 'Quick Detect — Paste First URL',
    batchFirstUrlPlaceholder: 'https://example.com/course/lesson_001.mp4',
    batchDetectedBanner: 'Sequence detected',
    batchEndNumberLabel: 'End number',
    batchApplySequenceBtn: 'Build Pattern',
    batchPatternLabel: 'Batch Pattern URL',
    batchPatternPlaceholder: 'https://example.com/course/lesson_[001-100].mp4',
    batchPatternHelp: 'Supports [001-100], [1-50:2] step, [a-z], or * wildcard with Smart Probe.',
    batchSmartProbeBtn: 'Smart Probe',
    batchSmartProbing: 'Probing padding...',
    batchSmartProbeFound: 'Matched HTTP',
    batchPreviewHeading: 'Generated URLs Preview',
    batchTotalUrls: 'total URLs',
    batchPasteLabel: 'Paste URLs (one per line)',
    batchPastePlaceholder: 'https://example.com/file1.zip\nhttps://example.com/file2.zip',
    batchUniqueUrls: 'unique valid URLs',
    batchEnqueueBtn: 'Enqueue All',
    batchEnqueuing: 'Enqueuing...',
    batchEmptyError: 'Add at least one valid URL before enqueuing.',
    grabberTitle: 'Site Grabber Wizard',
    grabberStep1: '1. URL & Depth',
    grabberStep2: '2. File Filters',
    grabberStep3: '3. Select Links',
    grabberStep4: '4. Save & Queue',
    grabberUrlLabel: 'Target Webpage URL',
    grabberUrlPlaceholder: 'https://example.com/downloads/',
    grabberDepthLabel: 'Crawl Depth',
    grabberDepth0: '0 — This page only (Fastest)',
    grabberDepth1: '1 — Same-domain linked pages',
    grabberDepth2: '2 — Deep same-domain scan',
    grabberScanBtn: 'Scan Links',
    grabberScanning: 'Scanning page links...',
    grabberFilterHeading: 'Include File Types',
    grabberFilterAll: 'All Files',
    grabberFilterVideo: 'Video',
    grabberFilterDocs: 'Documents',
    grabberFilterAudio: 'Audio',
    grabberFilterArchives: 'Archives',
    grabberFilterImages: 'Images',
    grabberFilterCustom: 'Custom Extensions (comma-separated)',
    grabberCustomExtPlaceholder: '.iso, .apk, .torrent, .bin',
    grabberSearchPlaceholder: 'Filter discovered links by name or URL...',
    grabberSelectedCount: 'links selected',
    grabberNoLinks: 'No links match the selected filters.',
    grabberBackBtn: 'Back',
    grabberNextBtn: 'Next',
    grabberEnqueueBtn: 'Enqueue Selected',
    grabberEnqueuing: 'Enqueuing...',
    grabberPageSource: 'Captured from page',
    schedulerTitle: 'Queues & Scheduler',
    schedulerQueuesHeading: 'Download Queues',
    schedulerNewQueueBtn: '+ New Queue',
    schedulerDeleteQueueBtn: 'Delete Queue',
    schedulerStartQueueBtn: 'Start Queue',
    schedulerStopQueueBtn: 'Stop Queue',
    schedulerQueueNameLabel: 'Queue Name',
    schedulerMaxConcurrentLabel: 'Max Concurrent Downloads',
    schedulerEnableToggle: 'Enable Automatic Schedule Window',
    schedulerStartTimeLabel: 'Start Time',
    schedulerStopTimeLabel: 'Stop Time',
    schedulerOvernightHint: 'Overnight window detected: stops the next morning.',
    schedulerDaysLabel: 'Active Weekdays',
    schedulerRetryLabel: 'Retries On Error',
    schedulerMoveFailedLabel: 'Move failed items to end of queue',
    schedulerPostActionLabel: 'Action When Queue Completes',
    schedulerSaveBtn: 'Save Queue',
    schedulerSaving: 'Saving...',
    schedulerSaved: 'Saved!',
    schedulerDaySun: 'Sun',
    schedulerDayMon: 'Mon',
    schedulerDayTue: 'Tue',
    schedulerDayWed: 'Wed',
    schedulerDayThu: 'Thu',
    schedulerDayFri: 'Fri',
    schedulerDaySat: 'Sat',
    refreshTitle: 'Refresh Expired Download Link',
    refreshDesc: 'Paste a fresh download URL to continue from where you stopped without losing downloaded bytes.',
    refreshKeptProgress: 'Progress preserved on disk',
    refreshOpenPageBtn: 'Open Source Page in Browser',
    refreshNewUrlLabel: 'New Download URL',
    refreshNewUrlPlaceholder: 'https://example.com/fresh-signed-link...',
    refreshPasteBtn: 'Paste',
    refreshOverlapNote:
      'HMDM automatically verifies the last 64 KB byte overlap so your partial file is never corrupted.',
    refreshApplyBtn: 'Refresh & Resume Now',
    refreshApplying: 'Refreshing...',
    mediaTitle: 'FFmpeg Media Tools',
    mediaSourceFile: 'Source File',
    mediaTabConvert: 'Convert Format',
    mediaTabCompress: 'Compress Size',
    mediaPresetMp4: 'MP4 (H.264 / AAC)',
    mediaPresetMp4Desc: 'Maximum compatibility for Windows, Android, iPhone, and TVs.',
    mediaPresetMkv: 'MKV (Lossless Copy)',
    mediaPresetMkvDesc: 'Instant remux without re-encoding video or audio streams.',
    mediaPresetMp3: 'MP3 Audio (192 kbps)',
    mediaPresetMp3Desc: 'Extract crisp stereo MP3 audio track from any video.',
    mediaPresetM4a: 'M4A Audio (AAC)',
    mediaPresetM4aDesc: 'High-efficiency AAC audio track ideal for podcasts and music.',
    mediaCompressLight: 'Light Compression (CRF 23)',
    mediaCompressLightDesc: 'Near-original visual quality with noticeably smaller file size.',
    mediaCompressBalanced: 'Balanced Compression (CRF 28)',
    mediaCompressBalancedDesc: 'Great size reduction while keeping clear readable video.',
    mediaCompressWhatsapp: 'WhatsApp 720p Small (CRF 30)',
    mediaCompressWhatsappDesc: 'Scales to 720p H.264/AAC for fast sharing over WhatsApp & Telegram.',
    mediaRunBtn: 'Start Processing',
    mediaRunning: 'Processing with FFmpeg...',
    mediaDoneMsg: 'Finished successfully!',
    mediaOpenOutputBtn: 'Open Output Folder',
    mediaFailedMsg: 'Processing failed:',
    dlgPreviewZipBtn: 'Preview ZIP Contents',
    zipPreviewTitle: 'ZIP Archive Preview',
    zipArchiveUrlLabel: 'Archive URL',
    zipTotalSizeLabel: 'Archive Size',
    zipFetchedSizeLabel: 'Fetched for Preview',
    zipTotalEntriesLabel: 'Entries',
    zipSavedBandwidthBadge: 'Range Preview',
    zipLoadingMsg: 'Reading remote ZIP Central Directory...',
    zipRetryBtn: 'Retry',
    zipSearchPlaceholder: 'Filter files by name or path...',
    zipSelectAllBtn: 'Select All',
    zipSelectNoneBtn: 'Select None',
    zipColPath: 'File Path',
    zipColUncompressed: 'Uncompressed',
    zipColCompressed: 'Compressed',
    zipBadgeEncrypted: 'Encrypted',
    zipBadgeDirectory: 'Directory',
    zipEmptyFilter: 'No entries match your filter.',
    zipEmptyArchive: 'This ZIP archive has no entries.',
    zipSaveToLabel: 'Extract To Folder',
    zipDownloadSelectedBtn: 'Download Selected',
    zipFilesUnit: 'files',
    zipFileUnitSingular: 'file',
    zipExtractingMsg: 'Extracting selected files via HTTP Range...',
    zipExtractDonePrefix: 'Extracted',
    zipExtractFailedSuffix: 'failed',
    zipOpenFolderBtn: 'Open Folder',
    zipCloseBtn: 'Close',
    zipSelectionEmptyError: 'Select at least one non-encrypted file to download.',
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
    tbBatch: 'تحميل دفعة',
    tbGrabber: 'جلب الموقع',
    tbScheduler: 'الجدولة والطوابير',
    tbRefreshLink: 'تحديث الرابط',
    tbMediaTools: 'أدوات الوسائط',
    tbMiniWindow: 'النافذة المصغّرة العائمة',
    tbDensityToggle: 'تغيير كثافة الجدول (مريح / مدمج)',
    tbThemeCycle: 'تبديل الثيم (تلقائي / نهاري / داكن)',
    tbLangToggle: 'تبديل اللغة (العربية / EN)',
    tbOneClickToggle: 'تفعيل/إيقاف التحميل الفوري بضغطة واحدة',
    densityLabel: 'كثافة الجدول',
    densityComfortable: 'مريح',
    densityCompact: 'مدمج',
    instantPillOn: 'التحميل الفوري: مفعّل',
    instantPillOff: 'التحميل الفوري: متوقف',
    instantPillTip: 'اضغط للتبديل بين التحميل الفوري أو نافذة اختيار الجودة والمكان',
    searchPlaceholder: 'ابحث في التحميلات (Ctrl+F)...',
    categoriesHeading: 'التصنيفات',
    catAll: 'كل التحميلات',
    catVideo: 'فيديو',
    catImages: 'الصور',
    catCompressed: 'ملفات مضغوطة',
    catDocuments: 'مستندات',
    catMusic: 'صوتيات',
    catPrograms: 'برامج',
    catTorrent: 'تورنت',
    catQueued: 'في الطابور',
    catUnfinished: 'غير مكتمل',
    catFinished: 'مكتمل',
    catNeedsRefresh: 'يحتاج تحديث رابط',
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
    legendFailed: 'فشل',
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
    clipboardDetectedPrefix: 'تم اكتشاف رابط قابل للتحميل في الحافظة:',
    clipboardAddBtn: 'إضافة تحميل',
    clipboardKindFile: 'ملف',
    clipboardKindMedia: 'فيديو/وسائط',
    clipboardKindMagnet: 'ماجنت',
    copyDiagBtn: 'نسخ تقرير تشخيصي',
    copyDiagDone: 'تم نسخ التقرير',
    postActionLabel: 'الإجراء عند الاكتمال',
    postActionNone: 'بدون إجراء',
    postActionOpenFile: 'فتح الملف',
    postActionOpenFolder: 'فتح المجلد',
    postActionLock: 'قفل الجهاز',
    postActionSleep: 'وضع السكون (Sleep)',
    postActionHibernate: 'وضع الإسبات (Hibernate)',
    postActionShutdown: 'إيقاف تشغيل الجهاز (عد تنازلي 30 ثانية)',
    postActionHint: 'تُنفّذ أوامر الطاقة فقط عند اكتمال التحميل أو الطابور بنجاح.',
    dlgAddTitle: 'إضافة تحميل جديد',
    dlgCaptureTitle: 'تفاصيل التحميل والجودة',
    dlgUrlLabel: 'الرابط (URL أو Magnet)',
    dlgUrlPlaceholder: 'https://example.com/video.mp4 أو magnet:?xt=urn:btih:...',
    dlgProbeBtn: 'فحص الرابط',
    dlgProbingMsg: 'جاري فحص حجم الملف والجودات المتاحة...',
    dlgProbingTorrent: 'جاري قراءة بيانات التورنت وقائمة الملفات...',
    dlgFastBadge: 'تسريع متعدد الاتصالات',
    dlgDrmWarning: 'هذا الفيديو محمي بتقنية DRM ولا يمكن تحميله.',
    dlgQualitiesLabel: 'الجودات والصيغ المتاحة',
    dlgPresetFallbackLabel: 'الجودة والصيغة',
    dlgFileNameLabel: 'اسم الملف عند الحفظ',
    dlgSaveToLabel: 'مجلد الحفظ',
    dlgBrowseBtn: 'تغيير المجلد...',
    dlgFreeSpace: 'متاح',
    dlgSpaceInsufficient: 'المساحة الفارغة على القرص غير كافية لهذا التحميل!',
    dlgFat32Warning: 'هذا القرص بنظام FAT32 ولا يدعم حفظ ملفات أكبر من 4 جيجابايت.',
    dlgCategoryLabel: 'التصنيف',
    dlgCategoryDirRemembered: 'تم استرجاع آخر مجلد لهذا التصنيف',
    dlgQueueLabel: 'الطابور',
    dlgMainQueueDefault: 'الطابور الرئيسي',
    dlgConnectionsLabel: 'الاتصالات',
    dlgPostActionLabel: 'بعد الاكتمال',
    dlgTorrentFilesLabel: 'ملفات التورنت',
    dlgTorrentSelectedCount: 'محدد',
    dlgSelectAll: 'تحديد الكل',
    dlgSelectNone: 'إلغاء التحديد',
    dlgTorrentStopSeeding: 'إيقاف الرفع (Seeding) تلقائيًا عند 100%',
    dlgTorrentStopSeedingDesc: 'موصى به: يوقف مشاركة الرفع فور اكتمال الملفات المحددة.',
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
    ctxRefreshLink: 'تحديث الرابط المنتهي',
    ctxMediaTools: 'تحويل / ضغط (FFmpeg)',
    ctxDeleteEntry: 'حذف من القائمة فقط',
    ctxDeleteWithFile: 'حذف من القائمة ومن القرص',
    optionsTitle: 'إعدادات HMDM',
    tabGeneral: 'عام والمجلد',
    tabConnection: 'السرعة والمحرك',
    tabSecurity: 'الأمان والتورنت',
    tabBrowser: 'المتصفح',
    tabTools: 'المحركات والتحديثات',
    tabAbout: 'عن البرنامج والدعم',
    optDownloadDirLabel: 'مجلد التحميل الافتراضي',
    optDownloadDirDesc: 'اختر المكان الأساسي لحفظ ملفاتك المحملة.',
    optLowDiskWarning: 'المساحة الفارغة على هذا القرص منخفضة',
    optUseDrive: 'اختيار',
    optSubfoldersLabel: 'تنظيم الملفات داخل مجلدات فرعية حسب التصنيف',
    optSubfoldersDesc: 'يحفظ تلقائيًا داخل مجلدات Video وImages وMusic وDocuments وغيرها.',
    optOneClickTitle: 'التحميل الفوري بضغطة واحدة (بدون نوافذ)',
    optOneClickDesc:
      'عند تفعيله يبدأ التحميل فورًا من المتصفح. أوقفه لتظهر نافذة اختيار الجودة والمكان قبل كل تحميل.',
    optDefaultFormatLabel: 'الجودة الافتراضية (لوضع الضغطة الواحدة)',
    optDefaultFormatDesc: 'تُستخدم تلقائيًا عندما يبدأ التحميل الفوري بضغطة واحدة.',
    optThemeLabel: 'الثيم',
    optLangLabel: 'اللغة',
    optDensityLabel: 'الكثافة',
    optAutostartTitle: 'تشغيل HMDM تلقائيًا مع بدء الويندوز',
    optAutostartDesc: 'يعمل في الخلفية بشريط النظام ليكون جاهزًا لأي تحميل من المتصفح.',
    optClipboardTitle: 'مراقب الحافظة الذكي (اختياري)',
    optClipboardDesc:
      'يراقب الحافظة لاكتشاف روابط الملفات المباشرة أو صفحات الفيديو أو روابط Magnet ويعرض شريطًا غير مزعج داخل HMDM. متوقف افتراضيًا.',
    optClipboardEnableLabel: 'مراقبة الحافظة لاكتشاف الروابط القابلة للتحميل',
    optClipboardEnableDesc:
      'لا يعمل على النصوص العادية أو الروابط المنسوخة من داخل HMDM. لا يقرأ الحافظة إطلاقًا وهو متوقف.',
    optClipboardDirectFilesLabel: 'ملفات التحميل المباشر (.zip, .mp4, .iso, .pdf, ...)',
    optClipboardMediaUrlsLabel: 'روابط الفيديو والبث (YouTube, Vimeo, HLS/DASH, ...)',
    optClipboardMagnetsLabel: 'روابط BitTorrent Magnet (magnet:?xt=urn:btih:...)',
    optClipboardIgnoredDomainsLabel: 'النطاقات المستثناة (مفصولة بفاصلة)',
    optClipboardIgnoredDomainsPlaceholder: 'internal.corp, docs.example.com',
    optClipboardDedupeTtlLabel: 'مدة منع التكرار (بالثواني)',
    optClipboardSaveBtn: 'حفظ إعدادات الحافظة',
    optClipboardSavingBtn: 'جاري الحفظ...',
    optClipboardSavedNotice: 'تم حفظ إعدادات مراقب الحافظة.',
    optClipboardSafetyNote:
      'محمي دائمًا بدرع أمان المحتوى المدمج (+18، المقامرة، البرمجيات الخبيثة/التصيّد، والملفات التنفيذية المخادعة).',
    optSiteRulesTitle: 'قواعد مخصصة لكل موقع',
    optSiteRulesDesc:
      'تخصيص عدد الاتصالات، حد السرعة، مجلد الحفظ، ترويسات الطلبات المشفّرة بـ DPAPI، أو سلوك إضافة المتصفح لكل نطاق (نطاق محدد أو *.domain).',
    optSiteRulesEmpty: 'لا توجد قواعد مخصصة لأي موقع حتى الآن.',
    optSiteRulesAddHeading: 'إضافة قاعدة لموقع',
    optSiteRulesEditHeading: 'تعديل قاعدة الموقع',
    optSiteRulesHostLabel: 'نمط النطاق (Host Pattern)',
    optSiteRulesHostPlaceholder: 'example.com أو *.cdn.example.com',
    optSiteRulesMaxConnLabel: 'أقصى عدد اتصالات (1–32)',
    optSiteRulesMaxConnPlaceholder: 'الافتراضي',
    optSiteRulesSpeedLimitLabel: 'حد السرعة (KB/s)',
    optSiteRulesSpeedLimitPlaceholder: 'الافتراضي',
    optSiteRulesSaveDirLabel: 'مجلد حفظ مخصص (اختياري)',
    optSiteRulesSaveDirPlaceholder: 'استخدام مجلد التحميل الافتراضي',
    optSiteRulesHeadersLabel: 'ترويسات مخصصة بصيغة JSON (اختياري، مشفّرة بـ DPAPI)',
    optSiteRulesHeadersPlaceholder: '{"X-Api-Key": "token", "User-Agent": "CustomUA/1.0"}',
    optSiteRulesHeadersSavedHint: 'ترويسات مشفّرة محفوظة (اتركه فارغًا للإبقاء عليها):',
    optSiteRulesHeadersClearLabel: 'مسح الترويسات المحفوظة',
    optSiteRulesDisableFloatingLabel: 'إخفاء زر التحميل العائم في هذا الموقع',
    optSiteRulesBypassInterceptLabel: 'تجاوز التقاط تحميلات المتصفح وتنبيه الحافظة',
    optSiteRulesNotesLabel: 'ملاحظات (اختياري)',
    optSiteRulesNotesPlaceholder: 'وصف مختصر أو سبب هذه القاعدة',
    optSiteRulesSaveBtn: 'إضافة القاعدة',
    optSiteRulesUpdateBtn: 'تحديث القاعدة',
    optSiteRulesSavingBtn: 'جاري الحفظ...',
    optSiteRulesCancelEditBtn: 'إلغاء التعديل',
    optSiteRulesEditBtn: 'تعديل',
    optSiteRulesDeleteBtn: 'حذف',
    optSiteRulesSavedNotice: 'تم حفظ قاعدة الموقع.',
    optSiteRulesDeletedNotice: 'تم حذف قاعدة الموقع.',
    optSiteRulesBadgeFloatingOff: 'إخفاء الزر العائم',
    optSiteRulesBadgeBypass: 'تجاوز الالتقاط',
    optSiteRulesBadgeHeaders: 'ترويسات مشفّرة',
    optConnectionsLabel: 'أقصى عدد اتصالات لكل تحميل',
    optConnectionsDesc:
      'القيم الأعلى تسرّع التحميل المباشر والفيديوهات بالتقسيم الديناميكي (من 1 إلى 32).',
    optMaxConcurrentLabel: 'أقصى عدد للتحميلات المتزامنة',
    optMaxConcurrentDesc: 'عدد الملفات التي يمكن تحميلها في نفس الوقت.',
    optSpeedLimitLabel: 'تحديد أقصى سرعة للتحميل',
    optSpeedLimitDesc: 'اتركه 0 للسرعة الكاملة دون قيود، أو حدد السرعة بالكيلوبايت/ثانية.',
    optSpeedUnlimited: 'بلا حدود',
    optSpeedUnitKbps: 'KB/s (0 = بلا حدود)',
    optDebridTimeoutLabel: 'مهلة استجابة السيرفرات البطيئة (Debrid / Cloud)',
    optDebridTimeoutDesc:
      'انتظار أطول لسيرفرات السحاب والـ Debrid التي تجهز الرابط قبل إرسال الترويسة (الافتراضي 120 ثانية).',
    optSecondsUnit: 'ثانية',
    optH264CompatTitle: 'تفضيل صيغة H.264 / AAC المتوافقة',
    optH264CompatDesc:
      'يضمن تشغيل ملفات MP4 بسلاسة على مشغل Windows والموبايل وواتساب بدون مشاكل كوديك.',
    optFallback404Title: 'التحويل التلقائي للمتصفح عند روابط المرة الواحدة (404 / 410)',
    optFallback404Desc:
      'إذا انتهت صلاحية رابط التحميل عند 0 بايت، يسمح HMDM للمتصفح بحفظه مباشرة دون مقاطعة.',
    optSiteLimitsHeading: 'حدود الاتصالات المتعلّمة لكل موقع',
    optSiteLimitsDesc:
      'يخفض HMDM الاتصالات تلقائيًا للمواقع التي تفرض قيودًا (429/503) ويعيد رفعها تدريجيًا بعد التحميلات الناجحة.',
    optSiteLimitsEmpty: 'لا توجد قيود مخصصة مسجّلة لأي موقع حتى الآن.',
    optSiteColHost: 'النطاق (Host)',
    optSiteColMaxConn: 'الحد الأقصى للاتصالات',
    optSiteColOkCount: 'نجاحات متتالية',
    optSiteClearBtn: 'مسح',
    optProxyTitle: 'البروكسي والشبكة',
    optProxyDesc:
      'توجيه التحميلات وفحص الفيديو والأدوات عبر بروكسي النظام أو اتصال مباشر أو بروكسي يدوي مع تشفير كلمة المرور عبر Windows DPAPI.',
    optProxyModeLabel: 'وضع البروكسي',
    optProxyModeSystem: 'بروكسي النظام',
    optProxyModeDirect: 'مباشر (بدون بروكسي)',
    optProxyModeManual: 'بروكسي يدوي',
    optProxySchemeLabel: 'البروتوكول',
    optProxyHostLabel: 'المضيف (Host)',
    optProxyPortLabel: 'المنفذ (Port)',
    optProxyUsernameLabel: 'اسم المستخدم (اختياري)',
    optProxyPasswordLabel: 'كلمة المرور (اختياري)',
    optProxyPasswordSavedPlaceholder: '•••••••• (محفوظة)',
    optProxyPasswordPlaceholder: 'أدخل كلمة مرور البروكسي',
    optProxyClearPasswordLabel: 'مسح كلمة المرور المحفوظة',
    optProxyNoProxyLabel: 'استثناءات البروكسي (No Proxy)',
    optProxyNoProxyDesc: 'نطاقات مفصولة بفاصلة تتجاوز البروكسي (مثل: localhost, 127.0.0.1, *.local).',
    optProxyTorrentSocksNote:
      'ملاحظة: محرك BitTorrent (librqbit) يدعم بروكسي SOCKS5 فقط. بروكسي HTTP/HTTPS اليدوي يعمل مع التحميل المباشر وأدوات الفيديو، بينما يستخدم التورنت الاتصال المباشر/النظام.',
    optProxySaveBtn: 'حفظ البروكسي',
    optProxySavingBtn: 'جارٍ الحفظ...',
    optProxySavedNotice: 'تم حفظ إعدادات البروكسي.',
    optProxyTestBtn: 'اختبار الاتصال',
    optProxyTestingBtn: 'جارٍ الاختبار...',
    optProxyLatencySuffix: 'مللي ثانية',
    optHttp2Title: 'تفعيل HTTP/2 Multiplexing (اختياري)',
    optHttp2Desc:
      'مغلق افتراضيًا للإبقاء على HTTP/1.1 متعدد الاتصالات لأقصى سرعة تحميل. فعّله فقط إذا كان السيرفر أو البروكسي يستفيد من HTTP/2.',
    optSafetyShieldTitle: 'درع أمان المحتوى (مفعّل دائمًا)',
    optSafetyShieldDesc:
      'حماية مدمجة إلزامية تحظر النطاقات غير الآمنة والمحتوى المقيد عمريًا والملفات التنفيذية المخادعة محليًا بدون أي تتبع. لا يمكن تعطيلها.',
    optSafetyShieldBadge: 'مفعّل إلزاميًا',
    optSafetyCatAdult: 'محتوى للبالغين +18',
    optSafetyCatGambling: 'المقامرة والرهانات',
    optSafetyCatMalware: 'البرمجيات الخبيثة والتصيّد',
    optSafetyCatMasquerading: 'الملفات التنفيذية المخادعة',
    optVisualNsfwTitle: 'مرشّح الصور البصري بالذكاء الاصطناعي المحلي (ONNX)',
    optVisualNsfwDesc:
      'يفحص الصور المكتملة محليًا بنسبة 100% على جهازك عبر نموذج رؤية ONNX غير متصل بالإنترنت ويحذف الصور الفاضحة (+18) تلقائيًا.',
    optVisualNsfwInstalled: 'مثبّت وجاهز',
    optVisualNsfwNotDownloaded: 'غير محمّل',
    optVisualNsfwChecking: 'جاري الفحص...',
    optVisualNsfwDownloadBtn: 'تحميل نموذج الذكاء الاصطناعي المحلي',
    optVisualNsfwDownloadingBtn: 'جاري التحميل والتحقق من SHA-256...',
    optVisualNsfwOfflineNote: 'تشغيل محلي كامل بدون إنترنت — لا تغادر أي صورة جهازك أبدًا.',
    optSocialProtectTitle: 'حماية حسابات التواصل الاجتماعي (ACCOUNT_LOCK_SITES)',
    optSocialProtectDesc:
      'لا يرسل HMDM كوكيز جلساتك أبدًا إلى yt-dlp على مواقع التواصل الحساسة لحماية حساباتك من الإغلاق أو الاشتباه الأمني.',
    optSocialProtectBadge: 'مفعّلة دائمًا',
    optDefenderTitle: 'فحص تلقائي ببرنامج Windows Defender عند الاكتمال',
    optDefenderDesc:
      'يفحص الملف في الخلفية بأمان عبر MpCmdRun.exe دون تعطيل الجهاز (ويتم تخطيه بسلاسة إذا كان Defender معطّلًا).',
    optMotwTitle: 'وسم أمان الإنترنت للويندوز (Mark-of-the-Web)',
    optMotwDesc:
      'وسم أمان إلزامي يُضاف لكل ملف مكتمل (Zone.Identifier) ليعمل Windows SmartScreen بكامل حمايته.',
    optMotwActiveBadge: 'نشط (إلزامي)',
    optTorrentSeedingTitle: 'التورنت: إيقاف الرفع (Seeding) تلقائيًا عند 100%',
    optTorrentSeedingDesc:
      'الإعداد الافتراضي لتحميلات Magnet/Torrent الجديدة لمنع استهلاك سرعة الرفع بعد الاكتمال.',
    optBrowserDiagHeading: 'تشخيص ربط المتصفحات المثبّتة',
    optBrowserDiagDesc:
      'يفحص تسجيل Native Messaging وملفات الـ Manifest وصلاحية الجسر لكل متصفح على جهازك.',
    optBrowserRepairBtn: 'إصلاح',
    optBrowserRepairAllBtn: 'إصلاح الكل',
    optBrowserRepairing: 'جاري الإصلاح...',
    optBrowserRepaired: 'تم الإصلاح',
    optBrowserStatusOk: 'سليم',
    optBrowserStatusNeedsRepair: 'يحتاج إصلاح',
    optBrowserStatusNotInstalled: 'غير مثبّت',
    optBrowserNmh: 'التسجيل',
    optBrowserManifest: 'ملف الربط',
    optBrowserBinary: 'الجسر',
    optChromeGuideTitle: 'Chrome / Brave / Vivaldi — تثبيت مجاني للإضافة بخطوتين',
    optChromeGuideBadge: 'مجاني 100% • مدمج',
    optChromeGuideDesc:
      'يوفر HMDM نفس إضافة المتصفح محليًا ويحدّثها تلقائيًا مع كل تحديث للبرنامج بدون أي رسوم متاجر.',
    optChromeStep1: '1. افتح chrome://extensions (أو brave://extensions أو vivaldi://extensions) وفعّل وضع المطوّر (Developer mode).',
    optChromeStep2: '2. اضغط "Load unpacked" (تحميل إضافة غير مضغوطة) واختر مجلد إضافة HMDM من الزر بالأسفل.',
    optChromeOpenFolderBtn: 'فتح مجلد الإضافة',
    optFreeStoresHeading: 'المتاجر الرسمية المجانية ($0)',
    optFreeStoresDesc: 'تثبيت رسمي بضغطة واحدة لمتصفحات Edge وFirefox وOpera:',
    optStoreFreeBadge: 'متجر مجاني',
    optAutoUpdateToolsTitle: 'تحديث محركات التحميل تلقائيًا في الخلفية',
    optAutoUpdateToolsDesc:
      'يحدّث yt-dlp وdeno وN_m3u8DL-RE وffmpeg تلقائيًا دون الحاجة لأي تدخل يدوي.',
    appUpdateHeading: 'تحديثات برنامج HMDM',
    appUpdateCurrentLabel: 'الإصدار الحالي',
    appUpdateInstalledBadge: 'مثبّت',
    appUpdatePortableBadge: 'محمول (Portable)',
    appUpdateAutoCheckTitle: 'فحص تحديثات البرنامج تلقائيًا',
    appUpdateAutoCheckDesc:
      'يقرأ ملف latest.json الثابت من GitHub Releases بهدوء بدون أي تتبع، ولا يعيد التشغيل أبدًا أثناء التحميل.',
    appUpdateCheckBtn: 'فحص تحديثات البرنامج',
    appUpdateCheckingBtn: 'جاري الفحص...',
    appUpdateUpToDate: 'أنت على أحدث إصدار حاليًا.',
    appUpdateNoRelease: 'لم يتم نشر إصدار رسمي على GitHub Releases بعد.',
    appUpdateAvailablePrefix: 'يتوفر إصدار جديد:',
    appUpdateInstallBtn: 'تحديث وإعادة التشغيل',
    appUpdateDownloadPortableBtn: 'تحميل التحديث المحمول',
    appUpdatePortableHint:
      'تم اكتشاف الوضع المحمول — يمكنك تحميل أحدث ملف ZIP من GitHub Releases مع الاحتفاظ بمجلد data/ الخاص بك.',
    appUpdateLaterBtn: 'لاحقًا',
    appUpdateDetailsBtn: 'التفاصيل',
    appUpdateDownloading: 'جاري تحميل التحديث والتحقق من التوقيع...',
    appUpdatePausing: 'جاري إيقاف التحميلات النشطة مؤقتًا وحفظها بأمان...',
    appUpdateInstalling: 'جاري تشغيل المثبّت وإعادة تشغيل HMDM...',
    appUpdateActiveWarnTitle: 'سيتم إيقاف التحميلات النشطة مؤقتًا وحفظ تقدمها بأمان قبل إعادة التشغيل:',
    appUpdateConfirmPauseBtn: 'إيقاف مؤقت وتحديث الآن',
    appUpdateReleaseNotesLabel: 'ملاحظات الإصدار',
    closeIconLabel: 'إغلاق',
    ipcHeading: 'سجل اتصال إضافة المتصفح',
    ipcDesc: 'آخر الرسائل المستقبَلة عبر قناة Windows Named Pipe المحلية من إضافة HMDM.',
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
    aboutTagline: 'مدير تحميلات مجاني ومفتوح المصدر للويندوز — سريع وخاص ومبني بـ Rust وSvelte 5.',
    aboutVersionLabel: 'الإصدار',
    aboutLicenseLabel: 'الرخصة',
    aboutLicenseValue: 'مفتوح المصدر (MIT)',
    aboutPrivacyTitle: 'ضمان الخصوصية',
    aboutPrivacyDesc:
      'بدون أي تتبع أو تحليلات أو حسابات سحابية. أي كوكيز مؤقتة تُشفّر محليًا بـ Windows DPAPI وتُمسح فور انتهاء التحميل.',
    supportHeading: 'دعم المشروع / Support HMDM',
    supportDesc:
      'برنامج HMDM مجاني ومفتوح المصدر بالكامل. إذا كان يوفّر وقتك يوميًا، يمكنك دعم استمرار تطويره مباشرة:',
    supportUsdtTitle: 'دوليًا — USDT (عملات رقمية)',
    supportUsdtNetworkBadge: 'شبكة BSC / BEP20 فقط — لا تُرسل عبر شبكة opBNB!',
    supportUsdtWarning: 'تأكد من اختيار شبكة BNB Smart Chain (BEP20) فقط قبل الإرسال.',
    supportInstapayTitle: 'داخل مصر — إنستاباي (InstaPay)',
    supportInstapayDesc: 'تحويل فوري مجاني عبر تطبيق إنستاباي أو أي تطبيق بنكي مصري:',
    copyAddressBtn: 'نسخ',
    copiedBtn: 'تم النسخ!',
    statusActiveCount: 'نشط',
    statusTotalSpeed: 'السرعة الكلية',
    statusSaveDir: 'مجلد الحفظ',
    inspectorTitle: 'مفحّص التحميل',
    inspectorCollapse: 'طي اللوحة السفلية',
    inspectorExpand: 'فتح اللوحة السفلية',
    inspectorSelectHint: 'اختر أي تحميل من الجدول بالأعلى لعرض الاتصالات والسرعة والأدوات.',
    inspectorTabConnections: 'الاتصالات والخريطة الطيفية',
    inspectorTabSpeed: 'مخطط السرعة (60 ثانية)',
    inspectorTabInfo: 'معلومات الملف والأدوات',
    inspectorTabCompletion: 'عند الاكتمال',
    inspectorSpectralMap: 'الخريطة الطيفية لأجزاء الملف',
    inspectorSpeedCurrent: 'السرعة الحالية',
    inspectorSpeedPeak: 'أعلى سرعة (60ث)',
    inspectorSpeedAvg: 'المتوسط (60ث)',
    inspectorSpeedNoData: 'ابدأ التحميل لعرض منحنى السرعة المباشر لآخر 60 ثانية.',
    inspectorEngineLabel: 'المحرك',
    inspectorAvLabel: 'فحص Defender',
    inspectorAvClean: 'آمن',
    inspectorAvPending: 'جاري الفحص...',
    inspectorAvThreat: 'تم رصد تهديد!',
    inspectorAvSkipped: 'تم التخطي',
    inspectorAvError: 'خطأ في الفحص',
    inspectorRefreshLinkBtn: 'تحديث الرابط',
    inspectorMediaToolsBtn: 'تحويل / ضغط',
    inspectorMediaToolsDisabledTip: 'متاح بعد اكتمال التحميل',
    inspectorCopyUrlBtn: 'نسخ الرابط',
    inspectorCopied: 'تم النسخ',
    inspectorPeersLabel: 'النظراء (Peers)',
    inspectorUploadLabel: 'الرفع',
    miniTitle: 'HMDM مصغّر',
    miniActiveJobs: 'نشط',
    miniIdle: 'خامل',
    miniExpandBtn: 'فتح النافذة الرئيسية',
    miniCloseBtn: 'إغلاق النافذة المصغّرة',
    miniPauseBtn: 'إيقاف',
    miniResumeBtn: 'استئناف',
    miniNoActive: 'لا توجد تحميلات نشطة الآن.',
    batchTitle: 'التحميل المتعدد (دفعة روابط)',
    batchTabPattern: 'نمط متسلسل [001-100]',
    batchTabPaste: 'لصق قائمة روابط',
    batchFirstUrlLabel: 'اكتشاف تلقائي — الصق أول رابط',
    batchFirstUrlPlaceholder: 'https://example.com/course/lesson_001.mp4',
    batchDetectedBanner: 'تم اكتشاف تسلسل رقمي',
    batchEndNumberLabel: 'الرقم النهائي',
    batchApplySequenceBtn: 'إنشاء النمط',
    batchPatternLabel: 'رابط النمط المتسلسل',
    batchPatternPlaceholder: 'https://example.com/course/lesson_[001-100].mp4',
    batchPatternHelp: 'يدعم [001-100] وخطوة مثل [01-20:2] وحروف [a-z] أو * مع الفحص الذكي.',
    batchSmartProbeBtn: 'فحص ذكي',
    batchSmartProbing: 'جاري فحص الأصفار...',
    batchSmartProbeFound: 'تم التحقق بنجاح HTTP',
    batchPreviewHeading: 'معاينة الروابط المُولّدة',
    batchTotalUrls: 'إجمالي الروابط',
    batchPasteLabel: 'الصق الروابط (رابط في كل سطر)',
    batchPastePlaceholder: 'https://example.com/file1.zip\nhttps://example.com/file2.zip',
    batchUniqueUrls: 'رابط فريد وصالح',
    batchEnqueueBtn: 'إضافة الكل للطابور',
    batchEnqueuing: 'جاري الإضافة...',
    batchEmptyError: 'أضف رابطًا صالحًا واحدًا على الأقل أولًا.',
    grabberTitle: 'معالج جلب روابط الموقع',
    grabberStep1: '1. الرابط والعمق',
    grabberStep2: '2. تصفية الملفات',
    grabberStep3: '3. اختيار الروابط',
    grabberStep4: '4. الحفظ والطابور',
    grabberUrlLabel: 'رابط الصفحة المستهدفة',
    grabberUrlPlaceholder: 'https://example.com/downloads/',
    grabberDepthLabel: 'عمق الفحص',
    grabberDepth0: '0 — هذه الصفحة فقط (الأسرع)',
    grabberDepth1: '1 — الصفحات المرتبطة بنفس النطاق',
    grabberDepth2: '2 — فحص أعمق داخل نفس النطاق',
    grabberScanBtn: 'فحص الروابط',
    grabberScanning: 'جاري استخراج الروابط...',
    grabberFilterHeading: 'أنواع الملفات المطلوبة',
    grabberFilterAll: 'كل الملفات',
    grabberFilterVideo: 'فيديو',
    grabberFilterDocs: 'مستندات',
    grabberFilterAudio: 'صوتيات',
    grabberFilterArchives: 'أرشيفات',
    grabberFilterImages: 'صور',
    grabberFilterCustom: 'امتدادات مخصصة (مفصولة بفاصلة)',
    grabberCustomExtPlaceholder: '.iso, .apk, .torrent, .bin',
    grabberSearchPlaceholder: 'ابحث في الروابط المستخرجة بالاسم أو الرابط...',
    grabberSelectedCount: 'رابط محدد',
    grabberNoLinks: 'لا توجد روابط تطابق الفلاتر الحالية.',
    grabberBackBtn: 'السابق',
    grabberNextBtn: 'التالي',
    grabberEnqueueBtn: 'إضافة المحدد للتحميل',
    grabberEnqueuing: 'جاري الإضافة...',
    grabberPageSource: 'مُلتقطة من الصفحة',
    schedulerTitle: 'الطوابير والجدولة الزمنية',
    schedulerQueuesHeading: 'طوابير التحميل',
    schedulerNewQueueBtn: '+ طابور جديد',
    schedulerDeleteQueueBtn: 'حذف الطابور',
    schedulerStartQueueBtn: 'بدء الطابور',
    schedulerStopQueueBtn: 'إيقاف الطابور',
    schedulerQueueNameLabel: 'اسم الطابور',
    schedulerMaxConcurrentLabel: 'أقصى تحميلات متزامنة',
    schedulerEnableToggle: 'تفعيل الجدولة التلقائية بالوقت',
    schedulerStartTimeLabel: 'وقت البدء',
    schedulerStopTimeLabel: 'وقت التوقف',
    schedulerOvernightHint: 'نافذة ليلية ممتدة: يتوقف تلقائيًا في صباح اليوم التالي.',
    schedulerDaysLabel: 'أيام الأسبوع النشطة',
    schedulerRetryLabel: 'محاولات الإعادة عند الخطأ',
    schedulerMoveFailedLabel: 'نقل التحميلات الفاشلة لنهاية الطابور',
    schedulerPostActionLabel: 'الإجراء عند اكتمال الطابور',
    schedulerSaveBtn: 'حفظ الطابور',
    schedulerSaving: 'جاري الحفظ...',
    schedulerSaved: 'تم الحفظ!',
    schedulerDaySun: 'أحد',
    schedulerDayMon: 'إثنين',
    schedulerDayTue: 'ثلاثاء',
    schedulerDayWed: 'أربعاء',
    schedulerDayThu: 'خميس',
    schedulerDayFri: 'جمعة',
    schedulerDaySat: 'سبت',
    refreshTitle: 'تحديث رابط التحميل المنتهي',
    refreshDesc: 'الصق رابطًا جديدًا لاستكمال التحميل من آخر بايت بدون فقدان ما تم تحميله.',
    refreshKeptProgress: 'التقدم المحفوظ على القرص',
    refreshOpenPageBtn: 'فتح صفحة المصدر في المتصفح',
    refreshNewUrlLabel: 'الرابط الجديد للتحميل',
    refreshNewUrlPlaceholder: 'https://example.com/fresh-signed-link...',
    refreshPasteBtn: 'لصق',
    refreshOverlapNote:
      'يتحقق HMDM تلقائيًا من تطابق آخر 64 كيلوبايت لضمان سلامة الملف الجزئي قبل الاستكمال.',
    refreshApplyBtn: 'تحديث واستئناف الآن',
    refreshApplying: 'جاري التحديث...',
    mediaTitle: 'أدوات الوسائط (FFmpeg)',
    mediaSourceFile: 'الملف الأصلي',
    mediaTabConvert: 'تحويل الصيغة',
    mediaTabCompress: 'ضغط الحجم',
    mediaPresetMp4: 'فيديو MP4 (H.264 / AAC)',
    mediaPresetMp4Desc: 'أعلى توافق مع الويندوز والأندرويد والآيفون والشاشات.',
    mediaPresetMkv: 'نسخ سريع MKV (بدون إعادة ترميز)',
    mediaPresetMkvDesc: 'تغيير الحاوية فورًا بنفس الجودة الأصلية دون فقدان.',
    mediaPresetMp3: 'صوت MP3 (192 kbps)',
    mediaPresetMp3Desc: 'استخراج مسار صوتي MP3 نقي من أي فيديو.',
    mediaPresetM4a: 'صوت M4A (AAC)',
    mediaPresetM4aDesc: 'صوت AAC عالي الكفاءة ومثالي للبودكاست والموسيقى.',
    mediaCompressLight: 'ضغط خفيف (CRF 23)',
    mediaCompressLightDesc: 'جودة قريبة جدًا من الأصل مع تقليل واضح في الحجم.',
    mediaCompressBalanced: 'ضغط متوازن (CRF 28)',
    mediaCompressBalancedDesc: 'توفير ممتاز في المساحة مع الحفاظ على وضوح الصورة.',
    mediaCompressWhatsapp: 'واتساب 720p صغير (CRF 30)',
    mediaCompressWhatsappDesc: 'تصغير إلى 720p H.264/AAC لمشاركة سريعة على واتساب وتيليجرام.',
    mediaRunBtn: 'بدء المعالجة',
    mediaRunning: 'جاري المعالجة عبر FFmpeg...',
    mediaDoneMsg: 'تمت المعالجة بنجاح!',
    mediaOpenOutputBtn: 'فتح مجلد الملف الناتج',
    mediaFailedMsg: 'فشلت المعالجة:',
    dlgPreviewZipBtn: 'معاينة محتويات ملف ZIP',
    zipPreviewTitle: 'معاينة محتويات ملف ZIP',
    zipArchiveUrlLabel: 'رابط الأرشيف',
    zipTotalSizeLabel: 'حجم الأرشيف الكلي',
    zipFetchedSizeLabel: 'المُحمّل للمعاينة فقط',
    zipTotalEntriesLabel: 'عدد العناصر',
    zipSavedBandwidthBadge: 'معاينة عبر HTTP Range',
    zipLoadingMsg: 'جاري قراءة فهرس ملف ZIP عن بُعد...',
    zipRetryBtn: 'إعادة المحاولة',
    zipSearchPlaceholder: 'ابحث في الملفات بالاسم أو المسار...',
    zipSelectAllBtn: 'تحديد الكل',
    zipSelectNoneBtn: 'إلغاء التحديد',
    zipColPath: 'مسار الملف',
    zipColUncompressed: 'الحجم الأصلي',
    zipColCompressed: 'المضغوط',
    zipBadgeEncrypted: 'مشفّر',
    zipBadgeDirectory: 'مجلد',
    zipEmptyFilter: 'لا توجد ملفات مطابقة للبحث.',
    zipEmptyArchive: 'هذا الأرشيف لا يحتوي على ملفات.',
    zipSaveToLabel: 'مجلد الاستخراج',
    zipDownloadSelectedBtn: 'تحميل المحدد',
    zipFilesUnit: 'ملفات',
    zipFileUnitSingular: 'ملف',
    zipExtractingMsg: 'جاري استخراج الملفات المحددة عبر HTTP Range...',
    zipExtractDonePrefix: 'تم استخراج',
    zipExtractFailedSuffix: 'فشل',
    zipOpenFolderBtn: 'فتح المجلد',
    zipCloseBtn: 'إغلاق',
    zipSelectionEmptyError: 'اختر ملفًا واحدًا غير مشفّر على الأقل للتحميل.',
  },
};
