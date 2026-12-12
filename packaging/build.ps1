# Run from the repository root with PowerShell 7 and Inno Setup 6.3+.
param([string]$Tag, [switch]$PortableOnly, [string[]]$Architectures = @('x86','x64','arm64'))
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$version = (Get-Content Cargo.toml | Select-String '^version = "([0-9.]+)"$').Matches.Groups[1].Value
if (!$version -or ($Tag -and $Tag -ne "v$version")) { throw "Expected v$version, got $Tag" }
$env:RUSTFLAGS = '-C target-feature=+crt-static'
$targets = @{
  x86   = @('i686', 0x014c, 'x86compatible')
  x64   = @('x86_64', 0x8664, 'x64os')
  arm64 = @('aarch64', 0xaa64, 'arm64')
}
$out = (New-Item -ItemType Directory -Force "target/dist-$version").FullName
if (!$PortableOnly) {
  $iscc = Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6/ISCC.exe'
  if (!(Test-Path $iscc)) { $iscc = (Get-Command ISCC.exe).Source }
}
$files = foreach ($arch in $Architectures) {
  if (!$targets.ContainsKey($arch)) { throw "Unknown architecture $arch" }
  $cpu, $machine, $allowed = $targets[$arch]
  $target = "$cpu-pc-windows-msvc"
  cargo build --locked --release --target $target
  $dir = (Resolve-Path "target/$target/release").Path
  $exe = Join-Path $dir 'rust_taskbar_monitor.exe'
  $pe = [IO.File]::ReadAllBytes($exe)
  $offset = [BitConverter]::ToInt32($pe,60)
  if ([BitConverter]::ToUInt16($pe,$offset+4) -ne $machine) { throw "Wrong executable architecture for $arch" }
  $base = "MySysMonMeters-$version-$arch"
  $flag = Join-Path (New-Item -ItemType Directory -Force target/staging).FullName 'portable.flag'
  Set-Content $flag 'Keep this file next to the executable to store settings and logs in data/.'
  $zip = Join-Path $out "$base-Portable.zip"
  Compress-Archive -LiteralPath $exe,$flag -DestinationPath $zip -Force
  Get-Item $zip
  if (!$PortableOnly) {
    $icon = (Get-ChildItem -LiteralPath $dir -Recurse -File -Filter meters.ico | Sort-Object LastWriteTime -Descending | Select-Object -First 1).FullName
    if (!$icon) { throw 'Application icon missing' }
    & $iscc /Qp "/DVersion=$version" "/DArch=$arch" "/DAllowed=$allowed" "/DBinary=$exe" "/DOutput=$out" "/DIcon=$icon" packaging/setup.iss | Out-Host
    $setup = Get-Item "$out/$base-Setup.exe"
    if ($setup.Length -lt 100000) { throw "Incomplete installer $arch" }
    $setup
  }
}
$files | ForEach-Object { "$((Get-FileHash $_.FullName).Hash.ToLowerInvariant())  $($_.Name)" } | Set-Content "$out/SHA256SUMS.txt" -Encoding ascii
Get-Content "$out/SHA256SUMS.txt"
