' Vvc Remote Server - Silent Background 24/7 Launcher
Set WshShell = CreateObject("WScript.Shell")
Set fso = CreateObject("Scripting.FileSystemObject")
currentDir = fso.GetParentFolderName(WScript.ScriptFullName)

' Run START_SERVER.bat hidden (0 = invisible window)
WshShell.CurrentDirectory = currentDir
WshShell.Run "cmd /c START_SERVER.bat", 0, False

WScript.Sleep 3000

MsgBox "Vvc Remote Relay Server is now running silently in the background!" & vbCrLf & vbCrLf & _
       "- To stop the server at any time, run 'STOP_SERVER.bat'." & vbCrLf & _
       "- To see your public URL, check 'current_tunnel_url.txt'.", _
       vbInformation, "Vvc Remote Server (24/7 VPS)"
