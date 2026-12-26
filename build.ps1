$ErrorActionPreference = "Stop"
$csc = "C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
if (-not (Test-Path $csc)) {
    throw "csc.exe not found at $csc"
}
$srcFiles = Get-ChildItem -Path (Join-Path $PSScriptRoot "src") -Filter "*.cs" | Sort-Object Name | Select-Object -ExpandProperty FullName
if (-not $srcFiles) {
    throw "No .cs source files found under src\"
}
$out = Join-Path $PSScriptRoot "CatCursor.exe"

# Stop existing instance before rebuild
Get-Process -Name "CatCursor" -ErrorAction SilentlyContinue | Stop-Process -Force

$wpfDir = "C:\Windows\Microsoft.NET\Framework64\v4.0.30319\WPF"
& $csc /nologo /target:winexe /optimize+ /unsafe /out:$out `
    /r:System.dll `
    /r:System.Core.dll `
    /r:System.Drawing.dll `
    /r:System.Windows.Forms.dll `
    /r:System.IO.Compression.dll `
    /r:System.IO.Compression.FileSystem.dll `
    /r:System.Runtime.Serialization.dll `
    /r:Accessibility.dll `
    "/r:$wpfDir\WindowsBase.dll" `
    "/r:$wpfDir\UIAutomationClient.dll" `
    "/r:$wpfDir\UIAutomationTypes.dll" `
    $srcFiles

if ($LASTEXITCODE -ne 0) {
    throw "Compilation failed with exit code $LASTEXITCODE"
}
Write-Host "Built: $out"
