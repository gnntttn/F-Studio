# Installs an .msix the way the Store would and starts what it installed:
# `--version` and `--smoke`, through the `cutzi` command the package adds.
#
#   powershell -File scripts/ci/smoke-msix.ps1 -Package Cutzi.msix
#
# Windows installs no unsigned package, so a copy is signed with a
# certificate made here and trusted by this machine alone. The package
# itself is left as it was, for the Store to sign.
#
# Windows PowerShell, not PowerShell 7, whose Appx commands do not load on
# every Windows. For a runner that is thrown away: it trusts a certificate.
param([Parameter(Mandatory = $true)][string]$Package)
$ErrorActionPreference = "Stop"

$temp = [IO.Path]::GetTempPath()
$signed = Join-Path $temp "cutzi-signed.msix"
Copy-Item -Force $Package $signed

Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [IO.Compression.ZipFile]::OpenRead($signed)
try {
  $entry = $zip.GetEntry("AppxManifest.xml")
  $reader = New-Object IO.StreamReader($entry.Open())
  [xml]$manifest = $reader.ReadToEnd()
  $reader.Dispose()
} finally { $zip.Dispose() }
$identity = $manifest.Package.Identity
Write-Host "== $($identity.Name) $($identity.Version), $($identity.Publisher)"

$certificate = New-SelfSignedCertificate -Type Custom -Subject $identity.Publisher `
  -KeyUsage DigitalSignature -FriendlyName "Cutzi package test" -CertStoreLocation "Cert:\CurrentUser\My" `
  -TextExtension @("2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}")
$file = Join-Path $temp "cutzi-test.cer"
Export-Certificate -Cert $certificate -FilePath $file | Out-Null
Import-Certificate -FilePath $file -CertStoreLocation "Cert:\LocalMachine\TrustedPeople" | Out-Null
$signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\signtool.exe" |
  Sort-Object { [version]$_.Directory.Parent.Name } -Descending | Select-Object -First 1
& $signtool.FullName sign /fd SHA256 /sha1 $certificate.Thumbprint /s My $signed
if ($LASTEXITCODE -ne 0) { throw "signtool failed with $LASTEXITCODE" }

Write-Host "== installing"
Add-AppxPackage -Path $signed
$installed = Get-AppxPackage -Name $identity.Name
if (-not $installed) { throw "the package is not installed" }
Write-Host "  $($installed.InstallLocation)"

$alias = Join-Path $env:LOCALAPPDATA "Microsoft\WindowsApps\cutzi.exe"
if (-not (Get-Item $alias -ErrorAction SilentlyContinue)) { throw "there is no cutzi command at $alias" }

function Expect-Ok($argument, $seconds) {
  Write-Host "== cutzi $argument"
  $process = Start-Process -FilePath $alias -ArgumentList $argument -PassThru -NoNewWindow
  # Held on to, or the exit code is gone with the process.
  $null = $process.Handle
  if (-not $process.WaitForExit($seconds * 1000)) {
    $process.Kill()
    throw "cutzi ${argument}: still running after $seconds s"
  }
  if ($process.ExitCode -ne 0) { throw ("cutzi {0}: exited with 0x{1:X8}" -f $argument, $process.ExitCode) }
  Write-Host "  exited 0"
}

$own = Join-Path $env:LOCALAPPDATA "Packages\$($installed.PackageFamilyName)\LocalCache\Local\app.fstudio.editor\logs"
try {
  Expect-Ok "--version" 60
  Expect-Ok "--smoke" 180
  # Where "Show log" looks for it: concat-host's dirs.rs, seen_from_outside.
  if (-not (Get-ChildItem $own -Filter "concat-*.log" -ErrorAction SilentlyContinue)) {
    throw "the run left no log in $own"
  }
  # Older MSIs must never become Store packages with the GitHub updater active.
  if (-not (Select-String -Path "$own\concat-*.log" -SimpleMatch "smoke: updates managed by Microsoft Store" -Quiet)) {
    throw "This MSI does not confirm Store-managed updates. Use a newer Cutzi build."
  }
  Write-Host "  its log is in $own"
} catch {
  foreach ($folder in $own, (Join-Path $env:LOCALAPPDATA "app.fstudio.editor\logs")) {
    Write-Host "== $folder"
    Get-ChildItem $folder -ErrorAction SilentlyContinue | ForEach-Object {
      Write-Host "-- $($_.Name)"
      Get-Content $_.FullName -TotalCount 500
    }
  }
  throw
}
Write-Host "== ok"
