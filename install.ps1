# Installs Fledge on Windows x64 and ARM64 from GitHub releases:
#   irm https://raw.githubusercontent.com/chromealex/fledge/main/install.ps1 | iex
# Environment (or parameters when run as a file: .\install.ps1 -Prefix DIR -Version 1.0.0 -Archive FILE):
#   FLEDGE_INSTALL          where to install; the binary goes to DIR\bin (default %USERPROFILE%\.fledge)
#   FLEDGE_VERSION          a release such as 1.0.0 (default: the latest)
#   FLEDGE_INSTALL_ARCHIVE  a local file or URL of an archive instead of the release (for tests);
#                           its checksum is ARCHIVE.sha256 next to it, or FLEDGE_INSTALL_SHA256
#   FLEDGE_REPO             owner/name on GitHub (default chromealex/fledge)
#   FLEDGE_NO_MODIFY_PATH   set to 1 to leave the user PATH alone
# fledge build needs MinGW-w64 on PATH (gcc on x64, MSYS2 CLANGARM64 on ARM64); run, test and check need nothing else.
param(
    [string]$Prefix = $(if ($env:FLEDGE_INSTALL) { $env:FLEDGE_INSTALL } else { Join-Path $HOME '.fledge' }),
    [string]$Version = $(if ($env:FLEDGE_VERSION) { $env:FLEDGE_VERSION } else { 'latest' }),
    [string]$Archive = $env:FLEDGE_INSTALL_ARCHIVE
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

$repo = if ($env:FLEDGE_REPO) { $env:FLEDGE_REPO } else { 'chromealex/fledge' }
# The process may itself be an emulated x64 PowerShell on an ARM64 machine.
$arch = $env:PROCESSOR_ARCHITECTURE
if ($env:PROCESSOR_ARCHITEW6432) { $arch = $env:PROCESSOR_ARCHITEW6432 }
$osArch = [Environment]::GetEnvironmentVariable('PROCESSOR_ARCHITECTURE', 'Machine')
if ($osArch) { $arch = $osArch }
if ($arch -ne 'AMD64' -and $arch -ne 'ARM64') { throw "Fledge has no release for $arch; build from source: https://github.com/$repo" }
if ($arch -eq 'ARM64') {
    $name = 'fledge-aarch64-pc-windows-gnullvm'
    $machine = 0xaa64
} else {
    $name = 'fledge-x86_64-pc-windows-gnu'
    $machine = 0x8664
}

if ($Archive) {
    $src = $Archive
} elseif ($Version -eq 'latest') {
    $src = "https://github.com/$repo/releases/latest/download/$name.zip"
} else {
    $tag = if ($Version.StartsWith('v')) { $Version } else { "v$Version" }
    $src = "https://github.com/$repo/releases/download/$tag/$name.zip"
}
Write-Host "Fledge: $name from $src"

$tmp = Join-Path ([IO.Path]::GetTempPath()) ("fledge-" + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $tmp | Out-Null
try {
    $zip = Join-Path $tmp 'fledge.zip'
    $sumFile = Join-Path $tmp 'sum'
    if ($src -match '^(https?|file)://') {
        Invoke-WebRequest -UseBasicParsing -Uri $src -OutFile $zip
        if (-not $env:FLEDGE_INSTALL_SHA256) { Invoke-WebRequest -UseBasicParsing -Uri "$src.sha256" -OutFile $sumFile }
    } else {
        if (-not (Test-Path $src)) { throw "no file $src" }
        Copy-Item $src $zip
        if (-not $env:FLEDGE_INSTALL_SHA256) {
            if (-not (Test-Path "$src.sha256")) { throw "no checksum $src.sha256 (or set FLEDGE_INSTALL_SHA256)" }
            Copy-Item "$src.sha256" $sumFile
        }
    }
    $want = if ($env:FLEDGE_INSTALL_SHA256) { $env:FLEDGE_INSTALL_SHA256 } else { ((Get-Content $sumFile -Raw).Trim() -split '\s+')[0] }
    $got = (Get-FileHash -Algorithm SHA256 $zip).Hash
    if ($got.ToLower() -ne $want.ToLower()) { throw "checksum mismatch: expected $want, got $got" }

    $x = Join-Path $tmp 'x'
    Expand-Archive -Path $zip -DestinationPath $x
    $exe = Get-ChildItem -Path $x -Recurse -Filter 'fledge.exe' | Select-Object -First 1
    if (-not $exe) { throw 'the archive has no fledge.exe' }
    # Do this before replacing an older installation. Running --version alone
    # would silently accept an emulated x64 executable on Windows ARM64.
    $reader = [IO.BinaryReader]::new([IO.File]::OpenRead($exe.FullName))
    try {
        if ($reader.ReadUInt16() -ne 0x5a4d) { throw 'invalid DOS header' }
        $reader.BaseStream.Position = 0x3c
        $reader.BaseStream.Position = $reader.ReadUInt32()
        if ($reader.ReadUInt32() -ne 0x4550) { throw 'invalid PE header' }
        if ($reader.ReadUInt16() -ne $machine) { throw "fledge.exe is not native $arch" }
    } finally {
        $reader.Dispose()
    }
    $bin = Join-Path $Prefix 'bin'
    $doc = Join-Path $Prefix 'share\doc\fledge'
    New-Item -ItemType Directory -Force -Path $bin, $doc | Out-Null
    $dest = Join-Path $bin 'fledge.exe'
    # a running fledge.exe cannot be overwritten, but it can be renamed
    if (Test-Path $dest) {
        $old = "$dest.old"
        Remove-Item -Force $old -ErrorAction SilentlyContinue
        Move-Item -Force $dest $old
        Remove-Item -Force $old -ErrorAction SilentlyContinue
    }
    Copy-Item $exe.FullName $dest
    foreach ($f in 'LICENSE', 'THIRD-PARTY-NOTICES', 'README.md', 'CHANGELOG.md') {
        $p = Join-Path $exe.DirectoryName $f
        if (Test-Path $p) { Copy-Item $p $doc }
    }
    $v = & $dest --version
    Write-Host "Installed $v to $dest"
} finally {
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
}

if ($arch -eq 'ARM64') {
    if (-not (Get-Command aarch64-w64-mingw32-clang -ErrorAction SilentlyContinue)) {
        Write-Host 'Note: fledge build needs MSYS2 CLANGARM64 (pacman -S mingw-w64-clang-aarch64-clang mingw-w64-clang-aarch64-gcc-compat) with clangarm64\bin on PATH.'
    }
} elseif (-not (Get-Command gcc -ErrorAction SilentlyContinue)) {
    Write-Host 'Note: fledge build needs MinGW-w64 gcc on PATH (MSYS2: pacman -S mingw-w64-ucrt-x86_64-gcc, or winlibs.com).'
}
$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
$parts = if ($userPath) { $userPath -split ';' } else { @() }
if ($parts -notcontains $bin) {
    if ($env:FLEDGE_NO_MODIFY_PATH -eq '1') {
        Write-Host "Add $bin to your PATH."
    } else {
        [Environment]::SetEnvironmentVariable('Path', (($parts + $bin) -join ';').Trim(';'), 'User')
        Write-Host "Added $bin to your user PATH; open a new terminal to use fledge."
    }
}
if (($env:Path -split ';') -notcontains $bin) { $env:Path = "$bin;$env:Path" }
