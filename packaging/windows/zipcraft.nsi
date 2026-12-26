; SPDX-FileCopyrightText: 2026 Hacking Labs APS
; SPDX-License-Identifier: MIT OR Apache-2.0
; ZipCraft per-user installer for Windows 10/11 x64 (NSIS 3, Modern UI 2).
;
; Build: makensis -DVERSION=0.3.0 -DSRCDIR=<folder with the files> -DOUTFILE=<setup.exe> zipcraft.nsi
; Installs for the current user only (no administrator rights) into
; %LOCALAPPDATA%\Programs\ZipCraft, adds a Start menu shortcut and an entry in
; "Installed apps". It changes no file associations and not the PATH.
; Silent: setup.exe /S [/D=<folder>]; uninstall: uninstall.exe /S.

Unicode true
!include "MUI2.nsh"

!ifndef VERSION
  !error "Pass -DVERSION=x.y.z"
!endif
!ifndef SRCDIR
  !error "Pass -DSRCDIR=<folder with zipcraft.exe, zipcraft-cli.exe and the documents>"
!endif
!ifndef OUTFILE
  !define OUTFILE "ZipCraft-${VERSION}-windows-x64-setup.exe"
!endif

!define APP "ZipCraft"
!define PUBLISHER "Hacking Labs APS"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\ZipCraft"
!define SETTINGS_KEY "Software\Hacking Labs APS\ZipCraft"

Name "${APP} ${VERSION}"
OutFile "${OUTFILE}"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\${APP}"
InstallDirRegKey HKCU "${SETTINGS_KEY}" "InstallDir"
SetCompressor /SOLID lzma
ManifestDPIAware true
ShowInstDetails show

VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=1033 "ProductName" "${APP}"
VIAddVersionKey /LANG=1033 "CompanyName" "${PUBLISHER}"
VIAddVersionKey /LANG=1033 "LegalCopyright" "(c) 2026 ${PUBLISHER}"
VIAddVersionKey /LANG=1033 "FileDescription" "${APP} installer"
VIAddVersionKey /LANG=1033 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=1033 "ProductVersion" "${VERSION}"

!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\zipcraft.exe"
; WelcomeText is a language string defined after the languages below.
!define MUI_WELCOMEPAGE_TEXT "$(WelcomeText)"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

; The first language is the default; the installer follows the Windows language.
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Italian"

LangString WelcomeText ${LANG_ENGLISH} "This installs ZipCraft ${VERSION}, an offline ZIP and 7Z archive manager, for your user account only. No administrator rights are needed.$\r$\n$\r$\nDeveloped by Hacking Labs APS. The program is not digitally signed."
LangString WelcomeText ${LANG_ITALIAN} "Verrà installato ZipCraft ${VERSION}, gestore di archivi ZIP e 7Z che funziona senza rete, solo per il tuo account utente. Non servono diritti di amministratore.$\r$\n$\r$\nSviluppato da Hacking Labs APS. Il programma non è firmato digitalmente."

Section "ZipCraft" SecMain
  SectionIn RO
  SetOutPath "$INSTDIR"
  File "${SRCDIR}\zipcraft.exe"
  File "${SRCDIR}\zipcraft-cli.exe"
  File "${SRCDIR}\README.md"
  File "${SRCDIR}\README.it.md"
  File "${SRCDIR}\CHANGELOG.md"
  File "${SRCDIR}\ATTRIBUTION.md"
  File "${SRCDIR}\THIRD-PARTY-NOTICES.md"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\zipcraft.exe" "" "$INSTDIR\zipcraft.exe" 0

  WriteRegStr HKCU "${SETTINGS_KEY}" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "${PUBLISHER}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\zipcraft.exe"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "URLInfoAbout" "https://github.com/hackinglabs-stack/zipcraft-public"
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
SectionEnd

; Removes only the files this installer wrote: never the whole folder, which
; the user may have chosen to share with other files.
Section "Uninstall"
  Delete "$INSTDIR\zipcraft.exe"
  Delete "$INSTDIR\zipcraft-cli.exe"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\README.it.md"
  Delete "$INSTDIR\CHANGELOG.md"
  Delete "$INSTDIR\ATTRIBUTION.md"
  Delete "$INSTDIR\THIRD-PARTY-NOTICES.md"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${APP}.lnk"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  DeleteRegKey HKCU "${SETTINGS_KEY}"
SectionEnd
