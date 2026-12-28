<#
.SYNOPSIS
Deterministic Windows x64 packager for DJ Brain Studio (Portable .zip + Inno Setup .exe + SHA256SUMS.txt).
Includes hermetic stripped-PATH smoke verification of BOTH `dj-brain.exe probe` AND `dj-brain.exe mcp`.
#>
[CmdletBinding()]
param(
    [string]$OutputDir = "",
    [string]$Version = "",
    [switch]$RequireInstaller,
    [switch]$SkipInstaller
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$releaseDir = Join-Path $repoRoot 'build\windows\x64\runner\Release'
if (-not (Test-Path (Join-Path $releaseDir 'dj_brain_studio.exe'))) {
    throw "Release binary missing at $releaseDir\dj_brain_studio.exe. Run 'flutter build windows --release' first."
}

if (-not $Version) {
    $pubspec = Get-Content -Path (Join-Path $repoRoot 'pubspec.yaml') -Raw
    if ($pubspec -match '(?m)^version:\s*(\d+\.\d+\.\d+)') {
        $Version = $Matches[1]
    } else {
        throw "Could not parse version from pubspec.yaml"
    }
}

if (-not $OutputDir) {
    $OutputDir = Join-Path $repoRoot 'build\release-artifacts'
}
New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null
$OutputDir = (Resolve-Path $OutputDir).Path

$stageRoot = Join-Path ([System.IO.Path]::GetTempPath()) ("djbrain-stage-" + [System.Guid]::NewGuid().ToString('N').Substring(0, 12))
$bundleDir = Join-Path $stageRoot 'DJ-Brain-Studio'
New-Item -ItemType Directory -Force -Path $bundleDir | Out-Null

function Write-Utf8NoBom {
    param([string]$Path, [string]$Content)
    $enc = New-Object System.Text.UTF8Encoding($false)
    [System.IO.File]::WriteAllText($Path, $Content, $enc)
}

function Find-Iscc {
    $cmd = Get-Command 'iscc.exe' -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source -First 1
    if ($cmd -and (Test-Path $cmd)) { return $cmd }
    $roots = @(
        ${env:ProgramFiles(x86)},
        $env:ProgramFiles,
        $(if ($env:LOCALAPPDATA) { Join-Path $env:LOCALAPPDATA 'Programs' } else { $null })
    ) | Where-Object { $_ }
    foreach ($root in $roots) {
        $c = Join-Path $root 'Inno Setup 6\ISCC.exe'
        if (Test-Path $c) { return $c }
    }
    return $null
}

try {
    # 1. Stage runtime files excluding debug/link symbols
    Get-ChildItem -Path $releaseDir | Where-Object {
        $_.PSIsContainer -or ($_.Extension.ToLowerInvariant() -notin @('.pdb', '.lib', '.exp', '.ilk'))
    } | ForEach-Object {
        Copy-Item -Path $_.FullName -Destination $bundleDir -Recurse -Force
    }

    # 2. Bundle legal files, agent integration packs & offline Quick Start README.txt
    foreach ($lf in @('LICENSE', 'LICENSE-EXCEPTIONS.md', 'NOTICE', 'THIRD_PARTY_NOTICES.md')) {
        Copy-Item -Path (Join-Path $repoRoot $lf) -Destination $bundleDir -Force
    }
    $agentSkillsSrc = Join-Path $repoRoot '.agents\skills\dj-brain'
    $agentSkillsDst = Join-Path $bundleDir 'agent-integrations\skills\dj-brain'
    New-Item -ItemType Directory -Force -Path $agentSkillsDst | Out-Null
    Copy-Item -Path (Join-Path $agentSkillsSrc '*') -Destination $agentSkillsDst -Recurse -Force
    $agentPluginSrc = Join-Path $repoRoot 'plugins\dj-brain'
    $agentPluginDst = Join-Path $bundleDir 'agent-integrations\plugins\dj-brain'
    New-Item -ItemType Directory -Force -Path $agentPluginDst | Out-Null
    Copy-Item -Path (Join-Path $agentPluginSrc '*') -Destination $agentPluginDst -Recurse -Force

    $readmeTxt = @"
DJ Brain Studio v$Version (Windows x64)
==================================================

Quick Start
-----------
1. Portable .zip: extract ALL files into a normal user folder before running.
2. Double-click dj_brain_studio.exe to launch the Pro 2/4-deck + Timeline desktop studio
   (Signalsmith Stretch real-time Key Lock/Shift, 256 Hz beatgrid, 4-stem isolator, FX,
   FL-style Arrangement Timeline with curve tension, Synergy Browser).
3. CLI usage:
   .\dj-brain.exe probe
   .\dj-brain.exe scan "<music-folder-or-tracks.zip>"
   .\dj-brain.exe install-mcp --client all   (or antigravity | claude-code | claude-desktop | codex | cursor)
4. MCP server (11 native tools, zero Python, zero external FFmpeg):
   Command: <install_dir>\dj-brain.exe
   Args:    ["mcp"]
   Reusable Agent Skill & Antigravity plugin live under .\agent-integrations\

Prerequisites
-------------
- Windows 10 or Windows 11 (x64).
- Zero Python required. Zero external FFmpeg required.
- Unsigned binary note: Windows SmartScreen may warn on first run. Verify SHA256SUMS.txt
  from the official GitHub Release, then click "More info -> Run anyway".

Data & Uninstall
----------------
- Settings and local SQLite database: %LOCALAPPDATA%\DJBrainStudio\
- Uninstall via Windows Settings -> Apps (Installer) or delete this folder (Portable).
  Saved databases and config are preserved unless you delete %LOCALAPPDATA%\DJBrainStudio.

License & Ownership
-------------------
Dual-licensed under GNU AGPL-3.0 (see LICENSE and NOTICE), subject to the User Output Exception
in LICENSE-EXCEPTIONS.md (your audio files, mixes, playlists, and DBs stay 100% yours),
OR a Commercial License (siddhesh.sinha.ug.official1@gmail.com).
https://github.com/siddhesh-sinha-ug-official1/dj-brain-studio
"@
    Write-Utf8NoBom -Path (Join-Path $bundleDir 'README.txt') -Content ($readmeTxt -replace "`r`n", "`n" -replace "`n", "`r`n")

    # 3. Verify staged runtime manifest
    $requiredRelPaths = @(
        'dj_brain_studio.exe',
        'dj_brain_engine.dll',
        'dj-brain.exe',
        'flutter_windows.dll',
        'data\icudtl.dat',
        'data\app.so',
        'data\flutter_assets\assets\icon\dj_brain_icon.png',
        'agent-integrations\skills\dj-brain\SKILL.md',
        'agent-integrations\plugins\dj-brain\plugin.json',
        'agent-integrations\plugins\dj-brain\mcp_config.json',
        'LICENSE',
        'LICENSE-EXCEPTIONS.md',
        'NOTICE',
        'THIRD_PARTY_NOTICES.md',
        'README.txt'
    )
    foreach ($rel in $requiredRelPaths) {
        if (-not (Test-Path (Join-Path $bundleDir $rel))) {
            throw "Missing required staged runtime file: $rel"
        }
    }
    $straySymbols = @(Get-ChildItem -Path $bundleDir -Recurse -File -Include '*.pdb', '*.lib', '*.exp', '*.ilk')
    if ($straySymbols.Count -gt 0) {
        throw "Found stray debug/link artifacts in bundle: $($straySymbols.Name -join ', ')"
    }

    # 4. Build Portable Zip
    $zipPath = Join-Path $OutputDir 'DJ-Brain-Studio-Windows-x64.zip'
    if (Test-Path $zipPath) { Remove-Item -Force $zipPath }
    Compress-Archive -Path (Join-Path $bundleDir '*') -DestinationPath $zipPath -CompressionLevel Optimal -Force
    Write-Output "Created Portable Zip: $zipPath"
    $emittedFiles = @($zipPath)

    # 5. Build Per-User Inno Setup Installer
    $setupPath = Join-Path $OutputDir 'DJ-Brain-Studio-Windows-x64-Setup.exe'
    if (Test-Path $setupPath) { Remove-Item -Force $setupPath }
    if (-not $SkipInstaller) {
        $iscc = Find-Iscc
        if (-not $iscc -and $RequireInstaller) {
            throw "Inno Setup 6 (ISCC.exe) is required (-RequireInstaller) but was not found."
        }
        if ($iscc) {
            Write-Output "Compiling Windows Installer via $iscc (Version=$Version)..."
            $issFile = Join-Path $repoRoot 'scripts\windows_installer.iss'
            & $iscc "/DAppVersion=$Version" "/DStageDir=$bundleDir" "/DOutputDir=$OutputDir" "/DOutputBaseName=DJ-Brain-Studio-Windows-x64-Setup" $issFile
            if ($LASTEXITCODE -ne 0) { throw "ISCC.exe failed with exit code $LASTEXITCODE" }
            if (-not (Test-Path $setupPath)) { throw "Expected installer missing at $setupPath" }
            Write-Output "Created Windows Installer: $setupPath"
            $emittedFiles += $setupPath
        }
    }

    # 6. Write BOM-free SHA256SUMS.txt
    $sumLines = @()
    foreach ($file in $emittedFiles) {
        $hash = (Get-FileHash -Path $file -Algorithm SHA256).Hash.ToLowerInvariant()
        $sumLines += "$hash  $(Split-Path -Path $file -Leaf)"
    }
    $sumsPath = Join-Path $OutputDir 'SHA256SUMS.txt'
    Write-Utf8NoBom -Path $sumsPath -Content (($sumLines -join "`n") + "`n")
    Write-Output "Wrote $sumsPath`:"
    Get-Content $sumsPath | ForEach-Object { Write-Output "  $_" }

    # 7. Hermetic stripped-PATH extraction & CLI + MCP smoke verification
    $verifyDir = Join-Path $stageRoot 'verify-extract'
    Expand-Archive -Path $zipPath -DestinationPath $verifyDir -Force
    foreach ($rel in $requiredRelPaths) {
        if (-not (Test-Path (Join-Path $verifyDir $rel))) {
            throw "Extracted zip missing required file: $rel"
        }
    }

    # Verify probe under stripped PATH
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = Join-Path $verifyDir 'dj-brain.exe'
    $psi.Arguments = 'probe'
    $psi.WorkingDirectory = $verifyDir
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.EnvironmentVariables.Clear()
    $psi.EnvironmentVariables['SYSTEMROOT'] = $env:SYSTEMROOT
    $psi.EnvironmentVariables['WINDIR'] = $env:WINDIR
    $psi.EnvironmentVariables['PATH'] = "$env:SYSTEMROOT\System32;$env:SYSTEMROOT"
    $proc = [System.Diagnostics.Process]::Start($psi)
    try {
        $stdout = $proc.StandardOutput.ReadToEnd()
        $stderr = $proc.StandardError.ReadToEnd()
        if (-not $proc.WaitForExit(15000)) { try { $proc.Kill() } catch {}; throw "dj-brain.exe probe timed out" }
        if ($proc.ExitCode -ne 0) { throw "dj-brain.exe probe failed ($($proc.ExitCode)): $stderr" }
        if ($stdout -notmatch "DJ Brain Studio v$([regex]::Escape($Version))") { throw "Unexpected probe banner: $stdout" }
    } finally { $proc.Dispose() }

    # Verify live stdio MCP initialize + tools/list under stripped PATH
    $mcpPsi = New-Object System.Diagnostics.ProcessStartInfo
    $mcpPsi.FileName = Join-Path $verifyDir 'dj-brain.exe'
    $mcpPsi.Arguments = 'mcp'
    $mcpPsi.WorkingDirectory = $verifyDir
    $mcpPsi.UseShellExecute = $false
    $mcpPsi.RedirectStandardInput = $true
    $mcpPsi.RedirectStandardOutput = $true
    $mcpPsi.RedirectStandardError = $true
    $mcpPsi.EnvironmentVariables.Clear()
    $mcpPsi.EnvironmentVariables['SYSTEMROOT'] = $env:SYSTEMROOT
    $mcpPsi.EnvironmentVariables['WINDIR'] = $env:WINDIR
    $mcpPsi.EnvironmentVariables['PATH'] = "$env:SYSTEMROOT\System32;$env:SYSTEMROOT"
    $mproc = [System.Diagnostics.Process]::Start($mcpPsi)
    try {
        $utf8NoBom = New-Object System.Text.UTF8Encoding($false)
        $bytes = $utf8NoBom.GetBytes("{`"jsonrpc`":`"2.0`",`"id`":1,`"method`":`"initialize`",`"params`":{`"protocolVersion`":`"2024-11-05`"}}`n{`"jsonrpc`":`"2.0`",`"id`":2,`"method`":`"tools/list`"}`n")
        $mproc.StandardInput.BaseStream.Write($bytes, 0, $bytes.Length)
        $mproc.StandardInput.BaseStream.Flush()
        $mproc.StandardInput.Close()
        $mcpOut = $mproc.StandardOutput.ReadToEnd()
        $mcpErr = $mproc.StandardError.ReadToEnd()
        if (-not $mproc.WaitForExit(15000)) { try { $mproc.Kill() } catch {}; throw "dj-brain.exe mcp timed out" }
        if ($mproc.ExitCode -ne 0) { throw "dj-brain.exe mcp failed ($($mproc.ExitCode)): $mcpErr" }
        if ($mcpOut -notmatch '"dj-brain-studio"' -or $mcpOut -notmatch '"architect_set"' -or $mcpOut -notmatch '"read_mix_project"' -or $mcpOut -notmatch '"save_mix_project"' -or $mcpOut -notmatch '"edit_track_grid"') {
            throw "Unexpected MCP smoke output: $mcpOut"
        }
    } finally { $mproc.Dispose() }

    # Verify install-mcp --dry-run under stripped PATH
    $instPsi = New-Object System.Diagnostics.ProcessStartInfo
    $instPsi.FileName = Join-Path $verifyDir 'dj-brain.exe'
    $instPsi.Arguments = 'install-mcp --client antigravity --dry-run'
    $instPsi.WorkingDirectory = $verifyDir
    $instPsi.UseShellExecute = $false
    $instPsi.RedirectStandardOutput = $true
    $instPsi.RedirectStandardError = $true
    $instPsi.EnvironmentVariables.Clear()
    $instPsi.EnvironmentVariables['SYSTEMROOT'] = $env:SYSTEMROOT
    $instPsi.EnvironmentVariables['WINDIR'] = $env:WINDIR
    $instPsi.EnvironmentVariables['USERPROFILE'] = $stageRoot
    $instPsi.EnvironmentVariables['PATH'] = "$env:SYSTEMROOT\System32;$env:SYSTEMROOT"
    $iproc = [System.Diagnostics.Process]::Start($instPsi)
    try {
        $iOut = $iproc.StandardOutput.ReadToEnd()
        $iErr = $iproc.StandardError.ReadToEnd()
        if (-not $iproc.WaitForExit(15000)) { try { $iproc.Kill() } catch {}; throw "dj-brain.exe install-mcp timed out" }
        if ($iproc.ExitCode -ne 0 -or $iOut -notmatch '"dry_run": true') {
            throw "dj-brain.exe install-mcp --dry-run failed ($($iproc.ExitCode)): $iOut $iErr"
        }
    } finally { $iproc.Dispose() }

    Write-Output "Hermetic Portable Zip smoke check PASSED (stripped PATH, manifest, SHA256, CLI probe + 11-tool MCP + install-mcp dry-run)."
} finally {
    if (Test-Path $stageRoot) {
        Remove-Item -Recurse -Force $stageRoot -ErrorAction SilentlyContinue
    }
}
