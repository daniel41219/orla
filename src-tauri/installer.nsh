; Põe o Orla nas listas do Windows de programas que abrem PDF e de navegadores. O padrão quem escolhe é a pessoa.
!macro NSIS_HOOK_POSTINSTALL
  WriteRegStr HKCU "Software\Classes\Orla.PDF" "" "Documento PDF"
  WriteRegStr HKCU "Software\Classes\Orla.PDF\DefaultIcon" "" "$INSTDIR\icons\pdf.ico"
  WriteRegStr HKCU "Software\Classes\Orla.PDF\Application" "ApplicationName" "Orla"
  WriteRegStr HKCU "Software\Classes\Orla.PDF\Application" "ApplicationIcon" "$INSTDIR\orla.exe,0"
  WriteRegStr HKCU "Software\Classes\Orla.PDF\shell\open\command" "" '"$INSTDIR\orla.exe" "%1"'
  WriteRegStr HKCU "Software\Classes\.pdf\OpenWithProgids" "Orla.PDF" ""
  ; Endereços da internet e páginas salvas
  WriteRegStr HKCU "Software\Classes\Orla.HTML" "" "Documento da internet"
  WriteRegStr HKCU "Software\Classes\Orla.HTML" "URL Protocol" ""
  WriteRegStr HKCU "Software\Classes\Orla.HTML\DefaultIcon" "" "$INSTDIR\orla.exe,0"
  WriteRegStr HKCU "Software\Classes\Orla.HTML\Application" "ApplicationName" "Orla"
  WriteRegStr HKCU "Software\Classes\Orla.HTML\Application" "ApplicationIcon" "$INSTDIR\orla.exe,0"
  WriteRegStr HKCU "Software\Classes\Orla.HTML\shell\open\command" "" '"$INSTDIR\orla.exe" "%1"'
  WriteRegStr HKCU "Software\Classes\.htm\OpenWithProgids" "Orla.HTML" ""
  WriteRegStr HKCU "Software\Classes\.html\OpenWithProgids" "Orla.HTML" ""
  WriteRegStr HKCU "Software\Clients\StartMenuInternet\Orla" "" "Orla"
  WriteRegStr HKCU "Software\Clients\StartMenuInternet\Orla\DefaultIcon" "" "$INSTDIR\orla.exe,0"
  WriteRegStr HKCU "Software\Clients\StartMenuInternet\Orla\shell\open\command" "" '"$INSTDIR\orla.exe"'
  WriteRegStr HKCU "Software\Orla\Capabilities" "ApplicationIcon" "$INSTDIR\orla.exe,0"
  WriteRegStr HKCU "Software\Orla\Capabilities\StartMenu" "StartMenuInternet" "Orla"
  WriteRegStr HKCU "Software\Orla\Capabilities\URLAssociations" "http" "Orla.HTML"
  WriteRegStr HKCU "Software\Orla\Capabilities\URLAssociations" "https" "Orla.HTML"
  WriteRegStr HKCU "Software\Orla\Capabilities\FileAssociations" ".htm" "Orla.HTML"
  WriteRegStr HKCU "Software\Orla\Capabilities\FileAssociations" ".html" "Orla.HTML"
  WriteRegStr HKCU "Software\Orla\Capabilities" "ApplicationName" "Orla"
  WriteRegStr HKCU "Software\Orla\Capabilities" "ApplicationDescription" "Navegador e leitor de PDF para estudar"
  WriteRegStr HKCU "Software\Orla\Capabilities\FileAssociations" ".pdf" "Orla.PDF"
  WriteRegStr HKCU "Software\RegisteredApplications" "Orla" "Software\Orla\Capabilities"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  DeleteRegKey HKCU "Software\Classes\Orla.PDF"
  DeleteRegValue HKCU "Software\Classes\.pdf\OpenWithProgids" "Orla.PDF"
  DeleteRegKey HKCU "Software\Classes\Orla.HTML"
  DeleteRegValue HKCU "Software\Classes\.htm\OpenWithProgids" "Orla.HTML"
  DeleteRegValue HKCU "Software\Classes\.html\OpenWithProgids" "Orla.HTML"
  DeleteRegKey HKCU "Software\Clients\StartMenuInternet\Orla"
  DeleteRegKey HKCU "Software\Orla\Capabilities"
  DeleteRegValue HKCU "Software\RegisteredApplications" "Orla"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend
