Add-Type -AssemblyName System.Windows.Forms
$dir = Join-Path $env:LOCALAPPDATA 'Programs\Aurora'
if ([System.Windows.Forms.MessageBox]::Show('Remover o Aurora?', 'Aurora', 'YesNo', 'Question') -ne 'Yes') { exit }
Get-Process aurora -ErrorAction SilentlyContinue | Stop-Process -Force
Remove-Item (Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Aurora.lnk') -Force -ErrorAction SilentlyContinue
Remove-Item (Join-Path ([Environment]::GetFolderPath('Desktop')) 'Aurora.lnk') -Force -ErrorAction SilentlyContinue
Remove-Item 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Aurora' -Recurse -Force -ErrorAction SilentlyContinue
if ([System.Windows.Forms.MessageBox]::Show('Apagar também biblioteca, capas e configurações?', 'Aurora', 'YesNo', 'Question') -eq 'Yes') {
    Remove-Item (Join-Path $env:LOCALAPPDATA 'aurora') -Recurse -Force -ErrorAction SilentlyContinue
}
Start-Process cmd.exe -ArgumentList "/c timeout /t 2 >nul & rmdir /s /q `"$dir`"" -WindowStyle Hidden
