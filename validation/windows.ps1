$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')
Remove-Item Env:GPUI_RENDER_ALLOW_MISSING_DXBC -ErrorAction SilentlyContinue
$target = 'x86_64-pc-windows-msvc'
$env:CARGO_TARGET_DIR = Join-Path (Get-Location) 'target/windows-validation'
cargo +1.95.0 build --locked --release --target $target --example minimal --example shader_preview
if ($LASTEXITCODE) { exit $LASTEXITCODE }
$release = Join-Path $env:CARGO_TARGET_DIR "$target/release"
$shaders = @(Get-ChildItem (Join-Path $release 'build') -Recurse -Filter '*.dxbc')
if ($shaders.Count -eq 0) { throw 'GPUI did not emit DXBC shader objects' }
foreach ($vertex in @($shaders | Where-Object Name -Like '*.vs_5_0.dxbc')) {
    $fragment = $vertex.FullName.Replace('.vs_5_0.dxbc', '.ps_5_0.dxbc')
    if (-not (Test-Path $fragment)) { throw "Missing fragment object for $($vertex.Name)" }
}
if (-not ($shaders | Where-Object Name -Like '*.vs_5_0.dxbc')) {
    throw 'GPUI did not emit any D3D11 vertex shaders'
}
foreach ($object in $shaders) {
    $bytes = [System.IO.File]::ReadAllBytes($object.FullName)
    if ($bytes.Length -lt 32 -or [Text.Encoding]::ASCII.GetString($bytes, 0, 4) -ne 'DXBC') {
        throw "Invalid DXBC container: $($object.FullName)"
    }
}
Write-Host "Verified $($shaders.Count) Direct3D shader containers"
cargo +1.95.0 test --locked --target $target --all-targets --all-features
if ($LASTEXITCODE) { exit $LASTEXITCODE }
