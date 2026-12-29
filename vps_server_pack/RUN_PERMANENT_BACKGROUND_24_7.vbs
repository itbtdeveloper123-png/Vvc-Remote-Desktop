' Vvc Remote - Permanent Fixed Domain 24/7 Background Launcher
Set WshShell = CreateObject("WScript.Shell")
Set fso = CreateObject("Scripting.FileSystemObject")
currentDir = fso.GetParentFolderName(WScript.ScriptFullName)

' Run START_NGROK_PERMANENT.bat hidden (0 = invisible window)
WshShell.CurrentDirectory = currentDir
WshShell.Run "cmd /c START_NGROK_PERMANENT.bat", 0, False

WScript.Sleep 3000

MsgBox "Vvc Remote Permanent Relay Server is now running silently in the background!" & vbCrLf & vbCrLf & _
       "- Permanent Domain: https://uncombable-tari-brawly.ngrok-free.dev" & vbCrLf & _
       "- This link NEVER changes, even if you restart or shutdown." & vbCrLf & _
       "- To stop the server at any time, run 'STOP_SERVER.bat'.", _
       vbInformation, "Vvc Remote (Permanent 24/7 Server)"
