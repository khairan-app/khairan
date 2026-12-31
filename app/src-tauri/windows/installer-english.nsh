; The texts of the installer's own pages, and of the uninstaller's, in English (tauri.windows.conf.json, customLanguageFiles).
; They take the place of all of Tauri's: this file and installer-french.nsh hold the same ones, with every one that Tauri needs
; (app/ui/src/lib/__tests__/installer-texts.test.ts).

; What the uninstaller's window says first, above the folder of the programs: it has room for three lines.
LangString khairanUninstall ${LANG_ENGLISH} "${PRODUCTNAME} will be uninstalled. Your meetings, notes and settings stay on this computer. To erase them too, delete this folder afterwards: $LOCALAPPDATA\${PRODUCTNAME}"
; Beside that folder. NSIS has a text of its own there, whose French is cut by the narrow place it is given.
LangString khairanInstalledIn ${LANG_ENGLISH} "Installed in:"
; Its box: Tauri erases the WebView's own folder, never the data folder.
LangString deleteAppData ${LANG_ENGLISH} "Also erase the display preferences"
LangString khairanLeavesAgents ${LANG_ENGLISH} "Taking ${PRODUCTNAME} out of your AI agents..."
LangString khairanNoRoom ${LANG_ENGLISH} "${PRODUCTNAME} needs $2 MB of free space on the disk $0, which has only $1 MB left. Nothing was changed. Free some space, then run the installer again."
LangString khairanUnchanged ${LANG_ENGLISH} "Nothing was changed."

LangString addOrReinstall ${LANG_ENGLISH} "Add/Reinstall components"
LangString alreadyInstalled ${LANG_ENGLISH} "Already Installed"
LangString alreadyInstalledLong ${LANG_ENGLISH} "${PRODUCTNAME} ${VERSION} is already installed. Select the operation you want to perform and click Next to continue."
LangString appRunning ${LANG_ENGLISH} "{{product_name}} is running! Please close it first then try again."
LangString appRunningOkKill ${LANG_ENGLISH} "{{product_name}} is running!$\nClick OK to close it."
LangString chooseHowToInstall ${LANG_ENGLISH} "Choose how you want to install ${PRODUCTNAME}."
LangString chooseMaintenanceOption ${LANG_ENGLISH} "Choose the maintenance option to perform."
LangString createDesktop ${LANG_ENGLISH} "Create desktop shortcut"
LangString dontUninstall ${LANG_ENGLISH} "Do not uninstall"
LangString dontUninstallDowngrade ${LANG_ENGLISH} "Do not uninstall (Downgrading without uninstall is disabled for this installer)"
LangString failedToKillApp ${LANG_ENGLISH} "{{product_name}} could not be closed. Please close it first then try again."
LangString installingWebview2 ${LANG_ENGLISH} "Installing WebView2..."
LangString newerVersionInstalled ${LANG_ENGLISH} "A newer version of ${PRODUCTNAME} is already installed! It is not recommended that you install an older version. If you really want to install this older version, it's better to uninstall the current version first. Select the operation you want to perform and click Next to continue."
LangString noPermissionToCloseApp ${LANG_ENGLISH} "Insufficient permissions to close {{product_name}}, please close it and try again."
LangString older ${LANG_ENGLISH} "older"
LangString olderOrUnknownVersionInstalled ${LANG_ENGLISH} "An $ExistingVersionKind version of ${PRODUCTNAME} is installed on your system. It's recommended that you uninstall the current version before installing. Select the operation you want to perform and click Next to continue."
LangString silentDowngrades ${LANG_ENGLISH} "Downgrades are disabled for this installer, can't proceed with the silent installer, please use the graphical interface installer instead.$\n"
LangString unableToUninstall ${LANG_ENGLISH} "Unable to uninstall!"
LangString uninstallApp ${LANG_ENGLISH} "Uninstall ${PRODUCTNAME}"
LangString uninstallBeforeInstalling ${LANG_ENGLISH} "Uninstall before installing"
LangString unknown ${LANG_ENGLISH} "unknown"
LangString webview2AbortError ${LANG_ENGLISH} "Failed to install WebView2! The app can't run without it. Try restarting the installer."
LangString webview2DownloadError ${LANG_ENGLISH} "Error: Downloading WebView2 Failed - $Webview2DownloadResult"
LangString webview2DownloadSuccess ${LANG_ENGLISH} "WebView2 bootstrapper downloaded successfully"
LangString webview2Downloading ${LANG_ENGLISH} "Downloading WebView2 bootstrapper..."
LangString webview2InstallError ${LANG_ENGLISH} "Error: Installing WebView2 failed with exit code $Webview2InstallExitCode"
LangString webview2InstallSuccess ${LANG_ENGLISH} "WebView2 installed successfully"
