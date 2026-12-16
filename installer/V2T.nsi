Unicode true
RequestExecutionLevel user
SetCompressor /SOLID lzma
SetCompressorDictSize 64

!include "MUI2.nsh"
!include "LogicLib.nsh"

!define APP_NAME "V2T"
!define APP_VERSION "0.2.0"
!define APP_PUBLISHER "V2T"
!define APP_EXE "v2t.exe"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\V2T"

Name "${APP_NAME}"
OutFile "..\dist\V2T-Setup-${APP_VERSION}.exe"
InstallDir "$LOCALAPPDATA\Programs\V2T"
InstallDirRegKey HKCU "Software\V2T" "InstallDir"
BrandingText "V2T ${APP_VERSION}"
ShowInstDetails show
ShowUninstDetails show

VIProductVersion "0.2.0.0"
VIAddVersionKey /LANG=1049 "ProductName" "V2T"
VIAddVersionKey /LANG=1049 "FileDescription" "Установщик V2T — офлайн-расшифровка видео в текст"
VIAddVersionKey /LANG=1049 "FileVersion" "${APP_VERSION}"
VIAddVersionKey /LANG=1049 "ProductVersion" "${APP_VERSION}"
VIAddVersionKey /LANG=1049 "CompanyName" "${APP_PUBLISHER}"
VIAddVersionKey /LANG=1049 "LegalCopyright" "V2T"

!define MUI_ABORTWARNING
!define MUI_ICON "..\assets\v2t.ico"
!define MUI_UNICON "..\assets\v2t.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\v2t.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Запустить V2T"
!define MUI_WELCOMEPAGE_TITLE "Установка V2T"
!define MUI_WELCOMEPAGE_TEXT "V2T — локальная расшифровка видео и аудио в текст и субтитры.$\r$\n$\r$\nУстановщик содержит все необходимые компоненты: приложение, библиотеки CUDA/ONNX Runtime, ffmpeg и модели GigaAM-v4 и Whisper small.$\r$\n$\r$\nУстановка выполняется в папку пользователя и не требует прав администратора."

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "Russian"
!insertmacro MUI_LANGUAGE "English"

Section "V2T (обязательно)" SecMain
    SectionIn RO
    SetShellVarContext current
    SetOutPath "$INSTDIR"
    SetOverwrite on

    File "..\v2t.exe"
    File "..\cublas64_13.dll"
    File "..\cublasLt64_13.dll"
    File "..\cudart64_13.dll"
    File "..\DirectML.dll"
    File "redist\msvcp140.dll"
    File "redist\msvcp140_1.dll"
    File "redist\vcruntime140.dll"
    File "redist\vcruntime140_1.dll"
    File "..\README.md"
    File "..\THIRD_PARTY_NOTICES.txt"

    SetOutPath "$INSTDIR\bin"
    File "..\bin\ffmpeg.exe"

    SetOutPath "$INSTDIR\models\gigaam-v4\ctc-e2e"
    File "..\models\gigaam-v4\ctc-e2e\model.int8.onnx"
    File "..\models\gigaam-v4\ctc-e2e\preprocessor.onnx"
    File "..\models\gigaam-v4\ctc-e2e\tokens.txt"

    SetOutPath "$INSTDIR\models\gigaam-v4"
    File "..\models\gigaam-v4\LICENSE"

    SetOutPath "$INSTDIR\models"
    File "..\models\ggml-silero-v5.1.2.bin"

    SetOutPath "$INSTDIR"
    IfFileExists "$INSTDIR\config.json" config_exists
        File "..\config.json"
config_exists:

    CreateDirectory "$INSTDIR\logs"
    CreateDirectory "$INSTDIR\output"

    CreateShortCut "$SMPROGRAMS\V2T.lnk" "$INSTDIR\v2t.exe"
    CreateShortCut "$DESKTOP\V2T.lnk" "$INSTDIR\v2t.exe"

    WriteUninstaller "$INSTDIR\uninstall.exe"

    WriteRegStr HKCU "Software\V2T" "InstallDir" "$INSTDIR"
    WriteRegStr HKCU "Software\V2T" "Version" "${APP_VERSION}"

    WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${APP_NAME}"
    WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${APP_VERSION}"
    WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "${APP_PUBLISHER}"
    WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\v2t.exe"
    WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
    WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
    WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
SectionEnd

Section "Whisper small-q5_1 (181 МБ)" SecWhisperSmall
    SetOutPath "$INSTDIR\models"
    File "..\models\ggml-small-q5_1.bin"
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
    !insertmacro MUI_DESCRIPTION_TEXT ${SecMain} "Основные файлы V2T, библиотеки CUDA/ONNX Runtime, ffmpeg, модель GigaAM-v4 (RU/EN) и VAD."
    !insertmacro MUI_DESCRIPTION_TEXT ${SecWhisperSmall} "Модель Whisper small-q5_1 для офлайн-транскрибации на GPU. Другие модели можно скачать в приложении."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
    SetShellVarContext current
    Delete "$DESKTOP\V2T.lnk"
    Delete "$SMPROGRAMS\V2T.lnk"
    DeleteRegKey HKCU "${UNINST_KEY}"
    DeleteRegKey HKCU "Software\V2T"
    RMDir /r "$INSTDIR"
SectionEnd
