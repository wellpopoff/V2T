Unicode true
RequestExecutionLevel user
SetCompressor /SOLID lzma
SetCompressorDictSize 64

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"
!include "FileFunc.nsh"

!define APP_NAME "V2T"
!define APP_VERSION "0.3.2"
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

VIProductVersion "0.3.2.0"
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
!define MUI_FINISHPAGE_LINK "Сайт проекта: wellpopoff.github.io/V2T"
!define MUI_FINISHPAGE_LINK_LOCATION "https://wellpopoff.github.io/V2T/"
!define MUI_WELCOMEPAGE_TITLE "Установка V2T"
!define MUI_WELCOMEPAGE_TEXT "V2T — локальная расшифровка видео и аудио в текст и субтитры.$\r$\n$\r$\nУстановщик ставит приложение, библиотеки CUDA/ONNX Runtime, ffmpeg, VAD Silero и базовую модель GigaAM-v4 CTC.$\r$\n$\r$\nНа странице «Выбор компонентов» можно отметить дополнительные модели GigaAM и Whisper — они будут скачаны с HuggingFace во время установки с прогрессом и докачкой. Уже скачанные модели при обновлении не загружаются повторно.$\r$\n$\r$\nУстановка выполняется в папку пользователя и не требует прав администратора."

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "Russian"
!insertmacro MUI_LANGUAGE "English"

Var /GLOBAL ModelList
Var /GLOBAL DlId
Var /GLOBAL DlRc

Function .onInit
    StrCpy $ModelList ""
    ${IfNot} ${RunningX64}
        MessageBox MB_OK|MB_ICONSTOP "V2T требует 64-битную версию Windows (x64)."
        Abort
    ${EndIf}
    ; Тихая установка: /S /MODELS=id1,id2 /D=C:\V2T
    ClearErrors
    ${GetParameters} $R0
    ${GetOptions} $R0 "/MODELS=" $R1
    ${IfNot} ${Errors}
        StrCpy $ModelList ",$R1"
    ${EndIf}
FunctionEnd

!macro ModelSection SECID TITLE ID SIZE_KB
    Section /o "${TITLE}" ${SECID}
        AddSize ${SIZE_KB}
        StrCpy $ModelList "$ModelList,${ID}"
    SectionEnd
!macroend

Section "V2T — обязательные компоненты (GigaAM-v4 CTC)" SecMain
    SectionIn RO
    AddSize 1180000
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
    File "..\LICENSE"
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

; Необязательные модели: скачиваются с HuggingFace во время установки.
; По умолчанию не отмечены — установщик остаётся компактным.
!insertmacro ModelSection SecGigaRntt "GigaAM-v4 RNN-T (RU/EN) — 244 МБ" "gigaam-v4-rnnt" 250000
!insertmacro ModelSection SecGigaMulti "GigaAM Multilingual-v2 (21 язык) — 774 МБ" "gigaam-multilingual-v2" 792000
!insertmacro ModelSection SecWhisperSmallQ5 "Whisper small-q5_1 — 181 МБ" "small-q5_1" 186000
!insertmacro ModelSection SecWhisperTiny "Whisper tiny — 74 МБ" "tiny" 76000
!insertmacro ModelSection SecWhisperBase "Whisper base — 141 МБ" "base" 145000
!insertmacro ModelSection SecWhisperSmall "Whisper small — 465 МБ" "small" 477000
!insertmacro ModelSection SecWhisperMedium "Whisper medium — 1,4 ГБ" "medium" 1499000
!insertmacro ModelSection SecWhisperTurboQ5 "Whisper large-v3-turbo q5_0 — 547 МБ" "large-v3-turbo-q5_0" 561000
!insertmacro ModelSection SecWhisperTurboQ8 "Whisper large-v3-turbo q8_0 — 834 МБ" "large-v3-turbo-q8_0" 854000
!insertmacro ModelSection SecWhisperTurbo "Whisper large-v3-turbo — 1,5 ГБ" "large-v3-turbo" 1587000
!insertmacro ModelSection SecWhisperLargeQ5 "Whisper large-v3 q5_0 — 1,0 ГБ" "large-v3-q5_0" 1057000
!insertmacro ModelSection SecWhisperLarge "Whisper large-v3 — 2,9 ГБ" "large-v3" 3024000

Section "-DownloadModels"
    Call DownloadSelectedModels
SectionEnd

Function DownloadSelectedModels
    StrCpy $R9 $ModelList
    ${Do}
        ; Пропускаем запятые-разделители
        ${Do}
            StrCpy $R8 $R9 1
            ${If} $R8 == ","
                StrCpy $R9 $R9 "" 1
            ${Else}
                ${ExitDo}
            ${EndIf}
        ${Loop}
        StrCpy $R8 $R9 1
        ${If} $R8 == ""
            ${ExitDo}
        ${EndIf}
        ; Длина очередного ID до запятой или конца строки
        StrCpy $R7 0
        ${Do}
            StrCpy $R8 $R9 1 $R7
            ${If} $R8 == ""
            ${OrIf} $R8 == ","
                ${ExitDo}
            ${EndIf}
            IntOp $R7 $R7 + 1
        ${Loop}
        StrCpy $DlId $R9 $R7
        StrCpy $R9 $R9 "" $R7
        Call DownloadOneModel
    ${Loop}
FunctionEnd

Function DownloadOneModel
    ${Do}
        DetailPrint "Загрузка модели $DlId с HuggingFace (с докачкой)…"
        nsExec::ExecToLog '"$INSTDIR\v2t.exe" --download-model $DlId --verbose'
        Pop $DlRc
        ${If} $DlRc == 0
            ${ExitDo}
        ${EndIf}
        MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Не удалось скачать модель $DlId (код $DlRc).$\r$\nПроверьте подключение к интернету или VPN.$\r$\n$\r$\n«Повторить» — продолжить загрузку с места обрыва, «Отмена» — прервать установку." IDRETRY retry
        Abort "Установка прервана: модель $DlId не скачана."
        retry:
    ${Loop}
FunctionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
    !insertmacro MUI_DESCRIPTION_TEXT ${SecMain} "Приложение V2T, библиотеки CUDA/ONNX Runtime, ffmpeg, VAD Silero и базовая модель GigaAM-v4 CTC (RU/EN)."
    !insertmacro MUI_DESCRIPTION_TEXT ${SecGigaRntt} "GigaAM-v4 RNN-T (RU/EN) — лучшее качество и пунктуация. Будет скачана с HuggingFace при установке (~244 МБ)."
    !insertmacro MUI_DESCRIPTION_TEXT ${SecGigaMulti} "GigaAM Multilingual-v2 RNN-T — 21 язык (RU, EN, KZ, UZ и др.). Будет скачана при установке (~774 МБ)."
    !insertmacro MUI_DESCRIPTION_TEXT ${SecWhisperSmallQ5} "Whisper small-q5_1 — компактная и быстрая модель для GPU/CPU (~181 МБ). Скачивается при установке."
    !insertmacro MUI_DESCRIPTION_TEXT ${SecWhisperTiny} "Whisper tiny — очень быстрый черновик (~74 МБ). Скачивается при установке."
    !insertmacro MUI_DESCRIPTION_TEXT ${SecWhisperBase} "Whisper base — быстрый черновик (~141 МБ). Скачивается при установке."
    !insertmacro MUI_DESCRIPTION_TEXT ${SecWhisperSmall} "Whisper small — быстрая модель (~465 МБ). Скачивается при установке."
    !insertmacro MUI_DESCRIPTION_TEXT ${SecWhisperMedium} "Whisper medium — хорошее качество (~1,4 ГБ). Скачивается при установке."
    !insertmacro MUI_DESCRIPTION_TEXT ${SecWhisperTurboQ5} "Whisper large-v3-turbo q5_0 — быстрый квантованный turbo (~547 МБ). Скачивается при установке."
    !insertmacro MUI_DESCRIPTION_TEXT ${SecWhisperTurboQ8} "Whisper large-v3-turbo q8_0 — turbo с почти исходным качеством (~834 МБ). Скачивается при установке."
    !insertmacro MUI_DESCRIPTION_TEXT ${SecWhisperTurbo} "Whisper large-v3-turbo — быстро и точно (~1,5 ГБ). Скачивается при установке."
    !insertmacro MUI_DESCRIPTION_TEXT ${SecWhisperLargeQ5} "Whisper large-v3 q5_0 — квантованный large (~1,0 ГБ). Скачивается при установке."
    !insertmacro MUI_DESCRIPTION_TEXT ${SecWhisperLarge} "Whisper large-v3 — максимальное качество (~2,9 ГБ). Скачивается при установке."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
    SetShellVarContext current
    Delete "$DESKTOP\V2T.lnk"
    Delete "$SMPROGRAMS\V2T.lnk"
    DeleteRegKey HKCU "${UNINST_KEY}"
    DeleteRegKey HKCU "Software\V2T"
    RMDir /r "$INSTDIR"
SectionEnd
