; DAKSLE DockFind 설치 프로그램 (NSIS 3)
; 빌드(저장소 루트에서):
;   makensis /DVERSION=3.3.0 /DEXE=dist\QuickAccess.exe /DOUTDIR=dist installer\setup.nsi
; 현재 사용자용으로 설치하므로 관리자 권한이 필요 없습니다. 기존 설정
; (%APPDATA%\QuickAccess)과 자동 실행 값(QuickAccessLauncher)은 그대로 쓰입니다.
Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma

!ifndef VERSION
  !define VERSION "0.0.0"
!endif
!ifndef EXE
  !define EXE "..\dist\QuickAccess.exe"
!endif
!ifndef OUTDIR
  !define OUTDIR "..\dist"
!endif
!define APPNAME   "DAKSLE DockFind"
!define EXENAME   "QuickAccess.exe"
!define UNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\DAKSLE DockFind"
!define RUNKEY    "Software\Microsoft\Windows\CurrentVersion\Run"
!define RUNVALUE  "QuickAccessLauncher"
!define ROOT      ".."

Name "${APPNAME}"
OutFile "${OUTDIR}\DAKSLE-DockFind-Setup-${VERSION}.exe"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\DAKSLE DockFind"
InstallDirRegKey HKCU "${UNINSTKEY}" "InstallLocation"
BrandingText "${APPNAME} ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=1042 "ProductName" "${APPNAME}"
VIAddVersionKey /LANG=1042 "FileDescription" "${APPNAME} 설치 프로그램"
VIAddVersionKey /LANG=1042 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=1042 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=1042 "LegalCopyright" "DAKSLE"

!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"

!define MUI_ICON   "${ROOT}\assets\quickaccess.ico"
!define MUI_UNICON "${ROOT}\assets\quickaccess.ico"
!define MUI_ABORTWARNING
!define MUI_COMPONENTSPAGE_NODESC
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXENAME}"
!define MUI_FINISHPAGE_RUN_TEXT "지금 ${APPNAME} 실행"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE DirLeave
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Korean"

; 실행 중인 DockFind(설치판·포터블 모두)를 닫는다. 3.2.1부터는 --quit 신호로
; 깔끔하게 끝나고, 그 전 버전은 강제로 끝낸다. 관리자 권한으로 실행 중인
; 옛 버전은 끝낼 수 없으므로 사용자에게 트레이에서 종료하도록 안내한다.
!macro CloseRunning EXEPATH
  ExecWait '"${EXEPATH}" --quit' $0
  ${If} $0 != 0
    nsExec::Exec 'taskkill /IM ${EXENAME} /F'
    Pop $0
    Sleep 800
  ${EndIf}
!macroend

Section "프로그램 (필수)" SecMain
  SectionIn RO
  InitPluginsDir
  SetOutPath "$PLUGINSDIR"
  File "/oname=closer.exe" "${EXE}"
  !insertmacro CloseRunning "$PLUGINSDIR\closer.exe"

  SetOutPath "$INSTDIR"
  retry:
  ClearErrors
  File "${EXE}"
  ${If} ${Errors}
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "DockFind가 아직 실행 중이라 파일을 바꿀 수 없습니다.$\r$\n$\r$\n작업 표시줄 트레이의 DockFind 아이콘을 오른쪽 클릭해 '종료'를 누른 뒤 [다시 시도]를 눌러 주세요." /SD IDCANCEL IDRETRY retry
    Abort "DockFind가 실행 중이라 설치를 마치지 못했습니다."
  ${EndIf}
  File "${ROOT}\LICENSE"
  File "${ROOT}\THIRD_PARTY_NOTICES.md"
  File "${ROOT}\assets\FONT-LICENSE-Mabinogi.txt"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  CreateShortcut "$SMPROGRAMS\${APPNAME}.lnk" "$INSTDIR\${EXENAME}"

  ; 설정 > 앱 > 설치된 앱(프로그램 제거)에 등록
  WriteRegStr   HKCU "${UNINSTKEY}" "DisplayName" "${APPNAME}"
  WriteRegStr   HKCU "${UNINSTKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr   HKCU "${UNINSTKEY}" "Publisher" "DAKSLE"
  WriteRegStr   HKCU "${UNINSTKEY}" "DisplayIcon" "$INSTDIR\${EXENAME},0"
  WriteRegStr   HKCU "${UNINSTKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr   HKCU "${UNINSTKEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr   HKCU "${UNINSTKEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegStr   HKCU "${UNINSTKEY}" "URLInfoAbout" "https://github.com/Daksle-number-13/quickaccess-launcher"
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINSTKEY}" "EstimatedSize" "$0"
SectionEnd

Section "바탕화면 바로가기" SecDesktop
  CreateShortcut "$DESKTOP\${APPNAME}.lnk" "$INSTDIR\${EXENAME}"
SectionEnd

; 고른 폴더에 쓸 수 있는지 미리 확인 (관리자 권한 없이 설치하므로 Program Files 등은 불가)
Function DirLeave
  ClearErrors
  CreateDirectory "$INSTDIR"
  FileOpen $0 "$INSTDIR\.write-test" w
  ${If} ${Errors}
    MessageBox MB_ICONEXCLAMATION|MB_OK "이 폴더에는 관리자 권한 없이 설치할 수 없습니다.$\r$\n$\r$\n$INSTDIR$\r$\n$\r$\n다른 폴더(예: C:\Tools\DAKSLE DockFind)를 골라 주세요."
    Abort
  ${EndIf}
  FileClose $0
  Delete "$INSTDIR\.write-test"
FunctionEnd

; 다시 설치(업그레이드)할 때 바탕화면 바로가기를 지워 두었으면 다시 만들지 않음
Function .onInit
  ReadRegStr $0 HKCU "${UNINSTKEY}" "InstallLocation"
  ${If} $0 != ""
  ${AndIfNot} ${FileExists} "$DESKTOP\${APPNAME}.lnk"
    SectionGetFlags ${SecDesktop} $1
    IntOp $1 $1 & 0xFFFFFFFE
    SectionSetFlags ${SecDesktop} $1
  ${EndIf}
FunctionEnd

Function .onInstSuccess
  ${If} ${Silent}
    Exec '"$INSTDIR\${EXENAME}"'
  ${EndIf}
FunctionEnd

Section "Uninstall"
  !insertmacro CloseRunning "$INSTDIR\${EXENAME}"
  Delete "$INSTDIR\${EXENAME}"
  Delete "$INSTDIR\${EXENAME}.old"
  Delete "$INSTDIR\${EXENAME}.new"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\THIRD_PARTY_NOTICES.md"
  Delete "$INSTDIR\FONT-LICENSE-Mabinogi.txt"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${APPNAME}.lnk"
  Delete "$DESKTOP\${APPNAME}.lnk"
  ; '시작할 때 관리자 권한으로 실행' 작업 (관리자 권한 없이는 지우지 못할 수 있음)
  nsExec::Exec '"$SYSDIR\schtasks.exe" /Delete /TN "DAKSLE DockFind Elevated" /F'
  Pop $0
  ; 자동 실행 값은 이 폴더의 DockFind를 가리킬 때만 지운다 (포터블 사본은 그대로)
  ReadRegStr $0 HKCU "${RUNKEY}" "${RUNVALUE}"
  StrLen $1 "$INSTDIR"
  StrCpy $2 $0 $1 1
  StrCpy $3 $0 $1
  ${If} $2 == "$INSTDIR"
  ${OrIf} $3 == "$INSTDIR"
    DeleteRegValue HKCU "${RUNKEY}" "${RUNVALUE}"
  ${EndIf}
  DeleteRegKey HKCU "${UNINSTKEY}"
  ; 바로가기·설정(%APPDATA%\QuickAccess)은 다시 설치할 때 이어 쓰도록 남겨 둔다
SectionEnd
