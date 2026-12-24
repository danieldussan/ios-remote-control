; An agent started by an MCP client keeps the file open and would block the update.
!macro NSIS_HOOK_PREINSTALL
  nsExec::Exec 'taskkill /F /IM ares-connect-agent.exe'
  Pop $0
!macroend
