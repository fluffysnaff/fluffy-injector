<#
.SYNOPSIS
Fast local dev verification loop for Fluffy Injector.

.DESCRIPTION
Auto-detects lld-link.exe (on PATH or in C:\Program Files\LLVM\bin) and sets
CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER for the duration of the run while
falling back cleanly to MSVC link.exe on machines without LLVM.

By default runs `cargo test --workspace --lib --bins` (skipping empty doc-test
compilation). Pass -Check for a link-free typecheck, or combine with -Clippy,
-Preview, -SnapshotDir, and -FastRelease.
#>
[CmdletBinding()]
param(
    [switch]$Check,
    [switch]$Clippy,
    [switch]$DenyWarnings,
    [switch]$Preview,
    [string]$SnapshotDir,
    [switch]$FastRelease,
    [switch]$NoTest,
    [switch]$NoLld
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $PSScriptRoot
Push-Location $repoRoot

$linkerEnvName = 'CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER'
$hadPriorLinker = Test-Path "Env:$linkerEnvName"
$priorLinker = if ($hadPriorLinker) { (Get-Item "Env:$linkerEnvName").Value } else { $null }

$targetDirEnvName = 'CARGO_TARGET_DIR'
$hadPriorTargetDir = Test-Path "Env:$targetDirEnvName"
$priorTargetDir = if ($hadPriorTargetDir) { (Get-Item "Env:$targetDirEnvName").Value } else { $null }

function Resolve-LldLink {
    $cmd = Get-Command lld-link.exe -ErrorAction SilentlyContinue
    if ($cmd) {
        return $cmd.Source
    }
    $defaultLlvm = 'C:\Program Files\LLVM\bin\lld-link.exe'
    if (Test-Path -LiteralPath $defaultLlvm) {
        return $defaultLlvm
    }
    return $null
}

function Invoke-Step {
    param(
        [Parameter(Mandatory)][string]$Name,
        [Parameter(Mandatory)][string[]]$CargoArgs
    )
    Write-Host "==> $Name (cargo $($CargoArgs -join ' '))" -ForegroundColor Cyan
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $prevEap = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        & cargo @CargoArgs
        $code = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $prevEap
    }
    $sw.Stop()
    if ($code -ne 0) {
        Write-Host ("FAIL: {0} ({1:N2}s, exit {2})" -f $Name, $sw.Elapsed.TotalSeconds, $code) -ForegroundColor Red
        exit $code
    }
    Write-Host ("OK: {0} ({1:N2}s)" -f $Name, $sw.Elapsed.TotalSeconds) -ForegroundColor Green
}

try {
    $total = [System.Diagnostics.Stopwatch]::StartNew()

    if (-not $NoLld) {
        if ($hadPriorLinker) {
            Write-Host "Linker: $priorLinker (from environment)" -ForegroundColor DarkGray
        } else {
            $lld = Resolve-LldLink
            if ($lld) {
                Set-Item -Path "Env:$linkerEnvName" -Value $lld
                # Isolate lld-link artifacts in target\lld so alternating between
                # dev-check.ps1 and plain cargo (MSVC link.exe) never invalidates
                # Cargo's dependency fingerprints in target\.
                if (-not $hadPriorTargetDir) {
                    $lldTargetDir = Join-Path $repoRoot 'target\lld'
                    Set-Item -Path "Env:$targetDirEnvName" -Value $lldTargetDir
                }
                $activeTargetDir = (Get-Item "Env:$targetDirEnvName").Value
                Write-Host "Linker: $lld (target dir: $activeTargetDir)" -ForegroundColor DarkGray
            } else {
                Write-Host "Linker: default MSVC link.exe (lld-link.exe not found)" -ForegroundColor DarkGray
            }
        }
    } else {
        if ($hadPriorLinker) {
            Remove-Item "Env:$linkerEnvName"
        }
        Write-Host "Linker: default MSVC link.exe (-NoLld)" -ForegroundColor DarkGray
    }

    if ($Check) {
        Invoke-Step -Name 'Workspace check' -CargoArgs @('check', '--workspace', '--all-targets')
    } elseif (-not $NoTest) {
        Invoke-Step -Name 'Workspace unit tests' -CargoArgs @('test', '--workspace', '--lib', '--bins')
    }

    if ($Clippy -or $DenyWarnings) {
        $clippyArgs = @('clippy', '--workspace', '--all-targets')
        if ($DenyWarnings) {
            $clippyArgs += @('--', '-D', 'warnings')
        }
        Invoke-Step -Name 'Workspace clippy' -CargoArgs $clippyArgs
    }

    if ($Preview) {
        Invoke-Step -Name 'UI preview build' -CargoArgs @('build', '-p', 'fluffy-ui', '--example', 'preview')
    }

    if ($SnapshotDir) {
        Invoke-Step -Name 'UI headless snapshots' -CargoArgs @('run', '-p', 'fluffy-ui', '--example', 'preview', '--', '--snapshot', $SnapshotDir)
    }

    if ($FastRelease) {
        Invoke-Step -Name 'Fast-release build' -CargoArgs @('build', '--profile', 'fast-release')
    }

    $total.Stop()
    Write-Host ("All checks passed in {0:N2}s." -f $total.Elapsed.TotalSeconds) -ForegroundColor Green
} finally {
    if ($hadPriorLinker) {
        Set-Item -Path "Env:$linkerEnvName" -Value $priorLinker
    } elseif (Test-Path "Env:$linkerEnvName") {
        Remove-Item "Env:$linkerEnvName"
    }
    if ($hadPriorTargetDir) {
        Set-Item -Path "Env:$targetDirEnvName" -Value $priorTargetDir
    } elseif (Test-Path "Env:$targetDirEnvName") {
        Remove-Item "Env:$targetDirEnvName"
    }
    Pop-Location
}
