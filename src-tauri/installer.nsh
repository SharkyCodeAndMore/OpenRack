; The uninstaller only knows the folders named after the identifier. OpenRack's have the name of the product.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    SetShellVarContext current
    RmDir /r "$APPDATA\${PRODUCTNAME}"
    RmDir /r "$LOCALAPPDATA\${PRODUCTNAME}\EBWebView"
    RmDir /r "$LOCALAPPDATA\${PRODUCTNAME}\art"
    RmDir /r "$LOCALAPPDATA\${PRODUCTNAME}\icons"
    RmDir "$LOCALAPPDATA\${PRODUCTNAME}"
  ${EndIf}
!macroend
