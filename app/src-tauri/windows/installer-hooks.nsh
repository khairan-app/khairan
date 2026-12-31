; Hooks of the Windows NSIS installer (tauri.windows.conf.json, bundle.windows.nsis.installerHooks;
; issue #971). Kept to ASCII.
;
; Install folder. Per user, Tauri's template installs into "$LOCALAPPDATA\${PRODUCTNAME}", that is
; %LOCALAPPDATA%\Steno: Steno's own data folder (database, recordings, models; paths.rs). The
; programs go to %LOCALAPPDATA%\Programs\Steno instead, the Windows convention for per-user apps,
; so that an uninstall, a failed update or the uninstaller's "delete app data" option never works
; inside the data folder. The template offers no setting for the default folder and no hook in
; .onInit; this one runs at the start of the install section, before any file is written and
; before the folder is recorded in the registry (uninstaller, updates). It also applies when the
; data folder was chosen by hand on the directory page, or passed with /D=.
; An update finds the previous folder in the registry and keeps it.

;
; Programs in use. Windows neither writes over a program that runs nor deletes it, and the template closes
; khairan-app.exe only. The others may outlive it: an agent keeps `khairan.exe mcp` open for hours, and a helper ends a
; moment after the app. Silent (an update, install.ps1), the install would skip the file and leave an old program beside
; the new app; otherwise it would ask what to do of each.
; An install puts them aside: Windows renames a program that runs, so the agent keeps its connection and the new program
; takes the name. What was put aside goes at the end of the install, or with the next one, or the uninstall, when it still ran.
; An uninstall closes them.
;
; The app is closed here rather than by the template's own check (CheckIfAppIsRunning), which runs after these hooks. That
; check has Windows close whatever has khairan-app.exe open, and Windows closes nobody, not even the app, when one of them
; is not the user's to close: an antivirus, a backup or, on an ARM computer, the service that translates x64 programs
; (XtaCache), during a program's first minutes. The template then gives up: a silent update stopped there without a word.
; Here Windows is given our own processes only, and the app's file is put aside too, so that the check finds nobody.

; Khairan already installed. The installer of a newer version, opened over it, updates it.
; With its window, the template would first advise to uninstall the old version (reinstall.nsh), which ends the agent's
; `khairan.exe mcp` and takes the app off the task bar, for nothing: an install replaces every program. It would then ask
; for a folder, where a second Khairan would go. From the end of the welcome (KhairanAfterWelcome) to the install
; (NSIS_HOOK_PREINSTALL), it is told that nobody is there to answer ($PassiveMode): it shows neither page and keeps the
; folder. Its page about the installed version stays for the same one (repair, uninstall) and for a newer one, which is
; never replaced.
; Without a window (the update from the app, install.ps1), it is told two things:
; - that this is an update ($UpdateMode): it leaves the shortcuts as they are, instead of putting an icon on the desktop
;   each time, even for someone who threw it away;
; - the language, which only the pages write down: without it, the uninstaller opens on a window that asks for one, in
;   English.

; What the uninstall leaves. The data folder stays, as on macOS and Linux, and the box that Tauri puts in the uninstaller's window
; ("delete the application data") never erased it: the window says so before anything is removed (khairanUninstall, in
; installer-english.nsh and installer-french.nsh).
!define MUI_UNCONFIRMPAGE_TEXT_TOP "$(khairanUninstall)"
!define MUI_UNCONFIRMPAGE_TEXT_LOCATION "$(khairanInstalledIn)"

; 1 when the window updates an older Khairan.
Var KhairanUpdates

; Called by the first page declared after this file, the welcome.
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE KhairanAfterWelcome

; ${Version} gets that of the WebView2 of the computer, else of this user's, and nothing without any (webview2.nsh).
!macro KHAIRAN_WEBVIEW2 Version
  ReadRegStr ${Version} HKLM "SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" "pv"
  ${If} ${Version} == ""
    ReadRegStr ${Version} HKCU "SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" "pv"
  ${EndIf}
!macroend

; Inserted by the template once its variables and names are defined, which is too early here.
!macro NSIS_HOOK_PREFINISHPAGE
  VIAddVersionKey "CompanyName" "${MANUFACTURER}"
  Function KhairanAfterWelcome
    ReadRegStr $0 SHCTX "${UNINSTKEY}" "DisplayVersion"
    ${If} $0 != ""
      nsis_tauri_utils::SemverCompare "${VERSION}" "$0"
      Pop $0
      ${If} $0 = 1
        StrCpy $KhairanUpdates 1
        StrCpy $PassiveMode 1
      ${EndIf}
    ${EndIf}
  FunctionEnd

  ; WebView2, before the template's own section, which stops the whole install as soon as Microsoft's installer fails. A new
  ; Windows 10 installs it by itself in its first minutes, and that installer fails when it is asked for the same thing meanwhile.
  ; This section asks for it, then waits until it is there, whoever brought it. The template's looks again after it: it goes on,
  ; or tries once more and says why it cannot.
  Section
    !insertmacro KHAIRAN_WEBVIEW2 $0
    ${If} $0 == ""
    ${AndIf} $UpdateMode <> 1
      InitPluginsDir
      DetailPrint "$(webview2Downloading)"
      NSISdl::download "https://go.microsoft.com/fwlink/p/?LinkId=2124703" "$PLUGINSDIR\MicrosoftEdgeWebview2Setup.exe"
      Pop $0
      ${If} $0 == "success"
        DetailPrint "$(installingWebview2)"
        ExecWait '"$PLUGINSDIR\MicrosoftEdgeWebview2Setup.exe" /silent /install' $0
        ${ForEach} $1 1 120 + 1
          !insertmacro KHAIRAN_WEBVIEW2 $0
          ${If} $0 != ""
            ${ExitFor}
          ${EndIf}
          Sleep 500
        ${Next}
      ${EndIf}
    ${EndIf}
  SectionEnd

  ; An install that stops midway leaves the version that was there. The app, which closed for its update, opens again: /R asks for
  ; it, as in the template's .onInstSuccess.
  Function .onInstFailed
    ; Out of the folders to remove: Windows keeps the one that a program works in.
    SetOutPath $TEMP
    ${If} $KhairanAside != ""
      !insertmacro KHAIRAN_PUT_BACK "khairan-app.exe"
      !insertmacro KHAIRAN_PUT_BACK "khairan.exe"
      !insertmacro KHAIRAN_PUT_BACK "khairan-audio.exe"
      !insertmacro KHAIRAN_PUT_BACK "khairan-llm.exe"
    ${EndIf}
    ; The one that a first install has just made, when it is empty.
    RMDir $INSTDIR
    ${GetParameters} $0
    ${GetOptions} $0 "/R" $1
    ${IfNot} ${Errors}
      StrCpy $KhairanOpened 1
    ${EndIf}
    !insertmacro KHAIRAN_OPEN_AGAIN
  FunctionEnd
!macroend

; Size of RM_PROCESS_INFO, which starts with the process (RM_UNIQUE_PROCESS).
!define KHAIRAN_RM_PROCESS 668

; How many processes of Khairan run the app of the install folder.
Var KhairanRuns

; 1 when one of them was started after the installer: whoever quits Khairan for its update opens it again at once, seconds
; before the new version is there. The installer closes it, and gives it back.
Var KhairanOpened

!macro KHAIRAN_OPEN_AGAIN
  ${If} ${Silent}
  ${AndIf} $KhairanOpened = 1
  ${AndIf} ${FileExists} "$INSTDIR\khairan-app.exe"
    nsis_tauri_utils::RunAsUser "$INSTDIR\khairan-app.exe" ""
  ${EndIf}
!macroend

; ${Count} gets how many processes of Khairan have the file open. With ${Close} 1, they are asked to close, then made to.
!macro KHAIRAN_PROCESSES Path Close Count
  Push "${Close}"
  Push "${Path}"
  !insertmacro CallArtificialFunction KhairanProcesses
  Pop ${Count}
!macroend

!macro KhairanProcesses
  System::Store S
  Pop $0
  Pop $1
  StrCpy $R0 0
  ; When the installer itself started.
  System::Call 'kernel32::GetProcessTimes(p -1, *l .R2, *l 0, *l 0, *l 0)'
  ; Who has the file open. $2: the session, $3: how many, $4: the list.
  System::Call 'RSTRTMGR::RmStartSession(*i .r2, i 0, w) i .r9'
  ${If} $9 == 0
    System::Call 'RSTRTMGR::RmRegisterResources(i r2, i 1, *w r0, i 0, p 0, i 0, p 0) i .r9'
    System::Call 'RSTRTMGR::RmGetList(i r2, *i .r3, *i 0, p 0, *i 0) i .r9'
    ; ERROR_MORE_DATA: somebody.
    ${If} $9 = 234
      ; A few more, for those that come meanwhile.
      IntOp $3 $3 + 8
      IntOp $9 $3 * ${KHAIRAN_RM_PROCESS}
      System::Alloc $9
      Pop $4
      System::Call 'RSTRTMGR::RmGetList(i r2, *i 0, *i r3 r3, p r4, *i 0) i .r9'
      ; Ours among them, by the name of their program. $5: a session for them alone, $6: one of the list.
      System::Call 'RSTRTMGR::RmStartSession(*i .r5, i 0, w) i .r8'
      ${If} $8 == 0
        ${If} $9 = 0
          StrCpy $6 $4
          ${ForEach} $7 1 $3 + 1
            StrCpy $R1 ""
            ; Its number, and when it started.
            System::Call '*$6(i .r8, l .R3)'
            ; PROCESS_QUERY_LIMITED_INFORMATION
            System::Call 'kernel32::OpenProcess(i 0x1000, i 0, i r8) p .r8'
            ${If} $8 P<> 0
              System::Call 'kernel32::QueryFullProcessImageNameW(p r8, i 0, w .R1, *i ${NSIS_MAX_STRLEN}) i .r9'
              System::Call 'kernel32::CloseHandle(p r8)'
            ${EndIf}
            ${GetFileName} "$R1" $R1
            StrCpy $R1 $R1 7
            ${If} $R1 == "khairan"
              IntOp $R0 $R0 + 1
              System::Call 'RSTRTMGR::RmRegisterResources(i r5, i 0, p 0, i 1, p r6, i 0, p 0) i .r9'
              System::Int64Op $R3 > $R2
              Pop $9
              ${If} $9 = 1
                StrCpy $KhairanOpened 1
              ${EndIf}
            ${EndIf}
            IntPtrOp $6 $6 + ${KHAIRAN_RM_PROCESS}
          ${Next}
          ${If} $1 = 1
          ${AndIf} $R0 > 0
            System::Call 'RSTRTMGR::RmShutdown(i r5, i ${RmForceShutdown}, p 0) i .r9'
          ${EndIf}
        ${EndIf}
        System::Call 'RSTRTMGR::RmEndSession(i r5)'
      ${EndIf}
      System::Free $4
    ${EndIf}
    System::Call 'RSTRTMGR::RmEndSession(i r2)'
  ${EndIf}
  Push $R0
  System::Store L
!macroend

; Closes the app if it runs. When someone is there to answer, asks first, in the template's words.
!macro KHAIRAN_CLOSE_APP
  !insertmacro KHAIRAN_PROCESSES "$INSTDIR\${MAINBINARYNAME}.exe" 0 $KhairanRuns
  ${If} $KhairanRuns > 0
    ${IfNot} ${Silent}
    ${AndIf} $PassiveMode <> 1
      nsis_tauri_utils::StrReplace "$(appRunningOkKill)" "{{product_name}}" "${PRODUCTNAME}"
      Pop $0
      ${If} ${Cmd} `MessageBox MB_OKCANCEL "$0" IDCANCEL`
        nsis_tauri_utils::StrReplace "$(appRunning)" "{{product_name}}" "${PRODUCTNAME}"
        Pop $0
        Abort "$0"
      ${EndIf}
    ${EndIf}
    !insertmacro KHAIRAN_PROCESSES "$INSTDIR\${MAINBINARYNAME}.exe" 1 $0
    ${ForEach} $1 1 20 + 1
      !insertmacro KHAIRAN_PROCESSES "$INSTDIR\${MAINBINARYNAME}.exe" 0 $KhairanRuns
      ${If} $KhairanRuns = 0
        ${ExitFor}
      ${EndIf}
      Sleep 250
    ${Next}
  ${EndIf}
!macroend

; The number that this install gives to the programs it puts aside.
Var KhairanAside

; "khairan.exe" becomes "khairan.exe.1.old". A file that Windows or an antivirus still reads once its program has ended gets a
; few seconds.
!macro KHAIRAN_PUT_ASIDE Name
  ${If} ${FileExists} "$INSTDIR\${Name}"
    ${ForEach} $1 1 20 + 1
      ClearErrors
      Rename "$INSTDIR\${Name}" "$INSTDIR\${Name}.$KhairanAside.old"
      ${IfNot} ${Errors}
        ${ExitFor}
      ${EndIf}
      Sleep 250
    ${Next}
  ${EndIf}
!macroend

; The old program takes its place back from the new one, which may be cut.
!macro KHAIRAN_PUT_BACK Name
  ${If} ${FileExists} "$INSTDIR\${Name}.$KhairanAside.old"
    ${ForEach} $1 1 20 + 1
      Delete "$INSTDIR\${Name}"
      ClearErrors
      Rename "$INSTDIR\${Name}.$KhairanAside.old" "$INSTDIR\${Name}"
      ${IfNot} ${Errors}
        ${ExitFor}
      ${EndIf}
      Sleep 250
    ${Next}
  ${EndIf}
!macroend

; Closes the program, then deletes it, with the same few seconds.
!macro KHAIRAN_REMOVE Name
  !insertmacro KHAIRAN_PROCESSES "$INSTDIR\${Name}" 1 $0
  ${ForEach} $1 1 20 + 1
    Delete "$INSTDIR\${Name}"
    ${IfNot} ${FileExists} "$INSTDIR\${Name}"
      ${ExitFor}
    ${EndIf}
    Sleep 250
  ${Next}
!macroend

; Room on the disk of ${Folder}: everything is unpacked in the temporary folder, then written in that of the programs. With less
; than twice their size, and a little more, nothing is touched.
!macro KHAIRAN_NEEDS_ROOM Folder
  ; Asked for the folder itself: another disk may be mounted in one.
  StrCpy $0 "${Folder}"
  System::Call 'kernel32::GetDiskFreeSpaceExW(w r0, *l .r1, p 0, p 0) i .r2'
  ; Windows does not always know: the install then goes on.
  ${If} $2 <> 0
    ; In megabytes: Tauri gives the size of the programs in kilobytes.
    System::Int64Op $1 / 1048576
    Pop $1
    IntOp $2 ${ESTIMATEDSIZE} / 512
    IntOp $2 $2 + 50
    ${If} $1 < $2
      ; "C:", or the folder where the other disk is.
      System::Call 'kernel32::GetVolumePathNameW(w r0, w .r3, i ${NSIS_MAX_STRLEN})'
      ${If} $3 != ""
        StrCpy $0 $3 -1
      ${EndIf}
      MessageBox MB_OK|MB_ICONSTOP "$(khairanNoRoom)" /SD IDOK
      ; install.ps1 reads it.
      SetErrorLevel 3
      ; The window has room for a few words only: the message stays in its details.
      SetDetailsPrint listonly
      DetailPrint "$(khairanNoRoom)"
      SetDetailsPrint both
      Abort "$(khairanUnchanged)"
    ${EndIf}
  ${EndIf}
!macroend

; A file of a few bytes, the last that the installer holds: see KHAIRAN_UNPACK.
!tempfile KHAIRAN_LAST
!appendfile "${KHAIRAN_LAST}" "Khairan"

; Unpacks everything while the old programs are still there. NSIS unpacks as it goes, up to the file it is asked for: the last one
; (NSIS_HOOK_POSTINSTALL) makes it unpack all the others, and its window says how far it is. Called, and not jumped to: the bar of the
; window would go to its end, then come back. The install stops at the first byte that the disk refuses, as it may when it was
; just emptied, whatever Windows says of its room. Nothing was touched yet, nor when the install is cut short during these
; seconds, nearly all that it takes. What comes next only copies.
; WriteUninstaller, whose data comes last too, would not do: it goes on after a first failure, with what is no longer right.
!macro KHAIRAN_UNPACK
  InitPluginsDir
  SetDetailsPrint none
  SetOutPath $PLUGINSDIR
  SetDetailsPrint both
  Call :khairanUnpacks
  SetDetailsPrint none
  SetOutPath $INSTDIR
  SetDetailsPrint both
!macroend

; A file that Windows does not let the installer write, because of an antivirus for example, stops the install, and the old
; version stays. Without this, a silent install goes on as if it had written it, then deletes the old program: Khairan would have
; neither. The window offers to try again or to stop, and no longer to ignore it.
AllowSkipFiles off

; An app that still runs has more rights than the installer, and a file that is still there is held by something that
; lets nobody move it. Nothing else is touched then: the template's check, next, says so and stops, and the old version
; stays whole.
!macro NSIS_HOOK_PREINSTALL
  ${If} $INSTDIR == "$LOCALAPPDATA\${PRODUCTNAME}"
  ${OrIf} $INSTDIR == "$LOCALAPPDATA\${PRODUCTNAME}\"
    StrCpy $INSTDIR "$LOCALAPPDATA\Programs\${PRODUCTNAME}"
    SetOutPath $INSTDIR
  ${EndIf}
  !insertmacro KHAIRAN_NEEDS_ROOM "$TEMP"
  !insertmacro KHAIRAN_NEEDS_ROOM "$INSTDIR"
  !insertmacro KHAIRAN_UNPACK

  ${If} $KhairanUpdates = 1
    StrCpy $PassiveMode 0
  ${EndIf}
  ${If} ${Silent}
    ; MUI_LANGDLL_SAVELANGUAGE, by hand: it writes nothing once the uninstaller's pages are declared.
    WriteRegStr "${MUI_LANGDLL_REGISTRY_ROOT}" "${MUI_LANGDLL_REGISTRY_KEY}" "${MUI_LANGDLL_REGISTRY_VALUENAME}" $LANGUAGE
    ReadRegStr $0 SHCTX "${UNINSTKEY}" "UninstallString"
    ${If} $0 != ""
    ${AndIf} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
      StrCpy $UpdateMode 1
    ${EndIf}
  ${EndIf}

  !insertmacro KHAIRAN_CLOSE_APP
  ${If} $KhairanRuns = 0
    Delete "$INSTDIR\khairan*.exe.*.old"
    StrCpy $KhairanAside 1
    ${While} ${FileExists} "$INSTDIR\khairan*.exe.$KhairanAside.old"
      IntOp $KhairanAside $KhairanAside + 1
    ${EndWhile}
    !insertmacro KHAIRAN_PUT_ASIDE "khairan-app.exe"
    ${IfNot} ${FileExists} "$INSTDIR\khairan-app.exe"
      !insertmacro KHAIRAN_PUT_ASIDE "khairan.exe"
      !insertmacro KHAIRAN_PUT_ASIDE "khairan-audio.exe"
      !insertmacro KHAIRAN_PUT_ASIDE "khairan-llm.exe"
    ${EndIf}
  ${EndIf}
  ClearErrors
!macroend

; The class of notify.rs.
!define KHAIRAN_CLICKED "{0DC7FD01-924D-48F1-96BD-6AFA05836F2B}"

; Who publishes Khairan, as Windows shows it among the installed apps. The template writes the name that a .deb needs, with a
; mail address (`publisher` in tauri.conf.json), which also names its registry keys: that one stays as it is.
!macro NSIS_HOOK_POSTINSTALL
  Goto khairanInstalled
  ; Called by KHAIRAN_UNPACK, from here since every other file comes before this one.
  khairanUnpacks:
  File "/oname=${PRODUCTNAME}" "${KHAIRAN_LAST}"
  !delfile "${KHAIRAN_LAST}"
  Return
  khairanInstalled:
  ; The new version is whole: only a program that something still runs stays aside.
  Delete "$INSTDIR\khairan*.exe.*.old"
  ClearErrors
  WriteRegStr SHCTX "${UNINSTKEY}" "Publisher" "Nakile Solutions"
  ; The name that Khairan's notifications are shown under, and what Windows calls for a click on one (notify.rs), after starting
  ; Khairan when it has quit. While only the shortcut has the name, Windows tells the app of a click on a notification that
  ; is on the screen, and of none once it is in the notification centre. Written here, it needs its own picture: Windows
  ; no longer takes the shortcut's.
  WriteRegStr SHCTX "Software\Classes\CLSID\${KHAIRAN_CLICKED}\LocalServer32" "" '"$INSTDIR\khairan-app.exe"'
  WriteRegStr SHCTX "Software\Classes\AppUserModelId\${BUNDLEID}" "DisplayName" "${PRODUCTNAME}"
  WriteRegStr SHCTX "Software\Classes\AppUserModelId\${BUNDLEID}" "IconUri" "$INSTDIR\khairan.png"
  WriteRegStr SHCTX "Software\Classes\AppUserModelId\${BUNDLEID}" "CustomActivator" "${KHAIRAN_CLICKED}"
  ; With /R, the template opens it.
  ${GetParameters} $0
  ${GetOptions} $0 "/R" $1
  ${If} ${Errors}
    !insertmacro KHAIRAN_OPEN_AGAIN
  ${EndIf}
  ClearErrors
!macroend

; Takes Khairan out of the AI agents it was added to (`khairan skill uninstall`), while its own command is still there to do it:
; each of their sessions would go on looking for a program that is gone. Not for an update. An agent that does not answer is
; given up after 30 seconds, each time it is asked something (`agents/skill.rs`): ten times at most, all agents together. The
; limit here is above that, so that one that hangs does not keep the others from their turn.
!macro KHAIRAN_LEAVE_AGENTS
  ${If} $UpdateMode <> 1
  ${AndIf} ${FileExists} "$INSTDIR\khairan.exe"
    DetailPrint "$(khairanLeavesAgents)"
    nsExec::Exec /TIMEOUT=330000 '"$INSTDIR\khairan.exe" skill uninstall'
    Pop $0
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro KHAIRAN_CLOSE_APP
  ${If} $KhairanRuns = 0
    !insertmacro KHAIRAN_LEAVE_AGENTS
    !insertmacro KHAIRAN_REMOVE "khairan-app.exe"
    ${IfNot} ${FileExists} "$INSTDIR\khairan-app.exe"
      !insertmacro KHAIRAN_REMOVE "khairan.exe"
      !insertmacro KHAIRAN_REMOVE "khairan-audio.exe"
      !insertmacro KHAIRAN_REMOVE "khairan-llm.exe"
      ; What an update put aside, which may still run.
      FindFirst $2 $3 "$INSTDIR\khairan*.exe.*.old"
      ${While} $3 != ""
        !insertmacro KHAIRAN_REMOVE "$3"
        FindNext $2 $3
      ${EndWhile}
      FindClose $2
    ${EndIf}
  ${EndIf}
  ClearErrors
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    DeleteRegKey SHCTX "Software\Classes\AppUserModelId\${BUNDLEID}"
    DeleteRegKey SHCTX "Software\Classes\CLSID\${KHAIRAN_CLICKED}"
  ${EndIf}
!macroend
