# Packs Cutzi's Windows program as an .msix for the Microsoft Store.
#
#   scripts/ci/pack-msix.ps1 -Program <folder with concat.exe> -Version 0.2.30 -Out Cutzi.msix
#
# The identity comes from the environment, as Partner Center reserved it:
#   MSSTORE_IDENTITY_NAME           Package/Identity/Name
#   MSSTORE_PUBLISHER               Package/Identity/Publisher, CN=...
#   MSSTORE_PUBLISHER_DISPLAY_NAME  Package/Properties/PublisherDisplayName
#   MSSTORE_DISPLAY_NAME            the reserved name; Cutzi when empty
#
# The package is not signed: the Store signs it.
#Requires -Version 7
param(
  [Parameter(Mandatory = $true)][string]$Program,
  [Parameter(Mandatory = $true)][string]$Version,
  [Parameter(Mandatory = $true)][string]$Out
)
$ErrorActionPreference = "Stop"

foreach ($name in "MSSTORE_IDENTITY_NAME", "MSSTORE_PUBLISHER", "MSSTORE_PUBLISHER_DISPLAY_NAME") {
  if ([string]::IsNullOrWhiteSpace([Environment]::GetEnvironmentVariable($name))) { throw "$name is not set" }
}
if (-not (Test-Path "$Program\concat.exe")) { throw "$Program\concat.exe is not there" }

# The Store takes no version whose first number is 0, keeps the fourth for
# itself, and only ever moves up. So its first number is Cutzi's and one
# more: 0.2.30 is 1.2.30.0 there, and 1.0.0 will be 2.0.0.0.
if ($Version -notmatch "^(\d+)\.(\d+)\.(\d+)$") { throw "'$Version' is not a release's version" }
if ([int]$Matches[1] -ge 65535 -or [int]$Matches[2] -gt 65535 -or [int]$Matches[3] -gt 65535) {
  throw "The version exceeds the MSIX limit"
}
$storeVersion = "$([int]$Matches[1] + 1).$($Matches[2]).$($Matches[3]).0"

function Find-Tool($name) {
  $tool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\$name" |
    Sort-Object { [version]$_.Directory.Parent.Name } -Descending | Select-Object -First 1
  if (-not $tool) { throw "$name is not in the Windows SDK" }
  $tool.FullName
}

$assets = Join-Path $PSScriptRoot "..\..\assets\windows"
$temp = [IO.Path]::GetTempPath()
$pack = Join-Path $temp ("cutzi-msix-" + [guid]::NewGuid())
New-Item -ItemType Directory "$pack\Assets" -Force | Out-Null

# Use the same Cutzi artwork as the regular installers, at each Windows scale.
Add-Type -AssemblyName System.Drawing
$icons = @{
  "StoreLogo" = 50; "StoreLogo.scale-200" = 100
  "Square150x150Logo" = 150; "Square150x150Logo.scale-200" = 300
  "Square44x44Logo" = 44; "Square44x44Logo.scale-200" = 88
}
foreach ($size in 16, 24, 32, 48, 256) {
  $icons["Square44x44Logo.targetsize-$($size)_altform-unplated"] = $size
}
$icon = [Drawing.Image]::FromFile((Resolve-Path "$assets\..\icons\concat_logo_512.png").Path)
try {
  foreach ($item in $icons.GetEnumerator()) {
    $outIcon = "$pack\Assets\$($item.Key).png"
    $exact = "$assets\..\icons\concat_logo_$($item.Value).png"
    if (Test-Path $exact) {
      Copy-Item $exact $outIcon
    } else {
      $bitmap = [Drawing.Bitmap]::new($icon, $item.Value, $item.Value)
      try { $bitmap.Save($outIcon, [Drawing.Imaging.ImageFormat]::Png) }
      finally { $bitmap.Dispose() }
    }
  }
} finally { $icon.Dispose() }

$display = $env:MSSTORE_DISPLAY_NAME ? $env:MSSTORE_DISPLAY_NAME : "Cutzi"
$fill = [ordered]@{
  "{IdentityName}" = $env:MSSTORE_IDENTITY_NAME
  "{Publisher}" = $env:MSSTORE_PUBLISHER
  "{PublisherDisplayName}" = $env:MSSTORE_PUBLISHER_DISPLAY_NAME
  "{DisplayName}" = $display
  "{Version}" = $storeVersion
  "{Arch}" = "x64"
}
$manifest = Get-Content -Raw "$assets\AppxManifest.xml"
foreach ($word in $fill.Keys) {
  $manifest = $manifest.Replace($word, [Security.SecurityElement]::Escape($fill[$word]))
}
# UTF-8 with no BOM.
[IO.File]::WriteAllText("$pack\AppxManifest.xml", $manifest, [Text.UTF8Encoding]::new($false))

# The logos' index, made before the program is copied in, so that it holds
# the logos and not every DLL.
& (Find-Tool "makepri.exe") new /o /pr $pack /cf (Resolve-Path "$assets\priconfig.xml").Path `
  /mn "$pack\AppxManifest.xml" /of "$pack\resources.pri"
if ($LASTEXITCODE -ne 0) { throw "makepri failed with $LASTEXITCODE" }

Copy-Item -Recurse "$Program\*" $pack
& (Find-Tool "makeappx.exe") pack /o /d $pack /p $Out
if ($LASTEXITCODE -ne 0) { throw "makeappx failed with $LASTEXITCODE" }
Remove-Item -Recurse -Force $pack
Write-Host "$Out is $display $storeVersion"
