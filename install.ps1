# Install the released knalr executable in the current user's bin directory.
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    $version = '0.3.0'
    $expected = 'aba9288ccf2ff7e680d986ec3e9bb17369cffaca182b71c47e3d73292a2e12df'
    if ($env:OS -ne 'Windows_NT' -or 'AMD64' -notin @($env:PROCESSOR_ARCHITECTURE, $env:PROCESSOR_ARCHITEW6432)) {
        throw 'This installer requires x86-64 Windows. Use install.sh on Linux or macOS.'
    }

    $bin = $env:KNALR_INSTALL_DIR
    if (!$bin) { $bin = Join-Path $env:LOCALAPPDATA 'knalr\bin' }
    $bin = [IO.Directory]::CreateDirectory($bin).FullName
    $exe = Join-Path $bin 'knalr.exe'
    if (Test-Path -LiteralPath $exe) {
        if ((Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash -ne $expected) {
            throw "A different file exists at $exe. Move it or set KNALR_INSTALL_DIR."
        }
    } else {
        $temp = Join-Path $bin ([IO.Path]::GetRandomFileName())
        try {
            $url = "https://github.com/lukakoning/knalr/releases/download/v$version/knalr-windows-x86_64.exe"
            Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $temp
            if ((Get-FileHash -LiteralPath $temp -Algorithm SHA256).Hash -ne $expected) {
                throw 'SHA-256 mismatch for knalr.exe. Installation stopped.'
            }
            [IO.File]::Move($temp, $exe)
        } finally {
            if (Test-Path -LiteralPath $temp) { Remove-Item -LiteralPath $temp }
        }
    }

    & $exe --version
    if ($LASTEXITCODE -ne 0) { throw "Could not run $exe." }
    Write-Output "Installed in $bin"
    if (($env:Path -split ';')[0] -ne $bin) {
        $env:Path = "$bin;$env:Path"
        Write-Output "To use knalr in future sessions, add $bin to your user PATH."
    }
}
