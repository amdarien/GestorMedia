#requires -Version 7.3
param(
    [Parameter(Mandatory)][string]$Website,
    [Parameter(Mandatory)][string]$Installer
)
$ErrorActionPreference='Stop'
$PSNativeCommandUseErrorActionPreference=$true
$source=(Resolve-Path "$PSScriptRoot/..").Path
$sourceRepo=$source
if ((Test-Path -LiteralPath "$source/CodigoPublico/.git") -and
    (git -C "$source/CodigoPublico" rev-parse --show-toplevel) -eq $source.Replace('\','/')) {
    $sourceRepo="$source/CodigoPublico"
}
$web=(Resolve-Path -LiteralPath $Website).Path
$exe=Get-Item -LiteralPath $Installer
$manifest=Get-Content -Raw -LiteralPath "$source/crates/desktop/Cargo.toml"
$version=[regex]::Match($manifest,'(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value
$name="GestorMedia-${version}-Instalador.exe"
$site='https://fluxair.pages.dev'
if($version -notmatch '^\d+\.\d+\.\d+$' -or $exe.Name -cne $name -or $exe.VersionInfo.ProductVersion -ne $version){
    throw "El instalador debe corresponder a la versión $version y llamarse $name"
}
$hash=(Get-FileHash -LiteralPath $exe.FullName -Algorithm SHA256).Hash

function Assert-ReleaseRepository([string]$directory,[string]$project){
    $expected="https://github.com/amdarien/$project.git"
    if((git -C $directory remote get-url --push origin) -ne $expected -or
       (git -C $directory remote get-url origin) -ne $expected -or
       (git -C $directory branch --show-current) -ne 'main' -or
       (git -C $directory status --porcelain)){
        throw "Revisa la rama, el origen y los cambios pendientes de $project."
    }
    git -C $directory fetch --no-tags origin main
    git -C $directory merge-base --is-ancestor origin/main HEAD
}
Assert-ReleaseRepository $sourceRepo 'GestorMedia'
Assert-ReleaseRepository $web 'webfluxairenterprise'
if((git -C $web rev-parse HEAD) -ne (git -C $web rev-parse origin/main)){
    throw 'La web tiene cambios locales sin publicar.'
}
if((Get-FileHash "$source/src-tauri/fluxair-update/src/public.bin").Hash -ne (Get-FileHash "$web/updater/src/public.bin").Hash){
    throw 'La clave pública de la aplicación y la de la web difieren.'
}
$catalogPath="$web/public/versions.json"
$beta=([version]$version).Build -notin @(0,5)
function Get-MediaChannel($catalog){
    if($beta){return $catalog.media.beta}
    return $catalog.media.releases[0]
}
$latest=Get-MediaChannel (Get-Content -Raw -LiteralPath $catalogPath | ConvertFrom-Json)
if($latest -and [version]$latest.version -gt [version]$version){throw 'Ya hay una versión posterior.'}
if($latest.version -eq $version -and ($latest.sha256 -ne $hash -or $latest.url -ne $name)){
    throw 'Esa versión ya tiene otro instalador. Incrementa la versión.'
}

# Only publish an already reviewed source commit. Never stage a workspace.
git -C $sourceRepo push origin HEAD:refs/heads/main
Push-Location -LiteralPath $web
try{
    if($latest.version -ne $version){
        & ./tools/release.ps1 media $version $exe.FullName
        node tools/check.cjs
        $files=@("public/versions.json","public/$name")
        $files+=@(git diff --name-only --diff-filter=D -- public | Where-Object {$_ -match "^public/GestorMedia(?:-\d+\.\d+\.\d+-Instalador|_\d+\.\d+\.\d+_x64-setup)\.exe$"})
        git add -- $files
        git diff --cached --stat
        git commit --only -m "Publica GestorMedia $version para Windows x64" -- $files
        git push origin HEAD:refs/heads/main
    }else{node tools/check.cjs}
}finally{Pop-Location}

# Check the same URL the Windows updater requests, including the downloaded bytes.
$mismatches=0
$temp=New-TemporaryFile
try{
    for($i=0;$i -lt 30;$i++){
        try{
            $remote=Get-MediaChannel (Invoke-RestMethod "$site/versions.json" -TimeoutSec 15)
            if($remote.version -eq $version){
                $signed=Get-MediaChannel (Get-Content -Raw -LiteralPath $catalogPath|ConvertFrom-Json)
                if($remote.url -cne $name -or $remote.sha256 -cne $hash -or $remote.signature -cne $signed.signature -or $remote.platform -ne 'Windows x64'){
                    throw 'La ficha publicada no coincide con la versión firmada.'
                }
                Invoke-WebRequest "$site/$name" -OutFile $temp.FullName -TimeoutSec 480
                if((Get-FileHash $temp.FullName).Hash -cne $hash){
                    # The manifest and the installer may reach an edge at different times.
                    $mismatches++
                    if($mismatches -ge 3){throw 'El archivo público no coincide tras tres descargas.'}
                    Write-Warning 'La descarga no coincide. Se descarta y se vuelve a comprobar.'
                    Start-Sleep -Seconds 8
                    continue
                }
                Write-Output "Verificado $site/$name"
                return
            }
        }catch [System.Net.Http.HttpRequestException],[System.Threading.Tasks.TaskCanceledException],[Microsoft.PowerShell.Commands.HttpResponseException]{
            Write-Warning 'La web aún no responde. Se volverá a comprobar.'
        }
        Start-Sleep -Seconds 6
    }
    throw 'No se ha podido confirmar la publicación en Cloudflare Pages.'
}finally{Remove-Item -LiteralPath $temp.FullName}
