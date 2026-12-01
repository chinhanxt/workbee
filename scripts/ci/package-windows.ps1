# Dựng WorkbeeSetup.exe (kèm .sha256) và gói msix chưa ký cho Store từ bản release đã build.
# Cần: target\release\{workbee-gui.exe,workbee.exe,workbee_shell.dll} và các file do setup-windows-deps.ps1 đặt sẵn.
# Dùng: powershell -File scripts\ci\package-windows.ps1 -Version 0.1.2 -OutDir dist
param(
    [Parameter(Mandatory)] [string] $Version,
    [Parameter(Mandatory)] [string] $OutDir
)
$ErrorActionPreference = "Stop"

$root = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$release = Join-Path $root "target\release"
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$OutDir = (Resolve-Path $OutDir).Path

# 1. WorkbeeSetup.exe bằng Inno Setup; phiên bản truyền vào, không ghi cứng trong workbee.iss.
$iscc = Join-Path ${env:ProgramFiles(x86)} "Inno Setup 6\ISCC.exe"
if (-not (Test-Path $iscc)) {
    choco install innosetup --version 6.4.3 -y --no-progress
    if (-not (Test-Path $iscc)) { throw "không tìm thấy Inno Setup 6 sau khi cài" }
}
& $iscc "/DAppVersion=$Version" "/O$OutDir" (Join-Path $root "installer\workbee.iss")
if ($LASTEXITCODE -ne 0) { throw "ISCC thất bại (mã $LASTEXITCODE)" }
$setup = Join-Path $OutDir "WorkbeeSetup.exe"
$hash = (Get-FileHash -Algorithm SHA256 -Path $setup).Hash.ToLowerInvariant()
# WHY ghi bằng .NET: cùng dạng `sha256sum` (hash, hai dấu cách, tên file, LF), không BOM.
[System.IO.File]::WriteAllText("$setup.sha256", "$hash  WorkbeeSetup.exe`n")

# 2. Gói msix chưa ký để tải lên Partner Center (Store ký lại). Không gồm thư mục listing (ảnh và mô tả trang Store).
$stage = Join-Path ([System.IO.Path]::GetTempPath()) ("workbee-msix-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $stage | Out-Null
Get-ChildItem (Join-Path $root "installer\store-package") |
    Where-Object { $_.Name -ne "listing" } |
    Copy-Item -Destination $stage -Recurse
# WHY không có workbee_shell.dll: menu của bản Store chạy qua COM của workbee-gui.exe, không nạp DLL.
foreach ($name in "workbee-gui.exe", "workbee.exe") { Copy-Item (Join-Path $release $name) $stage }

$manifest = Join-Path $stage "AppxManifest.xml"
$xml = [System.IO.File]::ReadAllText($manifest)
$pattern = '(<Identity\b[^>]*\bVersion=")[^"]+(")'
if (-not [regex]::IsMatch($xml, $pattern)) { throw "AppxManifest.xml không có thuộc tính Version trong <Identity>" }
$xml = [regex]::Replace($xml, $pattern, "`${1}$Version.0`$2")
[System.IO.File]::WriteAllText($manifest, $xml, (New-Object System.Text.UTF8Encoding($true)))

$makeappx = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\makeappx.exe" |
    Sort-Object FullName | Select-Object -Last 1
if (-not $makeappx) { throw "không tìm thấy makeappx.exe (Windows SDK)" }
& $makeappx.FullName pack /d $stage /p (Join-Path $OutDir "Workbee-$Version.msix") /nv /o
if ($LASTEXITCODE -ne 0) { throw "makeappx thất bại (mã $LASTEXITCODE)" }
Remove-Item -Recurse -Force $stage
Write-Host "Đã dựng $setup và Workbee-$Version.msix"
