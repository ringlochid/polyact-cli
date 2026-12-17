# Standalone installer for Windows PowerShell 5.1 and PowerShell 7.
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    if ($env:OS -ne 'Windows_NT' -or [Environment]::Is64BitProcess -eq $false) {
        throw 'Run in 64-bit PowerShell on Windows x64 or ARM64.'
    }
    $tar = Join-Path ([Environment]::SystemDirectory) 'tar.exe'
    if (!(Test-Path -LiteralPath $tar -PathType Leaf)) { throw 'Windows tar.exe is required.' }
    $version = '0.177.6'
    switch ($env:PROCESSOR_ARCHITECTURE) {
        'AMD64' {
            $target = 'x86_64-pc-windows-msvc'
            $expected = 'da7d2b489edda36c565b1bf6043b133fa105ffb3ebc9a7a04d1a3a1dba9f3e5f'
        }
        'ARM64' {
            $target = 'aarch64-pc-windows-msvc'
            $expected = '56ad7718559a5d04c70ba5f1ee183a6947530be53def8009320fafc6d9b35203'
        }
        default { throw 'Expected Windows x64 or ARM64.' }
    }
    $url = "https://github.com/ringlochid/polyact-cli/releases/download/v$version/polyact-$target.zip"
    $root = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'Programs\PolyActNative'
    $dest = Join-Path $root $version
    $bin = Join-Path $dest 'bin'
    $tmp = Join-Path $root ('.download.' + [Guid]::NewGuid().ToString('N'))
    $archive = Join-Path $tmp 'release.zip'
    $stage = Join-Path $tmp 'native'
    $files = @(
        'bin/polyact.exe', 'bin/polyact-exec-server.exe', 'bin/polyact-code-mode-host.exe',
        'polyact-resources/polyact-command-runner.exe', 'polyact-resources/polyact-windows-sandbox-setup.exe',
        'polyact-path/rg.exe', 'LICENSE', 'NOTICE', 'polyact-package.json'
    )
    function Assert-PlainDirectory([string]$Path) {
        $item = Get-Item -LiteralPath $Path -Force
        if (!$item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw "Refusing linked or invalid directory $Path"
        }
    }
    [void][IO.Directory]::CreateDirectory($root)
    Assert-PlainDirectory $root
    [void](New-Item -ItemType Directory -Path $tmp)
    try {
        [void][IO.Directory]::CreateDirectory($stage)
        Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $archive
        if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne $expected) {
            throw 'Release SHA-256 mismatch.'
        }
        & $tar -xf $archive -C $stage @files
        if ($LASTEXITCODE -ne 0) { throw 'Failed to extract the release.' }
        $launcher = "@echo off`r`n`"%~dp0polyact.exe`" %*`r`nexit /b %errorlevel%`r`n"
        [IO.File]::WriteAllText((Join-Path $stage 'bin\pa.cmd'), $launcher, [Text.Encoding]::ASCII)
        $files += 'bin/pa.cmd'
        $exists = Test-Path -LiteralPath $dest
        if ($exists) {
            Assert-PlainDirectory $dest
            foreach ($dir in 'bin','polyact-path','polyact-resources') { Assert-PlainDirectory (Join-Path $dest $dir) }
            if (@(Get-ChildItem -LiteralPath (Join-Path $dest 'bin') -Force).Count -ne 4) {
                throw "Unexpected commands in $bin"
            }
        }
        foreach ($file in $files) {
            $source = Join-Path $stage $file
            if (!(Test-Path -LiteralPath $source -PathType Leaf)) { throw "Missing $file" }
            if ($exists) {
                $other = Join-Path $dest $file
                if (((Get-Item -LiteralPath $other -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) -or
                    (Get-FileHash -LiteralPath $other).Hash -ne (Get-FileHash -LiteralPath $source).Hash) {
                    throw "Existing file differs at $other"
                }
            }
        }
        & (Join-Path $stage 'bin\polyact.exe') --version
        if ($LASTEXITCODE -ne 0) { throw 'Could not start PolyAct.' }
        & (Join-Path $stage 'polyact-path\rg.exe') --version | Out-Null
        if ($LASTEXITCODE -ne 0) { throw 'Could not start ripgrep.' }
        if (!$exists) { [IO.Directory]::Move($stage, $dest) }
    } finally {
        if ([IO.Directory]::Exists($tmp)) { [IO.Directory]::Delete($tmp, $true) }
    }

    if ($env:POLYACT_NO_MODIFY_PATH -ne '1') {
        $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
        try {
            $old = $key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
            if (($old -split ';') -notcontains $bin) {
                $kind = [Microsoft.Win32.RegistryValueKind]::ExpandString
                if ($key.GetValueNames() -contains 'Path') { $kind = $key.GetValueKind('Path') }
                $key.SetValue('Path', "$bin;$old".TrimEnd(';'), $kind)
            }
        } finally {
            $key.Dispose()
        }
        if (($env:Path -split ';') -notcontains $bin) { $env:Path = "$bin;$env:Path" }
    }
    Write-Host "Installed in $bin"
}
