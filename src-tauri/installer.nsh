; Põe o Orla na lista de programas que abrem PDF, com ícone próprio. O padrão quem escolhe é a pessoa.
!macro NSIS_HOOK_POSTINSTALL
  WriteRegStr HKCU "Software\Classes\Orla.PDF" "" "Documento PDF"
  WriteRegStr HKCU "Software\Classes\Orla.PDF\DefaultIcon" "" "$INSTDIR\icons\pdf.ico"
  WriteRegStr HKCU "Software\Classes\Orla.PDF\Application" "ApplicationName" "Orla"
  WriteRegStr HKCU "Software\Classes\Orla.PDF\Application" "ApplicationIcon" "$INSTDIR\orla.exe,0"
  WriteRegStr HKCU "Software\Classes\Orla.PDF\shell\open\command" "" '"$INSTDIR\orla.exe" "%1"'
  WriteRegStr HKCU "Software\Classes\.pdf\OpenWithProgids" "Orla.PDF" ""
  WriteRegStr HKCU "Software\Orla\Capabilities" "ApplicationName" "Orla"
  WriteRegStr HKCU "Software\Orla\Capabilities" "ApplicationDescription" "Navegador e leitor de PDF para estudar"
  WriteRegStr HKCU "Software\Orla\Capabilities\FileAssociations" ".pdf" "Orla.PDF"
  WriteRegStr HKCU "Software\RegisteredApplications" "Orla" "Software\Orla\Capabilities"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  DeleteRegKey HKCU "Software\Classes\Orla.PDF"
  DeleteRegValue HKCU "Software\Classes\.pdf\OpenWithProgids" "Orla.PDF"
  DeleteRegKey HKCU "Software\Orla\Capabilities"
  DeleteRegValue HKCU "Software\RegisteredApplications" "Orla"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend
