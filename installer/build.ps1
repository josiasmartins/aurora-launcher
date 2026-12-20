# Gera dist\Aurora-Setup.exe com o IExpress (já incluso no Windows).
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$stage = 'C:\aurora-setup-build'   # caminho curto (IExpress não lida bem com caminhos longos)
Remove-Item $stage -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $stage | Out-Null
$files = 'install.cmd','install.ps1','uninstall.ps1','Aurora.exe','icon.ico'
foreach ($f in $files) { Copy-Item (Join-Path $here $f) $stage }
$target = Join-Path $stage 'Aurora-Setup.exe'
$strings = ($files | ForEach-Object -Begin { $i = 0 } -Process { "FILE$i=`"$_`""; $i++ }) -join "`r`n"
$list = (0..($files.Count - 1) | ForEach-Object { "%FILE$_%=" }) -join "`r`n"
$sed = @"
[Version]
Class=IEXPRESS
SEDVersion=3
[Options]
PackagePurpose=InstallApp
ShowInstallProgramWindow=0
HideExtractAnimation=1
UseLongFileName=1
InsideCompressed=0
CAB_FixedSize=0
CAB_ResvCodeSigning=0
RebootMode=N
InstallPrompt=%InstallPrompt%
DisplayLicense=%DisplayLicense%
FinishMessage=%FinishMessage%
TargetName=%TargetName%
FriendlyName=%FriendlyName%
AppLaunched=%AppLaunched%
PostInstallCmd=%PostInstallCmd%
AdminQuietInstCmd=%AdminQuietInstCmd%
UserQuietInstCmd=%UserQuietInstCmd%
SourceFiles=SourceFiles
[Strings]
InstallPrompt=
DisplayLicense=
FinishMessage=
TargetName=$target
FriendlyName=Instalador do Aurora
AppLaunched=cmd /c install.cmd
PostInstallCmd=<None>
AdminQuietInstCmd=
UserQuietInstCmd=
$strings
[SourceFiles]
SourceFiles0=$stage\
[SourceFiles0]
$list
"@
$sedPath = Join-Path $stage 'aurora.sed'
Set-Content -Path $sedPath -Value $sed -Encoding ASCII
Start-Process "$env:WINDIR\System32\iexpress.exe" -ArgumentList '/N', $sedPath -Wait
for ($i = 0; $i -lt 60 -and -not (Test-Path $target); $i++) { Start-Sleep 1 }
if (-not (Test-Path $target)) { throw 'IExpress nao gerou o instalador' }
Start-Sleep 2
$dist = Join-Path (Split-Path $here) 'dist'
New-Item -ItemType Directory -Force $dist | Out-Null
Copy-Item $target $dist -Force
Get-Item (Join-Path $dist 'Aurora-Setup.exe') | Select-Object Name, Length
