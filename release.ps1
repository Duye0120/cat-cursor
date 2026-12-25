param(
    [Parameter(Mandatory = $true, Position = 0)]
    [string]$Version,

    [Parameter(Position = 1)]
    [string]$Notes = "",

    [switch]$Direct
)

$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

$ver = $Version.TrimStart('v')
if ($ver -notmatch '^\d+\.\d+\.\d+$') {
    throw "Version must be MAJOR.MINOR.PATCH (e.g. 1.0.1), got: $Version"
}
$tag = "v$ver"

# 1. Stamp version into Windows & macOS AppVersion files
$winVerFile = Join-Path $PSScriptRoot "src\AppVersion.cs"
$content = Get-Content $winVerFile -Raw -Encoding UTF8
$updated = $content -replace 'public const string Current = "[^"]+";', "public const string Current = `"$ver`";"
Set-Content -Path $winVerFile -Value $updated -Encoding UTF8 -NoNewline

$macVerFile = Join-Path $PSScriptRoot "macos\Sources\AppVersion.swift"
if (Test-Path $macVerFile) {
    $mc = Get-Content $macVerFile -Raw -Encoding UTF8
    $mu = $mc -replace 'static let current = "[^"]+"', "static let current = `"$ver`""
    Set-Content -Path $macVerFile -Value $mu -Encoding UTF8 -NoNewline
}

# 2. Local Windows compile verification
& (Join-Path $PSScriptRoot "build.ps1")
if ($LASTEXITCODE -ne 0) { throw "Local build failed" }

# 3. Commit version bump + tag + push (triggers GitHub Actions for Windows + macOS)
git add "src/AppVersion.cs" "macos/Sources/AppVersion.swift"
$staged = git diff --cached --name-only
if ($staged) {
    git commit -m "chore(release): bump version to $tag"
}
git tag -f $tag
git push origin main
git push origin $tag --force

if ($Direct) {
    $distDir = Join-Path $PSScriptRoot "dist"
    $stage = Join-Path $distDir "CatCursor-$tag-win64"
    if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
    New-Item -ItemType Directory -Force -Path (Join-Path $stage "skins") | Out-Null
    Copy-Item "CatCursor.exe" $stage
    Copy-Item "playground.html" $stage
    Copy-Item "skins\README.md" (Join-Path $stage "skins")
    $zip = Join-Path $distDir "CatCursor-$tag-win64.zip"
    if (Test-Path $zip) { Remove-Item $zip -Force }
    Compress-Archive -Path "$stage\*" -DestinationPath $zip -Force

    $notesArgs = if ([string]::IsNullOrWhiteSpace($Notes)) { @("--generate-notes") } else { @("--notes", $Notes) }
    gh release create $tag "CatCursor.exe" $zip --title "CatCursor $tag" @notesArgs
    Remove-Item $distDir -Recurse -Force -ErrorAction SilentlyContinue
    Write-Host "Published directly via gh: $tag"
} else {
    Write-Host "Pushed tag $tag -> GitHub Actions will build and publish Release automatically."
}
