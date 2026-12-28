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
$icoPath = Join-Path $PSScriptRoot "assets\CatCursor.ico"
$appIconPng = Join-Path $PSScriptRoot "assets\AppIcon.png"
$manifestPath = Join-Path $PSScriptRoot "assets\CatCursor.manifest"
$commonArgs = @(
    "/nologo", "/target:winexe", "/optimize+", "/unsafe", "/out:$out",
    "/r:System.dll",
    "/r:System.Core.dll",
    "/r:System.Drawing.dll",
    "/r:System.Windows.Forms.dll",
    "/r:System.IO.Compression.dll",
    "/r:System.IO.Compression.FileSystem.dll",
    "/r:System.Runtime.Serialization.dll",
    "/r:Accessibility.dll",
    "/r:$wpfDir\WindowsBase.dll",
    "/r:$wpfDir\UIAutomationClient.dll",
    "/r:$wpfDir\UIAutomationTypes.dll"
)
if (Test-Path $appIconPng) {
    $commonArgs += "/resource:$appIconPng,CatCursorApp.AppIcon.png"
}
if (Test-Path $manifestPath) {
    $commonArgs += "/win32manifest:$manifestPath"
}

if (Test-Path $icoPath) {
    & $csc @commonArgs "/win32icon:$icoPath" $srcFiles
} else {
    & $csc @commonArgs $srcFiles
    if ($LASTEXITCODE -eq 0) {
        & $out --export-ico $icoPath
        Start-Sleep -Milliseconds 150
        if (Test-Path $icoPath) {
            & $csc @commonArgs "/win32icon:$icoPath" $srcFiles
        }
    }
}

if ($LASTEXITCODE -ne 0) {
    throw "Compilation failed with exit code $LASTEXITCODE"
}
Write-Host "Built: $out"
