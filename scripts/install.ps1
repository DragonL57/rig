#Requires -Version 5.1
# Installs the rig binary from a GitHub release, the Windows counterpart to scripts/install.sh:
#
#   irm https://raw.githubusercontent.com/DragonL57/rig/main/scripts/install.ps1 | iex
#
# Environment:
#   RIG_VERSION      a release such as 0.2.3 (default: the latest)
#   RIG_INSTALL_DIR  where rig.exe goes (default: $HOME\.local\bin)
#
# The work lives in a function: `irm ... | iex` runs in the caller's session, so its preferences
# must be given back, and a failure must throw, never `exit` (which closes the caller's terminal).
function Install-Rig {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue' # PS 5.1's progress bar slows downloads sharply.

    $repo = 'DragonL57/rig'
    $archive = 'rig-cli-x86_64-pc-windows-msvc.tar.gz'
    $installDir = if ($env:RIG_INSTALL_DIR) { $env:RIG_INSTALL_DIR } else { Join-Path $HOME '.local\bin' }
    $version = if ($env:RIG_VERSION) { $env:RIG_VERSION -replace '^v', '' } else { '' }

    # 32-bit PowerShell on 64-bit Windows reports x86 in PROCESSOR_ARCHITECTURE and AMD64 in
    # PROCESSOR_ARCHITEW6432; either way, only an x64 machine can run this build.
    $arch = $env:PROCESSOR_ARCHITEW6432
    if (-not $arch) { $arch = $env:PROCESSOR_ARCHITECTURE }
    if ($arch -ne 'AMD64') {
        throw "rig install: no Windows build for $arch; rig ships for Windows x64 only"
    }

    # GitHub requires TLS 1.2; Windows PowerShell 5.1 may default to TLS 1.0.
    [Net.ServicePointManager]::SecurityProtocol =
        [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    $base = if ($version) {
        "https://github.com/$repo/releases/download/v$version"
    } else {
        "https://github.com/$repo/releases/latest/download"
    }

    $tmp = Join-Path ([IO.Path]::GetTempPath()) ("rig-install-" + [guid]::NewGuid().ToString('N'))
    [void](New-Item -ItemType Directory -Path $tmp -Force)
    try {
        $archivePath = Join-Path $tmp $archive
        $sumsPath = Join-Path $tmp 'SHA256SUMS'
        $label = if ($version) { $version } else { 'latest' }
        Write-Host "Downloading $archive ($label)"
        Invoke-WebRequest -Uri "$base/$archive" -OutFile $archivePath -UseBasicParsing
        Invoke-WebRequest -Uri "$base/SHA256SUMS" -OutFile $sumsPath -UseBasicParsing

        # SHA256SUMS lines are "<hash>  <name>"; sha256sum on Windows may prefix the hash with '*'.
        $expected = $null
        foreach ($line in (Get-Content -LiteralPath $sumsPath)) {
            $parts = $line.Trim() -split '\s+', 2
            if ($parts.Length -eq 2 -and $parts[1].TrimStart('*') -eq $archive) {
                $expected = $parts[0].TrimStart('*')
                break
            }
        }
        if (-not $expected) { throw "rig install: SHA256SUMS lists no $archive" }
        $actual = (Get-FileHash -Algorithm SHA256 -LiteralPath $archivePath).Hash
        if ($actual -ine $expected) {
            throw "rig install: checksum mismatch for ${archive}: expected $expected, got $actual"
        }

        # Windows 10+'s built-in tar; unpack only the binary into the temp directory.
        tar.exe -xzf $archivePath -C $tmp rig.exe
        if ($LASTEXITCODE -ne 0) { throw "rig install: could not unpack $archive" }
        $new = Join-Path $tmp 'rig.exe'

        [void](New-Item -ItemType Directory -Path $installDir -Force)
        $binary = Join-Path $installDir 'rig.exe'
        $staged = Join-Path $installDir ('.rig.new.' + [guid]::NewGuid().ToString('N') + '.exe')
        Copy-Item -LiteralPath $new -Destination $staged -Force

        # A running executable cannot be overwritten or deleted on Windows, but it can be renamed
        # aside; keep the old name until the new binary is in place, then try to clean it up.
        $aside = $null
        if (Test-Path -LiteralPath $binary) {
            $aside = Join-Path $installDir ('.rig.old.' + [guid]::NewGuid().ToString('N') + '.exe')
            Move-Item -LiteralPath $binary -Destination $aside
        }
        try {
            Move-Item -LiteralPath $staged -Destination $binary
        } catch {
            if ($aside) { Move-Item -LiteralPath $aside -Destination $binary }
            throw
        }
        if ($aside) { Remove-Item -LiteralPath $aside -Force -ErrorAction SilentlyContinue }

        # User scope needs no admin; also update this session's PATH so rig works immediately.
        $same = { param($path) @($path -split ';' | Where-Object {
            $_ -and $_.TrimEnd('\') -ieq $installDir.TrimEnd('\')
        }).Count -gt 0 }
        $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
        $added = $false
        if (-not (& $same $userPath)) {
            $next = if ($userPath) { $userPath.TrimEnd(';') + ';' + $installDir } else { $installDir }
            [Environment]::SetEnvironmentVariable('Path', $next, 'User')
            $added = $true
        }
        if (-not (& $same $env:Path)) {
            $env:Path = $env:Path.TrimEnd(';') + ';' + $installDir
        }

        $shown = & $binary --version
        if ($LASTEXITCODE -ne 0) { throw 'rig install: rig.exe --version failed' }
        Write-Host "Installed $shown to $binary"
        if ($added) {
            Write-Host ''
            Write-Host "$installDir was added to your user PATH; open a new terminal to use it."
        }
        Write-Host ''
        Write-Host 'Next steps:'
        Write-Host '  rig           # a session: type /login to sign in (ChatGPT, OpenRouter or a key)'
        Write-Host '  rig doctor    # check the sign-ins and the models'
    } finally {
        Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
    }
}

Install-Rig
