# Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
# Local PolyAct installer for Windows.
[CmdletBinding(DefaultParameterSetName = 'Install')]
param(
    [Parameter(Position = 0, ParameterSetName = 'Install')]
    [string]$Package,
    [Parameter(ParameterSetName = 'Install')]
    [string]$Sha256,
    [Parameter(Mandatory, ParameterSetName = 'Release')]
    [switch]$Release,
    [Parameter(Mandatory, ParameterSetName = 'Rollback')]
    [switch]$Rollback,
    [string]$Prefix,
    [switch]$Help
)

$ErrorActionPreference = 'Stop'
$installer = Join-Path $PSScriptRoot 'polyact_installer.py'
$arguments = @('-I', '-B', $installer)
if ($Help) {
    $arguments += '--help'
} else {
    if ($Prefix) { $arguments += @('--prefix', $Prefix) }
    if ($Release) {
        $arguments += '--release'
    } elseif ($Rollback) {
        $arguments += '--rollback'
    } elseif ($Package) {
        if ($PSBoundParameters.ContainsKey('Sha256')) { $arguments += "--sha256=$Sha256" }
        $arguments += @('--', $Package)
    } else {
        throw 'Supply -Package <directory or archive>, -Release, -Rollback, or -Help.'
    }
}

# A launcher can exist without a registered interpreter (for example with
# uv). Check the version before installation and never retry a failed install.
foreach ($name in 'python.exe', 'py.exe') {
    $candidates = Get-Command $name -All -CommandType Application -ErrorAction SilentlyContinue
    foreach ($candidate in $candidates) {
        $exe = $candidate.Source
        if ($exe -like '*\Microsoft\WindowsApps\python.exe') { continue }
        $flags = @()
        if ($name -eq 'py.exe') { $flags += '-3' }
        try {
            & $exe @flags -I -B -c 'import sys; sys.exit(sys.version_info < (3, 9))' 2>$null
            if ($LASTEXITCODE -ne 0) { continue }
        } catch { continue }
        & $exe @flags @arguments
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        return
    }
}
throw 'Installing PolyAct requires Python 3.9 or newer on PATH or registered with py.exe.'
