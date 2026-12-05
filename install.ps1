# Forge Anything - install the prebuilt `forge-anything` CLI binary on Windows.
#
# Usage (PowerShell):
#   irm https://raw.githubusercontent.com/galyarderlabs/forge-anything/main/install.ps1 | iex
#
# Installs the matching prebuilt binary from the latest GitHub Release
# (or a specific version) into %LOCALAPPDATA%\forge-anything\bin,
# verifying its SHA256 checksum against the release's SHA256SUMS first.
#
# Parameters (for a saved copy run as .\install.ps1 -Version 4.11.0):
#   -Version <ver>    Install a specific version, e.g. 4.11.0 (default: latest).
#   -Prefix <dir>     Install directory (default: %LOCALAPPDATA%\forge-anything\bin).
#   -Help             Show this help and exit.
#
# The one-liner above pipes the script into iex, so it takes no arguments;
# set the environment variables instead, e.g.:
#   $env:FORGE_VERSION = '4.11.0'; irm https://raw.githubusercontent.com/galyarderlabs/forge-anything/main/install.ps1 | iex
#
# Environment variables (same effect as the parameters):
#   FORGE_VERSION       Version to install, e.g. 4.11.0 (default: latest).
#   FORGE_INSTALL_DIR   Install directory (default: %LOCALAPPDATA%\forge-anything\bin).
#   FORGE_RELEASE_BASE_URL
#                       Override the download base URL (used for testing).
#                       Default: https://github.com/galyarderlabs/forge-anything/releases/latest/download
#                       or .../releases/download/v<version> for a pinned version.
#
# Requires: PowerShell 5.1 or later. No Rust toolchain is needed.
# To build from source instead, see docs/QUICK_START.md.
#
# This script never changes your PATH. It prints the exact command to add
# the install folder when the folder is not already on your PATH.

param(
    [string]$Version = $env:FORGE_VERSION,
    [string]$Prefix = $env:FORGE_INSTALL_DIR,
    [Alias('h')][switch]$Help
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$Repo = 'galyarderlabs/forge-anything'
$Archive = 'forge-anything-x86_64-pc-windows-msvc.zip'
$Binary = 'forge-anything.exe'

function Say($Message) { Write-Host "forge-anything-install: $Message" }
function Fail($Message) {
    Write-Error "forge-anything-install: error: $Message"
    exit 1
}

function Show-Usage {
    @"
Usage: install.ps1 [-Version <ver>] [-Prefix <dir>] [-Help]

Install the prebuilt Forge Anything CLI (forge-anything) from GitHub Releases.

  -Version <ver>   Version to install, e.g. 4.11.0 (default: latest release).
  -Prefix <dir>    Install directory (default: %LOCALAPPDATA%\forge-anything\bin).
  -Help            Show this help and exit.

Environment variables FORGE_VERSION and FORGE_INSTALL_DIR do the same.
Example:
  irm https://raw.githubusercontent.com/galyarderlabs/forge-anything/main/install.ps1 | iex
  `$env:FORGE_VERSION = '4.11.0'; irm https://raw.githubusercontent.com/galyarderlabs/forge-anything/main/install.ps1 | iex
"@
}

if ($Help) {
    Show-Usage
    exit 0
}

# This installer only knows the Windows build; on Linux or macOS the
# shell installer is the right tool (install.sh at the repo root).
if ($PSVersionTable.PSVersion.Major -ge 6 -and -not $IsWindows) {
    Fail 'install.ps1 installs the Windows build; on Linux or macOS use install.sh instead'
}

if ([string]::IsNullOrWhiteSpace($Version)) {
    $Version = 'latest'
}

# Strip a leading "v" so both "4.11.0" and "v4.11.0" work.
if ($Version.StartsWith('v')) {
    $Version = $Version.Substring(1)
}

if ([string]::IsNullOrWhiteSpace($Prefix)) {
    if ([string]::IsNullOrWhiteSpace($env:LOCALAPPDATA)) {
        $Prefix = Join-Path $HOME '.local\bin'
    } else {
        $Prefix = Join-Path $env:LOCALAPPDATA 'forge-anything\bin'
    }
}
$Prefix = [Environment]::ExpandEnvironmentVariables($Prefix)
$Prefix = [System.IO.Path]::GetFullPath($Prefix)

# --- Resolve the download base URL ------------------------------------------
$BaseUrl = $env:FORGE_RELEASE_BASE_URL
if ([string]::IsNullOrWhiteSpace($BaseUrl)) {
    if ($Version -eq 'latest') {
        $BaseUrl = "https://github.com/$Repo/releases/latest/download"
    } else {
        $BaseUrl = "https://github.com/$Repo/releases/download/v$Version"
    }
}

Say "Installing forge-anything ($Version) for x86_64-pc-windows-msvc into $Prefix"

# Windows PowerShell 5.1 defaults to TLS 1.0; GitHub needs TLS 1.2.
if ($PSVersionTable.PSVersion.Major -lt 6) {
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
}

$TmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ('forge-anything-install-' + [System.Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $TmpDir | Out-Null

try {
    # --- Download archive + checksums ---------------------------------------
    $ZipPath = Join-Path $TmpDir $Archive
    $SumsPath = Join-Path $TmpDir 'SHA256SUMS'
    $WebParams = @{ ErrorAction = 'Stop' }
    if ($PSVersionTable.PSVersion.Major -lt 6) {
        # -UseBasicParsing only exists on Windows PowerShell 5.1; on
        # PowerShell 7 it is the only parsing mode and the switch is gone.
        $WebParams['UseBasicParsing'] = $true
    }

    Say "Downloading $BaseUrl/$Archive"
    Invoke-WebRequest @WebParams -Uri "$BaseUrl/$Archive" -OutFile $ZipPath
    Invoke-WebRequest @WebParams -Uri "$BaseUrl/SHA256SUMS" -OutFile $SumsPath

    # --- Verify the checksum -------------------------------------------------
    $Expected = $null
    foreach ($Line in (Get-Content -LiteralPath $SumsPath)) {
        if ($Line -match '^([0-9a-fA-F]{64})\s+\*?(.+?)\s*$') {
            if ($Matches[2] -eq $Archive) {
                $Expected = $Matches[1].ToLower()
                break
            }
        }
    }
    if ([string]::IsNullOrWhiteSpace($Expected)) {
        Fail "no checksum for $Archive in SHA256SUMS"
    }
    $Actual = (Get-FileHash -LiteralPath $ZipPath -Algorithm SHA256).Hash.ToLower()
    if ($Expected -ne $Actual) {
        Fail "checksum mismatch for $Archive (download may be corrupt or tampered with)"
    }
    Say 'Checksum verified (sha256)'

    # --- Extract and install --------------------------------------------------
    Expand-Archive -LiteralPath $ZipPath -DestinationPath $TmpDir -Force
    $ExtractedBinary = Join-Path $TmpDir $Binary
    if (-not (Test-Path -LiteralPath $ExtractedBinary)) {
        Fail "archive did not contain $Binary"
    }

    New-Item -ItemType Directory -Force -Path $Prefix | Out-Null
    $InstalledPath = Join-Path $Prefix $Binary
    Copy-Item -LiteralPath $ExtractedBinary -Destination $InstalledPath -Force

    $InstalledVersion = & $InstalledPath --version
    if ($LASTEXITCODE -ne 0) {
        Fail "$InstalledPath --version failed (exit code $LASTEXITCODE)"
    }
    Say "Installed $InstalledVersion to $InstalledPath"
}
finally {
    if (Test-Path -LiteralPath $TmpDir) {
        Remove-Item -LiteralPath $TmpDir -Recurse -Force
    }
}

$PathEntries = $env:Path -split ';'
if ($PathEntries -notcontains $Prefix) {
    Say "Note: $Prefix is not in your PATH. For this session:"
    Say "  `$env:Path = `"`$env:Path;$Prefix`""
    Say 'To add it permanently (new shells pick it up):'
    Say "  [Environment]::SetEnvironmentVariable('Path', `"`$env:Path;$Prefix`", 'User')"
}

@"

Next steps:
  forge-anything --help        Show the available commands
  forge-anything scaffold      Initialize a new Forge Anything project
  forge-anything --version     Show the installed version

Skills for your AI harness are installed separately:
  npx skills add galyarderlabs/forge-anything
"@
