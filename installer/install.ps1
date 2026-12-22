$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
$src = Split-Path -Parent $MyInvocation.MyCommand.Path
$dir = Join-Path $env:LOCALAPPDATA 'Programs\Aurora'
try {
    Get-Process aurora -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "*\Programs\Aurora\*" } | Stop-Process -Force
    Start-Sleep -Milliseconds 400
    New-Item -ItemType Directory -Force $dir | Out-Null
    foreach ($f in 'Aurora.exe','icon.ico','uninstall.ps1') { Copy-Item (Join-Path $src $f) $dir -Force }
    $exe = Join-Path $dir 'Aurora.exe'
    $sh = New-Object -ComObject WScript.Shell
    $menu = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Aurora.lnk'
    $desk = Join-Path ([Environment]::GetFolderPath('Desktop')) 'Aurora.lnk'
    foreach ($l in $menu,$desk) {
        $s = $sh.CreateShortcut($l); $s.TargetPath = $exe; $s.WorkingDirectory = $dir
        $s.IconLocation = (Join-Path $dir 'icon.ico'); $s.Description = 'Aurora - Game Launcher'; $s.Save()
    }
    $k = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Aurora'
    New-Item -Path $k -Force | Out-Null
    $un = "powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File `"$dir\uninstall.ps1`""
    $props = @{ DisplayName='Aurora'; DisplayVersion='1.4.55'; Publisher='Aurora'; DisplayIcon=$exe; InstallLocation=$dir; UninstallString=$un }
    foreach ($key in $props.Keys) { Set-ItemProperty -Path $k -Name $key -Value $props[$key] }
    $r = [System.Windows.Forms.MessageBox]::Show("Aurora instalado com sucesso!`n`nDeseja abrir agora?", 'Aurora', 'YesNo', 'Information')
    if ($r -eq 'Yes') { Start-Process $exe }
} catch {
    $m = $_.Exception.Message
    if ($m -match 'virus|v[ií]rus|potentially unwanted|PUA') {
        $txt = "O Windows Defender bloqueou o Aurora por engano (alerta automatico em programa sem assinatura digital).`n`n" +
               "Para instalar:`n" +
               "1. Abra 'Seguranca do Windows' > 'Protecao contra virus e ameacas' > 'Historico de protecao'.`n" +
               "2. Restaure o item do Aurora, se houver.`n" +
               "3. Em 'Gerenciar configuracoes' > 'Exclusoes', adicione a pasta:`n    $dir`n" +
               "4. Execute este instalador de novo.`n`n" +
               "O codigo do Aurora e aberto e pode ser conferido em github.com/josiasmartins/aurora-launcher.`n" +
               "A decisao de liberar e sua."
        [System.Windows.Forms.MessageBox]::Show($txt, 'Aurora - bloqueado pelo Windows Defender', 'OK', 'Warning') | Out-Null
    } else {
        [System.Windows.Forms.MessageBox]::Show("Falha na instalacao: $m", 'Aurora', 'OK', 'Error') | Out-Null
    }
    exit 1
}
