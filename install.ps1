# Install the released knalr executable in the current user's bin directory.
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    $version = '0.6.0'
    $expected = 'ada57521e9a9adb272782d974a8427685121efcb2cfc9de5f4ae3b248e1345b7'
    $previous = 'de393e7b5d02e888f237f34e4d45cb158e82d0326da3f52beb0f11ff5a4cd0cf'
    if ($env:OS -ne 'Windows_NT' -or 'AMD64' -notin @($env:PROCESSOR_ARCHITECTURE, $env:PROCESSOR_ARCHITEW6432)) {
        throw 'This installer requires x86-64 Windows. Use install.sh on Linux or macOS.'
    }

    $bin = $env:KNALR_INSTALL_DIR
    if (!$bin) { $bin = Join-Path $env:LOCALAPPDATA 'knalr\bin' }
    $bin = [IO.Directory]::CreateDirectory($bin).FullName
    $exe = Join-Path $bin 'knalr.exe'
    $current = $null
    if (Test-Path -LiteralPath $exe) {
        $item = Get-Item -LiteralPath $exe -Force
        if (!$item.PSIsContainer -and !($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            $current = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
        }
        if ($current -notin @($expected, $previous)) {
            throw "A different file exists at $exe. Move it or set KNALR_INSTALL_DIR."
        }
    }
    if ($current -ne $expected) {
        $temp = Join-Path $bin ([IO.Path]::GetRandomFileName() + '.exe')
        try {
            $url = "https://github.com/lukakoning/knalr/releases/download/v$version/knalr-windows-x86_64.exe"
            Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $temp
            if ((Get-FileHash -LiteralPath $temp -Algorithm SHA256).Hash -ne $expected) {
                throw 'SHA-256 mismatch for knalr.exe. Installation stopped.'
            }
            if ($current -eq $previous) {
                $null = & $temp --version
                if ($LASTEXITCODE -ne 0) { throw 'Could not run the new knalr.exe.' }
                if ((Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash -ne $previous) {
                    throw "File changed during installation at $exe."
                }
                [IO.File]::Replace($temp, $exe, "$temp.bak")
                Remove-Item -LiteralPath "$temp.bak"
            } else {
                [IO.File]::Move($temp, $exe)
            }
        } finally {
            if (Test-Path -LiteralPath $temp) { Remove-Item -LiteralPath $temp }
        }
    }

    & $exe --version
    if ($LASTEXITCODE -ne 0) { throw "Could not run $exe." }
    Write-Output "Installed in $bin"
    if ($bin.Contains(';')) {
        Write-Warning 'Windows PATH entries cannot contain semicolons. Choose a different KNALR_INSTALL_DIR.'
        return
    }
    $dirs = $env:Path -split ';' | ForEach-Object { $_.Trim().Trim('"').TrimEnd('\') }
    if ($dirs -notcontains $bin.TrimEnd('\')) {
        $env:Path = "$bin;$env:Path"
    }
    if ($env:KNALR_NO_MODIFY_PATH -eq '1') { return }

    # Also embedded in install.R so either installer can run on its own.
    function Add-KnalrUserPath($bin) {
        $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
        try {
            $old = $key.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
            $machine = [Environment]::GetEnvironmentVariable('Path', 'Machine')
            $paths = $machine + ';' + [Environment]::ExpandEnvironmentVariables($old)
            foreach ($dir in $paths -split ';') {
                if ($dir.Trim().Trim('"').TrimEnd('\') -eq $bin.TrimEnd('\')) { return }
            }

            $next = if ($old) { $old.TrimEnd(';') + ';' + $bin } else { $bin }
            if ($old -and $key.GetValueKind('Path') -eq 'ExpandString') {
                # Keep references such as %USERPROFILE% intact.
                $key.SetValue('Path', $next, 'ExpandString')
                Write-Output 'Added knalr to your user PATH. Sign out and back in if restarting your terminal is not enough.'
            } else {
                [Environment]::SetEnvironmentVariable('Path', $next, 'User')
                Write-Output 'Added knalr to your user PATH. Restart your terminal or editor to pick up the change.'
            }
        } finally {
            $key.Dispose()
        }
    }

    try {
        Add-KnalrUserPath $bin
    } catch {
        Write-Warning "Could not update your user PATH. Add $bin manually for future sessions."
    }
}
