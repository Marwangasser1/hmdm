; HMDM Per-User NSIS Installer Hooks (Zero Admin Required)
; Registers Native Messaging manifest & HKCU keys cleanly.

Function HMDM_EscapeBackslashesFn
  Exch $R0 ; input string
  Push $R1 ; index
  Push $R2 ; char
  Push $R3 ; result
  Push $R4 ; len
  StrCpy $R3 ""
  StrLen $R4 $R0
  StrCpy $R1 0
  loop:
    IntCmp $R1 $R4 done done 0
    StrCpy $R2 $R0 1 $R1
    StrCmp $R2 "\" 0 copyChar
      StrCpy $R3 "$R3\\"
      Goto nextChar
    copyChar:
      StrCpy $R3 "$R3$R2"
    nextChar:
      IntOp $R1 $R1 + 1
      Goto loop
  done:
    StrCpy $R0 $R3
  Pop $R4
  Pop $R3
  Pop $R2
  Pop $R1
  Exch $R0
FunctionEnd

!macro NSIS_HOOK_POSTINSTALL
  CreateDirectory "$LOCALAPPDATA\HMDM"

  ; Escape INSTDIR backslashes for JSON manifest path
  Push "$INSTDIR\hmdm-nmh.exe"
  Call HMDM_EscapeBackslashesFn
  Pop $R9

  ; Chromium browsers Native Messaging manifest
  FileOpen $R8 "$LOCALAPPDATA\HMDM\com.hmdm.host.json" w
  FileWrite $R8 '{$\r$\n'
  FileWrite $R8 '  "name": "com.hmdm.host",$\r$\n'
  FileWrite $R8 '  "description": "HMDM Native Messaging Host Bridge",$\r$\n'
  FileWrite $R8 '  "path": "$R9",$\r$\n'
  FileWrite $R8 '  "type": "stdio",$\r$\n'
  FileWrite $R8 '  "allowed_origins": [$\r$\n'
  FileWrite $R8 '    "chrome-extension://pcbbdckhbnfgaafjppoladnldnlbfebd/",$\r$\n'
  FileWrite $R8 '    "chrome-extension://npooggihicekechajagjpdaednkngmdb/"$\r$\n'
  FileWrite $R8 '  ]$\r$\n'
  FileWrite $R8 '}$\r$\n'
  FileClose $R8

  ; Firefox Native Messaging manifest
  FileOpen $R8 "$LOCALAPPDATA\HMDM\com.hmdm.host.firefox.json" w
  FileWrite $R8 '{$\r$\n'
  FileWrite $R8 '  "name": "com.hmdm.host",$\r$\n'
  FileWrite $R8 '  "description": "HMDM Native Messaging Host Bridge (Firefox)",$\r$\n'
  FileWrite $R8 '  "path": "$R9",$\r$\n'
  FileWrite $R8 '  "type": "stdio",$\r$\n'
  FileWrite $R8 '  "allowed_extensions": [$\r$\n'
  FileWrite $R8 '    "hmdm@hanymansi.dev"$\r$\n'
  FileWrite $R8 '  ]$\r$\n'
  FileWrite $R8 '}$\r$\n'
  FileClose $R8

  ; HKCU Native Messaging Host registration (all 6 supported browsers, no Admin)
  WriteRegStr HKCU "Software\Google\Chrome\NativeMessagingHosts\com.hmdm.host" "" "$LOCALAPPDATA\HMDM\com.hmdm.host.json"
  WriteRegStr HKCU "Software\Microsoft\Edge\NativeMessagingHosts\com.hmdm.host" "" "$LOCALAPPDATA\HMDM\com.hmdm.host.json"
  WriteRegStr HKCU "Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\com.hmdm.host" "" "$LOCALAPPDATA\HMDM\com.hmdm.host.json"
  WriteRegStr HKCU "Software\Vivaldi\NativeMessagingHosts\com.hmdm.host" "" "$LOCALAPPDATA\HMDM\com.hmdm.host.json"
  WriteRegStr HKCU "Software\Opera Software\Opera Stable\NativeMessagingHosts\com.hmdm.host" "" "$LOCALAPPDATA\HMDM\com.hmdm.host.json"
  WriteRegStr HKCU "Software\Mozilla\NativeMessagingHosts\com.hmdm.host" "" "$LOCALAPPDATA\HMDM\com.hmdm.host.firefox.json"

  ; Per-user background Autostart (--minimized starts silently in Tray)
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "HMDM" '"$INSTDIR\hmdm.exe" --minimized'

  ; Edge External Extension auto-install key (official Edge Add-ons CRX ID)
  WriteRegStr HKCU "Software\Microsoft\Edge\Extensions\pcbbdckhbnfgaafjppoladnldnlbfebd" "update_url" "https://edge.microsoft.com/extensionwebstorebase/v1/crx"
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  DeleteRegKey HKCU "Software\Google\Chrome\NativeMessagingHosts\com.hmdm.host"
  DeleteRegKey HKCU "Software\Microsoft\Edge\NativeMessagingHosts\com.hmdm.host"
  DeleteRegKey HKCU "Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\com.hmdm.host"
  DeleteRegKey HKCU "Software\Vivaldi\NativeMessagingHosts\com.hmdm.host"
  DeleteRegKey HKCU "Software\Opera Software\Opera Stable\NativeMessagingHosts\com.hmdm.host"
  DeleteRegKey HKCU "Software\Mozilla\NativeMessagingHosts\com.hmdm.host"
  DeleteRegKey HKCU "Software\Microsoft\Edge\Extensions\pcbbdckhbnfgaafjppoladnldnlbfebd"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "HMDM"
  Delete "$LOCALAPPDATA\HMDM\com.hmdm.host.json"
  Delete "$LOCALAPPDATA\HMDM\com.hmdm.host.firefox.json"
!macroend
