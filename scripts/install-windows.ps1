# Instala Ares Connect en Windows x86_64.
#
#   irm <release>/install-windows.ps1 | iex
#
# Dentro de un bloque y sin `exit`: con `iex` se cerraria la ventana del usuario.
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'  # la barra de progreso frena mucho la descarga
    $base = if ($env:IOSRC_RELEASE_URL) { $env:IOSRC_RELEASE_URL } else {
        'https://github.com/danieldussan/ares-connect-releases/releases/latest/download'
    }
    $asset = 'ares-connect-windows-x86_64.exe'

    # El modo USB necesita el controlador de Apple. WebView2 lo resuelve el instalador de la app.
    $apple = (Get-Service -Name 'Apple Mobile Device Service' -ErrorAction SilentlyContinue) -or
        (Get-AppxPackage -Name 'AppleInc.AppleDevices' -ErrorAction SilentlyContinue)
    if (-not $apple) {
        $later = 'Sin el controlador de Apple el modo USB no funciona. Instala "Apple Devices" desde Microsoft Store.'
        if (-not (Get-Command winget -ErrorAction SilentlyContinue)) {
            Write-Warning $later
        } elseif ((Read-Host 'Instalar "Apple Devices" (de Apple, para el modo USB)? [s/N]') -match '^[sSyY]') {
            winget install --id 9NP83LWLPZ9K --source msstore --accept-package-agreements --accept-source-agreements
            if ($LASTEXITCODE -ne 0) { Write-Warning $later }
        } else {
            Write-Warning $later
        }
    }

    $tmp = Join-Path ([IO.Path]::GetTempPath()) ('ares-' + [guid]::NewGuid())
    New-Item -ItemType Directory -Path $tmp | Out-Null
    try {
        $setup = Join-Path $tmp $asset
        Invoke-WebRequest -UseBasicParsing "$base/$asset" -OutFile $setup
        Invoke-WebRequest -UseBasicParsing "$base/SHA256SUMS" -OutFile (Join-Path $tmp 'SHA256SUMS')
        $line = Get-Content (Join-Path $tmp 'SHA256SUMS') | Where-Object { ($_ -split '\s+')[1] -in $asset, "*$asset" }
        if (-not $line -or ($line -split '\s+')[0] -ne (Get-FileHash $setup -Algorithm SHA256).Hash) {
            throw "El SHA-256 de $asset no coincide: no se instala."
        }
        Write-Host 'Instalando...'
        $done = Start-Process $setup -ArgumentList '/S' -Wait -PassThru
        if ($done.ExitCode -ne 0) { throw "El instalador termino con el codigo $($done.ExitCode)." }
        Write-Host 'Instalada. Busca "Ares Connect" en el menu Inicio.'
    } finally {
        Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
    }
}
