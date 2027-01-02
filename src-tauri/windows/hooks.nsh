!macro CLIPLEAF_REMOVE_LEGACY_INSTALL KEY RUN_NAME
  ReadRegStr $R8 SHCTX "${KEY}" ""
  ${If} $R8 != ""
  ${AndIf} ${FileExists} "$R8\uninstall.exe"
    ReadRegStr $R7 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${RUN_NAME}"
    ${If} $R7 != ""
      StrCpy $R9 "1"
    ${EndIf}
    ClearErrors
    ExecWait '"$R8\uninstall.exe" /S _?=$R8' $R6
    ${If} ${Errors}
    ${OrIf} $R6 != 0
      ${If} $LANGUAGE == 2052
        MessageBox MB_ICONSTOP|MB_OK "无法卸载 $R8 中的旧版本（退出码：$R6）。请退出 ClipLeaf 或 ClipMan 后重新运行安装程序。" /SD IDOK
        Abort "无法卸载 $R8 中的旧版本。"
      ${Else}
        MessageBox MB_ICONSTOP|MB_OK "Could not uninstall the previous version in $R8 (exit code: $R6). Close ClipLeaf or ClipMan and run Setup again." /SD IDOK
        Abort "Could not uninstall the previous version in $R8."
      ${EndIf}
    ${EndIf}
    Delete "$R8\uninstall.exe"
    RMDir "$R8"
  ${EndIf}
  DeleteRegKey SHCTX "${KEY}"
!macroend

!macro NSIS_HOOK_PREINSTALL
  StrCpy $R9 ""
  !insertmacro CLIPLEAF_REMOVE_LEGACY_INSTALL "Software\clipman\ClipMan" "ClipMan"
  !insertmacro CLIPLEAF_REMOVE_LEGACY_INSTALL "Software\clipman\ClipLeaf" "ClipLeaf"
  DeleteRegKey /ifempty SHCTX "Software\clipman"
  SetOutPath $INSTDIR
  ${If} $R9 != ""
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${PRODUCTNAME}" '"$INSTDIR\${MAINBINARYNAME}.exe" --minimized'
  ${EndIf}
!macroend
