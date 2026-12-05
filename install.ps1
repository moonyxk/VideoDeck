[CmdletBinding()]
param(
    [ValidateSet("Install", "Check")]
    [string]$Action = "Install",

    [string]$PackageId = "Gyan.FFmpeg",

    [string]$Source = "winget",

    [ValidateSet("User", "Machine")]
    [string]$Scope = "User",

    [ValidateRange(30, 3600)]
    [int]$TimeoutSeconds = 900,

    [switch]$Background,

    [switch]$Quiet,

    [switch]$Json,

    [switch]$Force,

    [string]$LogPath,

    [string]$StatusFile,

    [switch]$Worker
)

Set-StrictMode -Version 3.0
$ErrorActionPreference = "Stop"
$utf8 = New-Object System.Text.UTF8Encoding($false)
$OutputEncoding = $utf8
[Console]::OutputEncoding = $utf8

$stateRoot = Join-Path $env:LOCALAPPDATA "VideoDeck\ffmpeg"
if ([string]::IsNullOrWhiteSpace($LogPath)) {
    $LogPath = Join-Path $stateRoot "install.log"
}
if ([string]::IsNullOrWhiteSpace($StatusFile)) {
    $StatusFile = Join-Path $stateRoot "status.json"
}

foreach ($path in @($LogPath, $StatusFile)) {
    $directory = Split-Path -Parent $path
    if ($directory -and -not (Test-Path -LiteralPath $directory)) {
        New-Item -ItemType Directory -Path $directory -Force | Out-Null
    }
}

function Write-LogLine {
    param([string]$Message)

    $line = "[{0:u}] {1}`r`n" -f (Get-Date).ToUniversalTime(), $Message
    $encoding = New-Object System.Text.UTF8Encoding($false)
    [IO.File]::AppendAllText($LogPath, $line, $encoding)
}

function Get-ResultObject {
    param(
        [string]$State,
        [string]$Message,
        [int]$ExitCode = 0,
        [int]$ProcessId = 0,
        [string]$FfmpegPath = "",
        [string]$FfmpegVersion = ""
    )

    [ordered]@{
        timestamp = (Get-Date).ToUniversalTime().ToString("o")
        action = $Action
        packageId = $PackageId
        scope = $Scope.ToLowerInvariant()
        state = $State
        message = $Message
        exitCode = $ExitCode
        processId = $ProcessId
        ffmpegPath = $FfmpegPath
        ffmpegVersion = $FfmpegVersion
        logPath = $LogPath
        statusFile = $StatusFile
    }
}

function Write-StatusFile {
    param([System.Collections.IDictionary]$Result)

    $json = $Result | ConvertTo-Json -Compress -Depth 4
    $temporary = "$StatusFile.$([guid]::NewGuid().ToString('N')).tmp"
    $encoding = New-Object System.Text.UTF8Encoding($false)
    [IO.File]::WriteAllText($temporary, $json, $encoding)
    Move-Item -LiteralPath $temporary -Destination $StatusFile -Force
    $Result
}

function Refresh-ProcessPath {
    $machine = [Environment]::GetEnvironmentVariable("Path", "Machine")
    $user = [Environment]::GetEnvironmentVariable("Path", "User")
    $combined = @($machine, $user) | Where-Object { -not [string]::IsNullOrWhiteSpace($_) }
    if ($combined.Count -gt 0) {
        $env:Path = [string]::Join(";", $combined)
    }
}

function Find-Ffmpeg {
    Refresh-ProcessPath

    $command = Get-Command ffmpeg.exe -CommandType Application -ErrorAction SilentlyContinue |
        Select-Object -First 1
    if ($command) {
        return $command.Source
    }

    $packages = Join-Path $env:LOCALAPPDATA "Microsoft\WinGet\Packages"
    if (Test-Path -LiteralPath $packages) {
        $candidate = Get-ChildItem -Path $packages -Directory -Filter "Gyan.FFmpeg_*" -ErrorAction SilentlyContinue |
            Get-ChildItem -Recurse -File -Filter "ffmpeg.exe" -ErrorAction SilentlyContinue |
            Select-Object -First 1
        if ($candidate) {
            return $candidate.FullName
        }
    }

    return $null
}

function Get-FfmpegVersion {
    param([string]$Path)

    $line = & $Path -version 2>&1 | Select-Object -First 1
    if ($null -eq $line) {
        return ""
    }
    return $line.ToString()
}

function Quote-PowerShellLiteral {
    param([string]$Value)
    return "'" + $Value.Replace("'", "''") + "'"
}

function Start-BackgroundWorker {
    $invocation = @(
        "& $(Quote-PowerShellLiteral $PSCommandPath)"
        "-Worker"
        "-Action $(Quote-PowerShellLiteral $Action)"
        "-PackageId $(Quote-PowerShellLiteral $PackageId)"
        "-Source $(Quote-PowerShellLiteral $Source)"
        "-Scope $(Quote-PowerShellLiteral $Scope)"
        "-TimeoutSeconds $TimeoutSeconds"
        "-LogPath $(Quote-PowerShellLiteral $LogPath)"
        "-StatusFile $(Quote-PowerShellLiteral $StatusFile)"
        "-Quiet"
    )
    if ($Force) {
        $invocation += "-Force"
    }
    $encoded = [Convert]::ToBase64String(
        [Text.Encoding]::Unicode.GetBytes([string]::Join(" ", $invocation))
    )
    $powerShell = (Get-Process -Id $PID).Path
    $process = Start-Process -FilePath $powerShell -ArgumentList @(
        "-NoLogo",
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-EncodedCommand",
        $encoded
    ) -WindowStyle Hidden -PassThru

    $result = Get-ResultObject -State "started" -Message "FFmpeg-Installation läuft im Hintergrund" -ProcessId $process.Id
    Write-StatusFile $result | Out-Null
    Write-LogLine "background worker started with PID $($process.Id)"
    return $result
}

function Read-LastOutput {
    param([string[]]$Paths)

    $text = @()
    foreach ($path in $Paths) {
        if (Test-Path -LiteralPath $path) {
            $text += Get-Content -LiteralPath $path -Tail 20 -ErrorAction SilentlyContinue
        }
    }
    return ([string]::Join(" | ", $text)).Trim()
}

function Invoke-WingetInstall {
    $winget = Get-Command winget.exe -CommandType Application -ErrorAction SilentlyContinue |
        Select-Object -First 1
    if (-not $winget) {
        throw "winget.exe wurde nicht gefunden. Installiere App Installer aus dem Microsoft Store."
    }

    $arguments = @(
        "install",
        "--id", $PackageId,
        "--exact",
        "--source", $Source,
        "--scope", $Scope.ToLowerInvariant(),
        "--silent",
        "--accept-package-agreements",
        "--accept-source-agreements",
        "--disable-interactivity"
    )
    if ($Force) {
        $arguments += "--force"
    }

    $stdout = Join-Path $stateRoot "winget.stdout.txt"
    $stderr = Join-Path $stateRoot "winget.stderr.txt"
    Remove-Item -LiteralPath $stdout, $stderr -Force -ErrorAction SilentlyContinue
    Write-LogLine "running: $($winget.Source) $([string]::Join(' ', $arguments))"

    $process = Start-Process -FilePath $winget.Source -ArgumentList $arguments `
        -RedirectStandardOutput $stdout -RedirectStandardError $stderr `
        -WindowStyle Hidden -PassThru
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    while (-not $process.HasExited -and (Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 500
        $process.Refresh()
    }
    if (-not $process.HasExited) {
        Stop-Process -Id $process.Id -Force
        throw "winget überschritt das Timeout von $TimeoutSeconds Sekunden."
    }
    $process.WaitForExit()
    $details = Read-LastOutput @($stdout, $stderr)
    if ($details) {
        Write-LogLine "winget output: $details"
    }
    if ($process.ExitCode -ne 0) {
        if ([string]::IsNullOrWhiteSpace($details)) {
            $details = "winget lieferte keinen weiteren Fehlertext"
        }
        throw "winget beendete sich mit Code $($process.ExitCode): $details"
    }
}

function Invoke-Operation {
    Write-StatusFile (Get-ResultObject -State "running" -Message "FFmpeg wird geprüft") | Out-Null

    try {
        $ffmpegPath = Find-Ffmpeg
        if ($Action -eq "Check") {
            if ($ffmpegPath) {
                $version = Get-FfmpegVersion $ffmpegPath
                return Write-StatusFile (Get-ResultObject `
                    -State "available" `
                    -Message "FFmpeg ist verfügbar" `
                    -FfmpegPath $ffmpegPath `
                    -FfmpegVersion $version)
            }
            return Write-StatusFile (Get-ResultObject `
                -State "missing" `
                -Message "FFmpeg ist nicht installiert oder nicht im PATH" `
                -ExitCode 3)
        }

        if ($ffmpegPath -and -not $Force) {
            $version = Get-FfmpegVersion $ffmpegPath
            return Write-StatusFile (Get-ResultObject `
                -State "already-installed" `
                -Message "FFmpeg ist bereits installiert" `
                -FfmpegPath $ffmpegPath `
                -FfmpegVersion $version)
        }

        Write-StatusFile (Get-ResultObject `
            -State "installing" `
            -Message "winget installiert $PackageId") | Out-Null
        Invoke-WingetInstall
        Refresh-ProcessPath
        $ffmpegPath = Find-Ffmpeg
        if (-not $ffmpegPath) {
            throw "winget meldete Erfolg, FFmpeg wurde aber nicht gefunden."
        }
        $version = Get-FfmpegVersion $ffmpegPath
        Write-LogLine "installation completed: $ffmpegPath"
        return Write-StatusFile (Get-ResultObject `
            -State "completed" `
            -Message "FFmpeg wurde installiert" `
            -FfmpegPath $ffmpegPath `
            -FfmpegVersion $version)
    }
    catch {
        Write-LogLine "failed: $($_.Exception.Message)"
        return Write-StatusFile (Get-ResultObject `
            -State "failed" `
            -Message $_.Exception.Message `
            -ExitCode 1)
    }
}

if ($Background -and -not $Worker) {
    try {
        $result = Start-BackgroundWorker
        if ($Json) {
            $result | ConvertTo-Json -Compress -Depth 4
        }
        elseif (-not $Quiet) {
            "$($result.message). Status: $($result.statusFile)"
        }
        exit 0
    }
    catch {
        $result = Write-StatusFile (Get-ResultObject `
            -State "failed" `
            -Message $_.Exception.Message `
            -ExitCode 1)
        if ($Json) {
            $result | ConvertTo-Json -Compress -Depth 4
        }
        elseif (-not $Quiet) {
            Write-Error $result.message
        }
        exit 1
    }
}

$result = Invoke-Operation
if ($Json) {
    $result | ConvertTo-Json -Compress -Depth 4
}
elseif (-not $Quiet) {
    "$($result.message)"
}
exit $result.exitCode
