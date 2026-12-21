$sh = New-Object -ComObject Shell.Application
$rb = $sh.NameSpace(10)
'itens na lixeira: ' + $rb.Items().Count
foreach ($i in $rb.Items()) { $o = $rb.GetDetail($i, 1); if ($o -match 'Aurora|Saves|OneDrive') { $i.Name + ' | ' + $o } }
'OneDrive local:'
Get-ChildItem "$env:USERPROFILE\OneDrive" -Directory -ErrorAction SilentlyContinue | ForEach-Object { '  ' + $_.Name }
