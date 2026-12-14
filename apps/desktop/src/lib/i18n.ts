export type Lang = 'en' | 'ar';

export interface UiDictionary {
  subtitle: string;
  seniorMode: string;
  classicMode: string;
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
  seniorBannerTitle: string;
  seniorBannerDesc: string;
  classicShellTag: string;
  classicShellDesc: string;
}

export const DICTIONARY: Record<Lang, UiDictionary> = {
  en: {
    subtitle: 'Hany Mansi Download Manager',
    seniorMode: 'Senior Mode',
    classicMode: 'IDM Classic',
    ipcHeading: 'Browser Native Messaging',
    refreshBtn: 'Refresh',
    pipeLabel: 'Named Pipe',
    waitingIpc: 'Waiting for the first message from the browser extension...',
    messageFrom: 'Source',
    toolsHeading: 'Managed Tools (SHA-256)',
    loadingTools: 'Loading tool manifest...',
    toolInstalled: 'Verified',
    toolCorrupted: 'Corrupted',
    toolMissing: 'Not Installed',
    seniorBannerTitle: 'Simple Mode Ready — Click Download on Any Video in Your Browser',
    seniorBannerDesc:
      'Videos are saved automatically in universal H.264 720p MP4 quality under Videos\\HMDM.',
    classicShellTag: 'IDM Classic Workspace',
    classicShellDesc:
      'Ready for the download queue table, categories sidebar, and toolbar in the upcoming MVP steps.',
  },
  ar: {
    subtitle: 'هاني منسي داونلود مانجر',
    seniorMode: 'الوضع المبسط',
    classicMode: 'الوضع الكلاسيكي',
    ipcHeading: 'اتصال إضافة المتصفح',
    refreshBtn: 'تحديث',
    pipeLabel: 'قناة الاتصال',
    waitingIpc: 'في انتظار أول رسالة من إضافة المتصفح...',
    messageFrom: 'المصدر',
    toolsHeading: 'الأدوات المعتمدة (SHA-256)',
    loadingTools: 'جاري تحميل قائمة الأدوات...',
    toolInstalled: 'مثبّت وموثّق',
    toolCorrupted: 'تالف',
    toolMissing: 'غير مثبّت',
    seniorBannerTitle: 'الوضع المبسط جاهز — اضغط تحميل فوق أي فيديو في المتصفح',
    seniorBannerDesc:
      'سيتم حفظ الفيديو تلقائيًا بجودة متوافقة مع كل الأجهزة داخل مجلد Videos\\HMDM.',
    classicShellTag: 'واجهة التحميل الكلاسيكية',
    classicShellDesc:
      'جاهزة لربط جدول التحميلات وشريط الأدوات وشجرة التصنيفات في الخطوات القادمة.',
  },
};
