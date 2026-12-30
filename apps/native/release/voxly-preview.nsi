; Installs Voxly Preview for every user of the computer, and removes it. `release.mjs pack`
; builds it and gives it VERSION, PROGRAM, LICENSE and OUTPUT.
;
;   /S          asks and shows nothing
;   /UPDATE     the program replaces itself: it takes care of closing and starting again
;
; It never touches a file of a member, and neither does the uninstaller: both have an
; administrator's rights, and in those folders a program of the member could turn a deletion to
; somewhere else. It does not register the voxly: links either:
; each member's program does that when it starts, because today's Voxly may have them.

Unicode true
SetCompressor /SOLID lzma
RequestExecutionLevel admin
ManifestDPIAware true
ManifestSupportedOS Win10

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"
!include "WordFunc.nsh"
!include "x64.nsh"
!include "WinVer.nsh"
!include "Win\COM.nsh"
!include "Win\Propkey.nsh"
!define /ifndef VT_LPWSTR 31

; The same as in platform/src/identity.rs, which a test compares.
!define NAME "Voxly Preview"
!define ID "app.voxly.preview"
!define FILE "voxly-preview.exe"
!define INSTANCE "app.voxly.preview.instance"
!define LOG "voxly-preview.log"
!define INSTALLED "Software\Microsoft\Windows\CurrentVersion\Uninstall\${ID}"
; What Preview writes on its own entry for the links.
!define LINKS "URL:${NAME}"
!define ICON "${__FILEDIR__}\..\platform\voxly-preview.ico"

Name "${NAME}"
OutFile "${OUTPUT}"
BrandingText "${NAME} ${VERSION}"
ShowInstDetails nevershow
ShowUninstDetails nevershow
VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=0 "ProductName" "${NAME}"
VIAddVersionKey /LANG=0 "FileDescription" "${NAME} Setup"
VIAddVersionKey /LANG=0 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=0 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=0 "LegalCopyright" "GPL-3.0-only"

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TEXT "$(WELCOME)"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_NOREBOOTSUPPORT
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_TEXT "$(START)"
!define MUI_FINISHPAGE_RUN_FUNCTION StartAsMember
!insertmacro MUI_PAGE_FINISH

; Before anything goes, and with room for what stays.
!define MUI_WELCOMEPAGE_TEXT "$(KEEPS)"
!insertmacro MUI_UNPAGE_WELCOME
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

; Windows' own language, and English for whoever has another.
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Turkish"

LangString WELCOME ${LANG_ENGLISH} "This installs ${NAME} ${VERSION} for everyone who uses this computer.$\r$\n$\r$\nIt stands beside Voxly, if you have that, and changes nothing in it."
LangString WELCOME ${LANG_TURKISH} "Bu, ${NAME} ${VERSION} uygulamasını bu bilgisayarı kullanan herkes için kurar.$\r$\n$\r$\nVoxly yüklüyse onun yanında durur ve onda hiçbir şeyi değiştirmez."
LangString START ${LANG_ENGLISH} "Open ${NAME}"
LangString START ${LANG_TURKISH} "${NAME} uygulamasını aç"
LangString KEEPS ${LANG_ENGLISH} "This removes the program and its Start menu entry.$\r$\n$\r$\nEveryone who used ${NAME} on this computer keeps their sign-ins, addresses and settings, in these two folders of their own:$\r$\n%APPDATA%\${ID}$\r$\n%LOCALAPPDATA%\${ID}$\r$\n$\r$\nTheir log stays too: %TEMP%\${LOG}$\r$\n$\r$\nWindows users who are not signed in now also keep the entries that open Voxly links with ${NAME} and name its notifications."
LangString KEEPS ${LANG_TURKISH} "Bu, programı ve Başlat menüsündeki girişini kaldırır.$\r$\n$\r$\nBu bilgisayarda ${NAME} kullanan herkesin oturumları, adresleri ve ayarları, kendisine ait şu iki klasörde kalır:$\r$\n%APPDATA%\${ID}$\r$\n%LOCALAPPDATA%\${ID}$\r$\n$\r$\nGünlükleri de kalır: %TEMP%\${LOG}$\r$\n$\r$\nŞu anda Windows oturumu açık olmayan kullanıcılarda, Voxly bağlantılarını ${NAME} ile açan ve bildirimlerine ad veren girişler de kalır."
LangString OPEN ${LANG_ENGLISH} "${NAME} is open. Quit it from its icon beside the clock, and then retry."
LangString OPEN ${LANG_TURKISH} "${NAME} açık. Saatin yanındaki simgesinden çık ve yeniden dene."
LangString NEWER ${LANG_ENGLISH} "A newer version of ${NAME} is installed already. To go back to this one, remove the newer one first."
LangString NEWER ${LANG_TURKISH} "${NAME} uygulamasının daha yeni bir sürümü zaten yüklü. Bu sürüme dönmek için önce yenisini kaldır."
LangString TOO_OLD ${LANG_ENGLISH} "${NAME} needs 64-bit Windows 10 or later."
LangString TOO_OLD ${LANG_TURKISH} "${NAME} için 64 bit Windows 10 veya sonrası gerekir."
LangString FAILED ${LANG_ENGLISH} "${NAME} could not be written to $INSTDIR. What was there before is still there."
LangString FAILED ${LANG_TURKISH} "${NAME}, $INSTDIR klasörüne yazılamadı. Önceden orada olan duruyor."

Var Updating

; Says what is wrong, unless nobody is there to read it, and ends with a code of its own.
!macro Refuse text
  MessageBox MB_OK|MB_ICONSTOP "${text}" /SD IDOK
  SetErrorLevel 2
  Quit
!macroend

; Only the window of whoever runs this can be found. Another user's copy goes on with the
; old file until it ends.
!macro WaitUntilClosed
  ${DoWhile} 1 = 1
    FindWindow $0 "${INSTANCE}"
    ${If} $0 = 0
      ${ExitDo}
    ${EndIf}
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(OPEN)" /SD IDCANCEL IDRETRY +3
      SetErrorLevel 2
      Quit
  ${Loop}
!macroend

Function .onInit
  ${IfNot} ${RunningX64}
  ${OrIfNot} ${AtLeastWin10}
    !insertmacro Refuse "$(TOO_OLD)"
  ${EndIf}
  SetRegView 64
  SetShellVarContext all
  ; Always here, whatever /D says: only administrators can write in this folder, and updates
  ; depend on that.
  StrCpy $INSTDIR "$PROGRAMFILES64\${NAME}"

  StrCpy $Updating 0
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/UPDATE" $1
  ${IfNot} ${Errors}
    StrCpy $Updating 1
  ${EndIf}

  ReadRegStr $0 HKLM "${INSTALLED}" "DisplayVersion"
  ${If} $0 != ""
    ${VersionCompare} "$0" "${VERSION}" $1
    ${If} $1 = 1
      !insertmacro Refuse "$(NEWER)"
    ${EndIf}
  ${EndIf}
  ${If} $Updating = 0
    !insertmacro WaitUntilClosed
  ${EndIf}
FunctionEnd

; Through Explorer, so that it runs with the member's rights and not an administrator's.
Function StartAsMember
  Exec '"$WINDIR\explorer.exe" "$INSTDIR\${FILE}"'
FunctionEnd

; Windows shows notifications and groups windows by this ID, which it takes from here.
Function NameShortcut
  !insertmacro ComHlpr_CreateInProcInstance ${CLSID_ShellLink} ${IID_IShellLink} r0 ""
  ${If} $0 P<> 0
    ${IUnknown::QueryInterface} $0 '("${IID_IPersistFile}",.r1)'
    ${If} $1 P<> 0
      ${IPersistFile::Load} $1 '("$SMPROGRAMS\${NAME}.lnk", ${STGM_READWRITE})'
      ${IUnknown::QueryInterface} $0 '("${IID_IPropertyStore}",.r2)'
      ${If} $2 P<> 0
        System::Call 'oleaut32::SysAllocString(w "${ID}")p.r3'
        System::Call '*${SYSSTRUCT_PROPERTYKEY}(${PKEY_AppUserModel_ID})p.r4'
        System::Call '*${SYSSTRUCT_PROPVARIANT}(${VT_LPWSTR},,&i4 $3)p.r5'
        ${IPropertyStore::SetValue} $2 '($4,$5)'
        System::Free $4
        System::Free $5
        System::Call 'oleaut32::SysFreeString(p $3)'
        ${IPropertyStore::Commit} $2 ""
        ${IUnknown::Release} $2 ""
        ${IPersistFile::Save} $1 '("$SMPROGRAMS\${NAME}.lnk",1)'
      ${EndIf}
      ${IUnknown::Release} $1 ""
    ${EndIf}
    ${IUnknown::Release} $0 ""
  ${EndIf}
FunctionEnd

Section
  SetOutPath $INSTDIR
  ; From an update while somebody still had the old one open.
  Delete "$INSTDIR\*.old"

  ; Whole first, and under another name. An error is an error here, not a question.
  SetOverwrite try
  ClearErrors
  File "/oname=${FILE}.new" "${PROGRAM}"
  ${If} ${Errors}
    Delete "$INSTDIR\${FILE}.new"
    !insertmacro Refuse "$(FAILED)"
  ${EndIf}

  ; Windows lets a program that runs have another name, but not go.
  StrCpy $1 ""
  ${If} ${FileExists} "$INSTDIR\${FILE}"
    StrCpy $2 0
    ${Do}
      IntOp $2 $2 + 1
      StrCpy $1 "$INSTDIR\${FILE}.$2.old"
    ${LoopWhile} ${FileExists} "$1"
    ClearErrors
    Rename "$INSTDIR\${FILE}" "$1"
    ${If} ${Errors}
      Delete "$INSTDIR\${FILE}.new"
      !insertmacro Refuse "$(FAILED)"
    ${EndIf}
  ${EndIf}
  ClearErrors
  Rename "$INSTDIR\${FILE}.new" "$INSTDIR\${FILE}"
  ${If} ${Errors}
    ${If} $1 != ""
      Rename "$1" "$INSTDIR\${FILE}"
    ${EndIf}
    Delete "$INSTDIR\${FILE}.new"
    !insertmacro Refuse "$(FAILED)"
  ${EndIf}
  ${If} $1 != ""
    ; At once, or when Windows starts the next time. Nobody has to restart it for this.
    Delete /REBOOTOK "$1"
    SetRebootFlag false
  ${EndIf}

  File "/oname=LICENSE.txt" "${LICENSE}"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  ; Who took the entry out of the Start menu does not get it back with every update.
  ${If} $Updating = 0
    CreateShortcut "$SMPROGRAMS\${NAME}.lnk" "$INSTDIR\${FILE}"
    Call NameShortcut
  ${EndIf}

  WriteRegStr HKLM "${INSTALLED}" "DisplayName" "${NAME}"
  WriteRegStr HKLM "${INSTALLED}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "${INSTALLED}" "DisplayIcon" "$INSTDIR\${FILE}"
  WriteRegStr HKLM "${INSTALLED}" "Publisher" "Voxly"
  WriteRegStr HKLM "${INSTALLED}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKLM "${INSTALLED}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKLM "${INSTALLED}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKLM "${INSTALLED}" "NoModify" 1
  WriteRegDWORD HKLM "${INSTALLED}" "NoRepair" 1
  SectionGetSize 0 $0
  WriteRegDWORD HKLM "${INSTALLED}" "EstimatedSize" $0
SectionEnd

Function un.onInit
  SetRegView 64
  SetShellVarContext all
  ; Not wherever somebody may have put this file.
  StrCpy $INSTDIR "$PROGRAMFILES64\${NAME}"
  !insertmacro WaitUntilClosed
FunctionEnd

; What the program and Windows wrote for each Windows user who is signed in: who opens the
; links, and the name on notifications. An entry of any other program stays.
Function un.ForgetUsers
  StrCpy $0 0
  ${Do}
    EnumRegKey $1 HKU "" $0
    ${If} $1 == ""
      ${ExitDo}
    ${EndIf}
    IntOp $0 $0 + 1
    ReadRegStr $2 HKU "$1\Software\Classes\voxly" ""
    ${If} $2 == "${LINKS}"
      DeleteRegKey HKU "$1\Software\Classes\voxly"
    ${EndIf}
    DeleteRegKey HKU "$1\Software\Classes\AppUserModelId\${ID}"
  ${Loop}
FunctionEnd

Section "Uninstall"
  Delete "$INSTDIR\*.old"
  ClearErrors
  Delete "$INSTDIR\${FILE}"
  ${If} ${Errors}
    ; Another Windows user still has it open.
    Rename "$INSTDIR\${FILE}" "$INSTDIR\${FILE}.0.old"
    Delete /REBOOTOK "$INSTDIR\${FILE}.0.old"
  ${EndIf}
  Delete "$INSTDIR\${FILE}.new"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\uninstall.exe"
  RMDir /r "$INSTDIR\update"
  RMDir /REBOOTOK "$INSTDIR"
  SetRebootFlag false
  Delete "$SMPROGRAMS\${NAME}.lnk"
  Call un.ForgetUsers
  DeleteRegKey HKLM "${INSTALLED}"
SectionEnd
