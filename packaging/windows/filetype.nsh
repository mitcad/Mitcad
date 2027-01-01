; SPDX-License-Identifier: MIT
; The .mitcad file type, and MitCad under Open with for the files it
; imports, for the NSIS installer (cmake/Packaging.cmake). The
; commands live in a file of their own: CPack mangles double quotes in its
; CPACK_NSIS_EXTRA_*_COMMANDS variables.
;
; In the scope of the installation: SHCTX is HKCU\Software\Classes for an
; installation just for the current user and HKLM\Software\Classes for one
; for all users, as the installer and the uninstaller set the shell context
; (packaging/windows/NSIS.template.in). A registration of the current user
; takes precedence over the one for all users, so a per-user installation
; opens .mitcad files for its user even when another one is installed for
; all users.

!macro MitcadFileTypeRegister
  WriteRegStr SHCTX "Software\Classes\.mitcad" "" "Mitcad.Project"
  WriteRegStr SHCTX "Software\Classes\Mitcad.Project" "" "MitCad design"
  WriteRegStr SHCTX "Software\Classes\Mitcad.Project\shell\open\command" "" \
    '"$INSTDIR\bin\mitcad.exe" --open "%1"'
  ; The files MitCad imports under Open with (below).
  WriteRegStr SHCTX "Software\Classes\Mitcad.Import" "" "Model for MitCad"
  WriteRegStr SHCTX "Software\Classes\Mitcad.Import\shell\open\command" "" \
    '"$INSTDIR\bin\mitcad.exe" --open "%1"'
  !insertmacro MitcadImportExtensions MitcadOpenWithRegister
  ; Explorer's thumbnails and previews of designs (below).
  !insertmacro MitcadThumbnailsRegister
  ; MitCad links (below).
  !insertmacro MitcadLinkSchemeRegister
  ; The crash module (below).
  !insertmacro MitcadCrashModuleRegister
  ; Tell the shell that file associations changed.
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend

!macro MitcadFileTypeUnregister
  !insertmacro MitcadThumbnailsUnregister
  !insertmacro MitcadThumbnailsMoveAside
  !insertmacro MitcadLinkSchemeUnregister
  !insertmacro MitcadCrashModuleUnregister
  !insertmacro MitcadImportExtensions MitcadOpenWithUnregister
  DeleteRegKey SHCTX "Software\Classes\Mitcad.Import"
  DeleteRegKey SHCTX "Software\Classes\.mitcad"
  DeleteRegKey SHCTX "Software\Classes\Mitcad.Project"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend

; The files MitCad imports (mitcad#2527): offered under Explorer's Open
; with, not made theirs. Each extension's OpenWithProgids names the ProgID
; Mitcad.Import, which opens the file as Mitcad.Project's command does
; (app/main.cpp: --open imports a file of another format). The extension's
; own default and the other programs' entries stay as they are: the
; uninstaller removes only its value, and leaves the OpenWithProgids key,
; which other programs may share. The list is every extension of
; app/files/FileFormats.cpp but .mitcad (app.unit desktop_entry_types).
; tools/installer-windows-test.ps1 reads the list below, one
; "!insertmacro ${OPERATION} <extension>" line each, and checks every
; value after the install and the uninstall (mitcad#2555).
!macro MitcadOpenWithRegister EXT
  WriteRegStr SHCTX "Software\Classes\.${EXT}\OpenWithProgids" "Mitcad.Import" ""
!macroend

!macro MitcadOpenWithUnregister EXT
  DeleteRegValue SHCTX "Software\Classes\.${EXT}\OpenWithProgids" "Mitcad.Import"
!macroend

!macro MitcadImportExtensions OPERATION
  !insertmacro ${OPERATION} f3d
  !insertmacro ${OPERATION} f3z
  !insertmacro ${OPERATION} fcstd
  !insertmacro ${OPERATION} step
  !insertmacro ${OPERATION} stp
  !insertmacro ${OPERATION} iges
  !insertmacro ${OPERATION} igs
  !insertmacro ${OPERATION} brep
  !insertmacro ${OPERATION} brp
  !insertmacro ${OPERATION} serp
  !insertmacro ${OPERATION} stl
  !insertmacro ${OPERATION} obj
  !insertmacro ${OPERATION} 3mf
  !insertmacro ${OPERATION} dxf
  !insertmacro ${OPERATION} svg
  !insertmacro ${OPERATION} ipt
  !insertmacro ${OPERATION} iam
  !insertmacro ${OPERATION} ifc
  !insertmacro ${OPERATION} ifczip
  !insertmacro ${OPERATION} rvt
  !insertmacro ${OPERATION} rfa
  !insertmacro ${OPERATION} rte
  !insertmacro ${OPERATION} rft
  !insertmacro ${OPERATION} sc
  !insertmacro ${OPERATION} solidcraft
  !insertmacro ${OPERATION} solvecraft
  !insertmacro ${OPERATION} dwg
  !insertmacro ${OPERATION} 3dm
  !insertmacro ${OPERATION} glb
  !insertmacro ${OPERATION} gltf
  !insertmacro ${OPERATION} kicad_pcb
  !insertmacro ${OPERATION} sldprt
  !insertmacro ${OPERATION} sldasm
  !insertmacro ${OPERATION} x_t
  !insertmacro ${OPERATION} x_b
  !insertmacro ${OPERATION} par
  !insertmacro ${OPERATION} psm
  !insertmacro ${OPERATION} asm
!macroend

; Explorer's thumbnails (mitcad#1695) and previews (mitcad#7908) of designs:
; the thumbnail handler and the preview handler of
; bin\mitcad-thumbnails.dll (app/thumbnails), an in-process COM server,
; registered for .mitcad in the scope of the installation. Their CLSIDs are
; the ones of app/thumbnails/ThumbnailHandler.hpp (the installer test runs
; app/tests/thumbnail_handler_windows.cpp --registered, which checks that they
; agree); the ShellEx keys are the interface ids of IThumbnailProvider and
; IPreviewHandler. The preview handler's AppID is Windows' own process for
; 64-bit preview handlers (prevhost.exe), and Windows' list of preview
; handlers names it. The installer is 32-bit and Software\Classes\CLSID is
; redirected for 32-bit programs, so the keys are written in the 64-bit
; view, where Explorer reads them.
!define MITCAD_THUMBNAIL_CLSID "{3A94966B-4167-4E3A-81FA-E3F4B2233496}"
!define MITCAD_THUMBNAIL_PROVIDER "{e357fccd-a995-4576-b01f-234630154e96}"
!define MITCAD_THUMBNAIL_DLL "mitcad-thumbnails.dll"
!define MITCAD_PREVIEW_CLSID "{86218075-7A76-49A0-B144-599C10A0793E}"
!define MITCAD_PREVIEW_HANDLER "{8895b1c6-b41f-4c1c-a562-0d564250836f}"
!define MITCAD_PREVIEW_HOST "{6d2b5079-2f0f-48dd-ab7f-97cec514d30b}"
!define MITCAD_PREVIEW_LIST "Software\Microsoft\Windows\CurrentVersion\PreviewHandlers"

!macro MitcadThumbnailsRegister
  SetRegView 64
  WriteRegStr SHCTX "Software\Classes\CLSID\${MITCAD_THUMBNAIL_CLSID}" "" "MitCad design thumbnails"
  WriteRegStr SHCTX "Software\Classes\CLSID\${MITCAD_THUMBNAIL_CLSID}\InprocServer32" "" \
    "$INSTDIR\bin\${MITCAD_THUMBNAIL_DLL}"
  WriteRegStr SHCTX "Software\Classes\CLSID\${MITCAD_THUMBNAIL_CLSID}\InprocServer32" "ThreadingModel" "Apartment"
  WriteRegStr SHCTX "Software\Classes\.mitcad\ShellEx\${MITCAD_THUMBNAIL_PROVIDER}" "" "${MITCAD_THUMBNAIL_CLSID}"
  WriteRegStr SHCTX "Software\Classes\CLSID\${MITCAD_PREVIEW_CLSID}" "" "MitCad design preview"
  WriteRegStr SHCTX "Software\Classes\CLSID\${MITCAD_PREVIEW_CLSID}" "AppID" "${MITCAD_PREVIEW_HOST}"
  WriteRegStr SHCTX "Software\Classes\CLSID\${MITCAD_PREVIEW_CLSID}\InprocServer32" "" \
    "$INSTDIR\bin\${MITCAD_THUMBNAIL_DLL}"
  WriteRegStr SHCTX "Software\Classes\CLSID\${MITCAD_PREVIEW_CLSID}\InprocServer32" "ThreadingModel" "Apartment"
  WriteRegStr SHCTX "Software\Classes\.mitcad\ShellEx\${MITCAD_PREVIEW_HANDLER}" "" "${MITCAD_PREVIEW_CLSID}"
  WriteRegStr SHCTX "${MITCAD_PREVIEW_LIST}" "${MITCAD_PREVIEW_CLSID}" "MitCad design preview"
  SetRegView default
!macroend

!macro MitcadThumbnailsUnregister
  SetRegView 64
  DeleteRegKey SHCTX "Software\Classes\.mitcad\ShellEx\${MITCAD_THUMBNAIL_PROVIDER}"
  DeleteRegKey SHCTX "Software\Classes\.mitcad\ShellEx\${MITCAD_PREVIEW_HANDLER}"
  DeleteRegKey /ifempty SHCTX "Software\Classes\.mitcad\ShellEx"
  DeleteRegKey SHCTX "Software\Classes\CLSID\${MITCAD_THUMBNAIL_CLSID}"
  DeleteRegKey SHCTX "Software\Classes\CLSID\${MITCAD_PREVIEW_CLSID}"
  DeleteRegValue SHCTX "${MITCAD_PREVIEW_LIST}" "${MITCAD_PREVIEW_CLSID}"
  SetRegView default
!macroend

; Explorer, or the processes it runs the handlers in, may still hold the
; handlers' DLL of the installation (no program from bin, so the check for
; running programs does not see it), and with it the Visual C++ runtime that
; DLL loads from bin. A loaded DLL cannot be replaced or deleted but can be
; renamed: it is moved aside to .old, deleted when no longer loaded (at the
; next install or uninstall, or on restart where the rights allow), so that
; the new one can be put in place. An .old of an earlier update may be held
; too: the next free name of .old1, .old2 and so on is taken then
; (mitcad#7908). A file left in place would stop the silent installer of an
; update after the earlier version is gone and before the file type is
; registered again.
!macro MitcadMoveAside FILE
  Push $0
  Push $1
  Delete "$INSTDIR\bin\${FILE}.old*"
  Delete "$INSTDIR\bin\${FILE}"
  ${If} ${FileExists} "$INSTDIR\bin\${FILE}"
    StrCpy $0 ""
    StrCpy $1 0
    ${Do}
      ${IfNot} ${FileExists} "$INSTDIR\bin\${FILE}.old$0"
        ClearErrors
        Rename "$INSTDIR\bin\${FILE}" "$INSTDIR\bin\${FILE}.old$0"
        ${IfNot} ${Errors}
          Delete /REBOOTOK "$INSTDIR\bin\${FILE}.old$0"
          ${Break}
        ${EndIf}
      ${EndIf}
      IntOp $1 $1 + 1
      StrCpy $0 $1
    ${LoopUntil} $1 > 99
  ${EndIf}
  Pop $1
  Pop $0
!macroend

!macro MitcadThumbnailsMoveAside
  !insertmacro MitcadMoveAside "${MITCAD_THUMBNAIL_DLL}"
  !insertmacro MitcadMoveAside "msvcp140.dll"
  !insertmacro MitcadMoveAside "vcruntime140.dll"
  !insertmacro MitcadMoveAside "vcruntime140_1.dll"
!macroend

; MitCad links (mitcad#2403): the mitcad:// scheme, which a web page's Open
; in MitCad starts MitCad with (app/cloud/CloudLinks.hpp), in the scope of
; the installation as the file type: HKCU\Software\Classes for an
; installation just for the current user. The link comes after "--", so
; that nothing in it can be read as an option, and alone: MitCad refuses a
; start with more than one file or link.
!macro MitcadLinkSchemeRegister
  WriteRegStr SHCTX "Software\Classes\mitcad" "" "URL:MitCad link"
  WriteRegStr SHCTX "Software\Classes\mitcad" "URL Protocol" ""
  WriteRegStr SHCTX "Software\Classes\mitcad\DefaultIcon" "" '"$INSTDIR\bin\mitcad.exe",0'
  WriteRegStr SHCTX "Software\Classes\mitcad\shell\open\command" "" \
    '"$INSTDIR\bin\mitcad.exe" -- "%1"'
!macroend

!macro MitcadLinkSchemeUnregister
  DeleteRegKey SHCTX "Software\Classes\mitcad"
!macroend

; The crash module bin\mitcad-crash.dll (mitcad#7060, app/report/
; CrashModule.cpp): Windows Error Reporting loads a module only when a value
; named by its path is under this key (app/report/CrashMemory.hpp,
; kCrashModuleKey). MitCad writes the value for the current user at each
; start too, so both go at the uninstall. In the 64-bit view, as MitCad and
; Windows Error Reporting read it.
!define MITCAD_CRASH_MODULE_KEY "Software\Microsoft\Windows\Windows Error Reporting\RuntimeExceptionHelperModules"

!macro MitcadCrashModuleRegister
  SetRegView 64
  WriteRegDWORD SHCTX "${MITCAD_CRASH_MODULE_KEY}" "$INSTDIR\bin\mitcad-crash.dll" 0
  SetRegView default
!macroend

!macro MitcadCrashModuleUnregister
  SetRegView 64
  DeleteRegValue SHCTX "${MITCAD_CRASH_MODULE_KEY}" "$INSTDIR\bin\mitcad-crash.dll"
  DeleteRegValue HKCU "${MITCAD_CRASH_MODULE_KEY}" "$INSTDIR\bin\mitcad-crash.dll"
  SetRegView default
!macroend
