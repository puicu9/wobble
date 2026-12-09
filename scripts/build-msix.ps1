<#
.SYNOPSIS
    Wobble 릴리스 바이너리를 Microsoft Store 제출용 MSIX 패키지로 묶는 스크립트.
.DESCRIPTION
    1. 선택적으로 `cargo build --release --features ms-store` 또는 일반 릴리스 빌드를 실행합니다.
    2. `src-tauri\msix\AppxManifest.xml`, `wobble.exe`, `public\` 리소스 및 `src-tauri\icons\` Store 로고를 스테이징합니다.
    3. Windows SDK의 `MakeAppx.exe`로 `.msix` 파일을 생성합니다. (로컬 테스트 시 `-TestSign`으로 자체 서명 가능)
#>
param(
    [string]$Version = "0.2.0.0",
    [string]$IdentityName = "com.wobble.app",
    [string]$Publisher = "CN=WobblePublisher",
    [string]$PublisherDisplayName = "Wobble",
    [switch]$StoreEdition,
    [switch]$SkipBuild,
    [switch]$TestSign
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
$SrcTauri = Join-Path $RepoRoot "src-tauri"
$StagingDir = Join-Path $SrcTauri "target\msix-staging"
$OutDir = Join-Path $SrcTauri "target\release\bundle\msix"
$OutMsix = Join-Path $OutDir "Wobble_${Version}_x64.msix"

if (-not $SkipBuild) {
    Push-Location $RepoRoot
    try {
        Write-Host "[1/4] 프론트엔드 빌드 (npm run build)..."
        npm.cmd run build
        if ($LASTEXITCODE -ne 0) { throw "프론트엔드 빌드 실패" }

        $cargoArgs = @("build", "--manifest-path", (Join-Path $SrcTauri "Cargo.toml"), "--release")
        if ($StoreEdition) {
            $cargoArgs += @("--features", "ms-store")
        }
        Write-Host "[2/4] Rust 릴리스 빌드 ($($cargoArgs -join ' '))..."
        & cargo @cargoArgs
        if ($LASTEXITCODE -ne 0) { throw "Rust 릴리스 빌드 실패" }
    } finally {
        Pop-Location
    }
}

$ExePath = Join-Path $SrcTauri "target\release\wobble.exe"
if (-not (Test-Path $ExePath)) {
    throw "릴리스 실행 파일이 없습니다: $ExePath"
}

Write-Host "[3/4] MSIX 스테이징 구성..."
if (Test-Path $StagingDir) { Remove-Item -Recurse -Force $StagingDir }
New-Item -ItemType Directory -Force -Path $StagingDir | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $StagingDir "Assets") | Out-Null
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

Copy-Item $ExePath (Join-Path $StagingDir "wobble.exe")

# Store 필수/권장 아이콘 에셋 복사 (src-tauri/icons에 이미 생성된 10종)
$IconNames = @(
    "StoreLogo.png",
    "Square30x30Logo.png",
    "Square44x44Logo.png",
    "Square71x71Logo.png",
    "Square89x89Logo.png",
    "Square107x107Logo.png",
    "Square142x142Logo.png",
    "Square150x150Logo.png",
    "Square284x284Logo.png",
    "Square310x310Logo.png"
)
foreach ($name in $IconNames) {
    $srcIcon = Join-Path $SrcTauri "icons\$name"
    if (Test-Path $srcIcon) {
        Copy-Item $srcIcon (Join-Path $StagingDir "Assets\$name")
    }
}

# AppxManifest.xml 치환 복사
$manifestContent = Get-Content -Raw -Encoding UTF8 (Join-Path $SrcTauri "msix\AppxManifest.xml")
$manifestContent = $manifestContent `
    -replace 'Name="com\.wobble\.app"', "Name=`"$IdentityName`"" `
    -replace 'Publisher="CN=WobblePublisher"', "Publisher=`"$Publisher`"" `
    -replace 'Version="0\.2\.0\.0"', "Version=`"$Version`"" `
    -replace '<PublisherDisplayName>Wobble</PublisherDisplayName>', "<PublisherDisplayName>$PublisherDisplayName</PublisherDisplayName>"
[System.IO.File]::WriteAllText((Join-Path $StagingDir "AppxManifest.xml"), $manifestContent, [System.Text.UTF8Encoding]::new($false))

# MakeAppx.exe 탐색
$makeAppx = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin\*\x64\makeappx.exe" -ErrorAction SilentlyContinue |
    Sort-Object FullName -Descending | Select-Object -First 1 -ExpandProperty FullName
if (-not $makeAppx) {
    throw "Windows SDK MakeAppx.exe를 찾을 수 없습니다. Windows 10/11 SDK를 설치해 주세요."
}

Write-Host "[4/4] MakeAppx.exe 패키징 실행..."
& $makeAppx pack /o /d $StagingDir /p $OutMsix
if ($LASTEXITCODE -ne 0) { throw "MakeAppx 패키징 실패" }

if ($TestSign) {
    $signTool = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin\*\x64\signtool.exe" -ErrorAction SilentlyContinue |
        Sort-Object FullName -Descending | Select-Object -First 1 -ExpandProperty FullName
    if ($signTool) {
        Write-Host "로컬 테스트용 자체 서명 인증서 확인 중..."
        $cert = Get-ChildItem Cert:\CurrentUser\My | Where-Object { $_.Subject -eq $Publisher } | Select-Object -First 1
        if (-not $cert) {
            $cert = New-SelfSignedCertificate -Type Custom -Subject $Publisher -KeyUsage DigitalSignature -FriendlyName "Wobble Local MSIX Test" -CertStoreLocation "Cert:\CurrentUser\My" -TextExtension @("2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}")
        }
        & $signTool sign /fd SHA256 /sha1 $cert.Thumbprint $OutMsix
    }
}

Write-Host "MSIX 생성 완료: $OutMsix"
