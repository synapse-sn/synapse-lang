<#
.SYNOPSIS
  Synapse Lang (snc) Windows 1줄 공식 설치/제거 스크립트 (관리자 권한 불필요)
  - 설치: irm https://synapse.minseok.online/install.ps1 | iex
  - 제거: $env:SYNAPSE_UNINSTALL='1'; irm https://synapse.minseok.online/install.ps1 | iex
  - 환경 변수:
      SYNAPSE_REPO          (기본: synapse-sn/synapse-lang)
      SYNAPSE_VERSION       (기본: latest, 예: v4.6.0)
      SYNAPSE_INSTALL_DIR   (기본: $env:USERPROFILE\.synapse)
      SYNAPSE_SKIP_ICON     (1이면 .sn/.snb 탐색기 아이콘 연결 건너뜀)
      SYNAPSE_NO_MODIFY_ENV (1이면 사용자 PATH 및 레지스트리 미변경 — 테스트용)
      SYNAPSE_UNINSTALL     (1이면 설치 제거)
#>
$ErrorActionPreference = 'Stop'

function Invoke-SynapseShellRefresh {
  try {
    if (-not ('SynapseInstShellNotify' -as [type])) {
      Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class SynapseInstShellNotify {
  [DllImport("shell32.dll")]
  public static extern void SHChangeNotify(int wEventId, uint uFlags, IntPtr dwItem1, IntPtr dwItem2);
}
'@
    }
    [SynapseInstShellNotify]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)
    & ie4uinit.exe -show 2>$null
  } catch {
    # 캐시 갱신 실패는 설치 자체를 중단하지 않음
  }
}

function Find-SynapseEditorCmd {
  $candidates = @(
    (Join-Path $env:LOCALAPPDATA 'Programs\Microsoft VS Code\Code.exe'),
    'C:\Program Files\Microsoft VS Code\Code.exe',
    (Join-Path $env:LOCALAPPDATA 'Programs\cursor\Cursor.exe')
  )
  foreach ($exe in $candidates) {
    if ($exe -and (Test-Path $exe)) {
      return "`"$exe`" `"%1`""
    }
  }
  return 'notepad.exe "%1"'
}

function Register-SynapseFileIcons([string]$SncExePath) {
  $classesRoot = 'HKCU:\Software\Classes'
  $iconSpec = "$SncExePath,0"
  $openCmd = Find-SynapseEditorCmd
  $mappings = @(
    @{ Ext = '.sn';  ProgId = 'SynapseLang.Source';   Desc = 'Synapse Lang Source File'; Perceived = 'text'; Mime = 'text/plain'; NeedsOpen = $true },
    @{ Ext = '.snb'; ProgId = 'SynapseLang.Bytecode'; Desc = 'Synapse Lang Bytecode';    Perceived = '';     Mime = 'application/octet-stream'; NeedsOpen = $false }
  )
  foreach ($m in $mappings) {
    $extKey = Join-Path $classesRoot $m.Ext
    $owpKey = Join-Path $extKey 'OpenWithProgids'
    $progKey = Join-Path $classesRoot $m.ProgId
    $iconKey = Join-Path $progKey 'DefaultIcon'
    $cmdKey = Join-Path $progKey 'shell\open\command'

    New-Item -Path $extKey -Force | Out-Null
    Set-ItemProperty -Path $extKey -Name '(default)' -Value $m.ProgId
    if ($m.Perceived -ne '') { Set-ItemProperty -Path $extKey -Name 'PerceivedType' -Value $m.Perceived }
    if ($m.Mime -ne '') { Set-ItemProperty -Path $extKey -Name 'Content Type' -Value $m.Mime }
    New-Item -Path $owpKey -Force | Out-Null
    New-ItemProperty -Path $owpKey -Name $m.ProgId -PropertyType String -Value '' -Force | Out-Null

    New-Item -Path $progKey -Force | Out-Null
    Set-ItemProperty -Path $progKey -Name '(default)' -Value $m.Desc
    Set-ItemProperty -Path $progKey -Name 'FriendlyTypeName' -Value $m.Desc

    New-Item -Path $iconKey -Force | Out-Null
    Set-ItemProperty -Path $iconKey -Name '(default)' -Value $iconSpec

    if ($m.NeedsOpen) {
      New-Item -Path $cmdKey -Force | Out-Null
      Set-ItemProperty -Path $cmdKey -Name '(default)' -Value $openCmd
    }
  }
  Invoke-SynapseShellRefresh
}

function Unregister-SynapseFileIcons {
  $classesRoot = 'HKCU:\Software\Classes'
  foreach ($sub in @('.sn', '.snb', 'SynapseLang.Source', 'SynapseLang.Bytecode')) {
    $p = Join-Path $classesRoot $sub
    if (Test-Path $p) { Remove-Item -Path $p -Recurse -Force -ErrorAction SilentlyContinue }
  }
  Invoke-SynapseShellRefresh
}

function Add-SynapseUserPath([string]$BinDir) {
  $current = [Environment]::GetEnvironmentVariable('Path', 'User')
  $parts = @()
  if ($current) {
    $parts = $current.Split(';') | Where-Object { $_ -and $_.Trim() -ne '' }
  }
  $exists = $false
  foreach ($p in $parts) {
    if ($p.TrimEnd('\').ToLowerInvariant() -eq $BinDir.TrimEnd('\').ToLowerInvariant()) {
      $exists = $true
      break
    }
  }
  if (-not $exists) {
    $newPath = (@($parts) + @($BinDir)) -join ';'
    [Environment]::SetEnvironmentVariable('Path', $newPath, 'User')
  }
  if (-not ($env:Path -like "*$BinDir*")) {
    $env:Path = "$BinDir;$env:Path"
  }
}

function Remove-SynapseUserPath([string]$BinDir) {
  $current = [Environment]::GetEnvironmentVariable('Path', 'User')
  if (-not $current) { return }
  $filtered = $current.Split(';') | Where-Object {
    $_ -and $_.Trim() -ne '' -and ($_.TrimEnd('\').ToLowerInvariant() -ne $BinDir.TrimEnd('\').ToLowerInvariant())
  }
  [Environment]::SetEnvironmentVariable('Path', ($filtered -join ';'), 'User')
}

function Resolve-SynapseReleaseBase([string]$Repo, [string]$Version) {
  if ($Version -and $Version -ne 'latest') {
    $tag = if ($Version.StartsWith('v')) { $Version } else { "v$Version" }
    return @{ Tag = $tag; BaseUrl = "https://github.com/$Repo/releases/download/$tag" }
  }
  try {
    $api = "https://api.github.com/repos/$Repo/releases/latest"
    $rel = Invoke-RestMethod -Uri $api -Headers @{ 'User-Agent' = 'synapse-lang-installer' } -TimeoutSec 15
    if ($rel -and $rel.tag_name) {
      $tag = [string]$rel.tag_name
      return @{ Tag = $tag; BaseUrl = "https://github.com/$Repo/releases/download/$tag" }
    }
  } catch {
    # GitHub API 레이트 리밋 시 latest/download 리다이렉트 폴백 사용
  }
  return @{ Tag = 'latest'; BaseUrl = "https://github.com/$Repo/releases/latest/download" }
}

function Verify-SynapseChecksum([string]$FilePath, [string]$AssetName, [string]$BaseUrl) {
  if ($env:SYNAPSE_SKIP_CHECKSUM -eq '1') {
    Write-Output "[synapse] 경고: SYNAPSE_SKIP_CHECKSUM=1 설정으로 SHA-256 검증을 건너뜁니다."
    return
  }
  $sumsUrl = "$BaseUrl/SHA256SUMS.txt"
  try {
    $resp = Invoke-WebRequest -Uri $sumsUrl -UseBasicParsing -TimeoutSec 20
  } catch {
    Remove-Item $FilePath -Force -ErrorAction SilentlyContinue
    throw "SHA256SUMS.txt 다운로드에 실패해 설치를 중단합니다 (Fail-Closed). 오프라인/구버전 강제 설치 시에만 SYNAPSE_SKIP_CHECKSUM=1을 지정하세요. ($($_.Exception.Message))"
  }
  $sumsText = if ($resp.Content -is [byte[]]) {
    [System.Text.Encoding]::UTF8.GetString($resp.Content)
  } else {
    [string]$resp.Content
  }
  $expected = $null
  foreach ($line in ($sumsText -split "`r?`n")) {
    $trim = $line.Trim()
    if ($trim -match '^([0-9a-fA-F]{64})\s+\*?(.+)$') {
      if ($Matches[2].Trim() -eq $AssetName) {
        $expected = $Matches[1].ToUpperInvariant()
        break
      }
    }
  }
  if (-not $expected) {
    Remove-Item $FilePath -Force -ErrorAction SilentlyContinue
    throw "SHA256SUMS.txt에서 $AssetName 항목을 찾지 못해 설치를 중단합니다 (Fail-Closed)."
  }
  $actual = (Get-FileHash -Path $FilePath -Algorithm SHA256).Hash.ToUpperInvariant()
  if ($actual -ne $expected) {
    Remove-Item $FilePath -Force -ErrorAction SilentlyContinue
    throw "SHA-256 무결성 검증 실패 ($AssetName): 기대값=$expected, 실제값=$actual"
  }
  Write-Output "[synapse] SHA-256 무결성 검증 통과 ($AssetName): $actual"
}

function Install-SynapseStdlib([string]$Repo, [string]$Tag, [string]$InstallDir) {
  $stdDir = Join-Path $InstallDir 'std'
  New-Item -ItemType Directory -Force -Path $stdDir | Out-Null
  $zipUrl = if ($Tag -and $Tag -ne 'latest') {
    "https://github.com/$Repo/archive/refs/tags/$Tag.zip"
  } else {
    "https://github.com/$Repo/archive/refs/heads/main.zip"
  }
  $tmpZip = Join-Path $InstallDir 'synapse-std.tmp.zip'
  try {
    Invoke-WebRequest -Uri $zipUrl -OutFile $tmpZip -UseBasicParsing -TimeoutSec 60
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = [System.IO.Compression.ZipFile]::OpenRead($tmpZip)
    $count = 0
    try {
      foreach ($entry in $zip.Entries) {
        if ($entry.FullName -match '^[^/]+/std/([A-Za-z0-9_]+\.sn)$') {
          $safeName = [System.IO.Path]::GetFileName($Matches[1])
          $dst = Join-Path $stdDir $safeName
          [System.IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $dst, $true)
          $count = $count + 1
        }
      }
    } finally {
      $zip.Dispose()
    }
    if ($count -eq 0) { throw '아카이브에서 std/*.sn 모듈을 찾지 못했습니다.' }
    Write-Output "[synapse] 표준 라이브러리 설치 완료: $stdDir ($count개 .sn 모듈)"
  } finally {
    if (Test-Path $tmpZip) { Remove-Item -Path $tmpZip -Force -ErrorAction SilentlyContinue }
  }
}

try {
  [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

  $repo = if ($env:SYNAPSE_REPO) { $env:SYNAPSE_REPO } else { 'synapse-sn/synapse-lang' }
  $version = if ($env:SYNAPSE_VERSION) { $env:SYNAPSE_VERSION } else { 'latest' }
  $installDir = if ($env:SYNAPSE_INSTALL_DIR) { $env:SYNAPSE_INSTALL_DIR } else { Join-Path $env:USERPROFILE '.synapse' }
  $binDir = Join-Path $installDir 'bin'
  $targetExe = Join-Path $binDir 'snc.exe'
  $noModifyEnv = ($env:SYNAPSE_NO_MODIFY_ENV -eq '1')
  $skipIcon = ($env:SYNAPSE_SKIP_ICON -eq '1')
  $doUninstall = ($env:SYNAPSE_UNINSTALL -eq '1')

  if ($doUninstall) {
    if (-not $noModifyEnv) {
      Remove-SynapseUserPath $binDir
      Unregister-SynapseFileIcons
    }
    if (Test-Path $installDir) {
      Remove-Item -Path $installDir -Recurse -Force
    }
    Write-Output "[synapse] 제거 완료: $installDir (PATH 및 .sn/.snb 아이콘 연결 정리됨)"
    exit 0
  }

  $info = Resolve-SynapseReleaseBase -Repo $repo -Version $version
  $assetName = 'snc.exe'
  $downloadUrl = "$($info.BaseUrl)/$assetName"
  Write-Output "[synapse] Synapse Lang ($($info.Tag)) 다운로드 중: $downloadUrl"

  New-Item -ItemType Directory -Force -Path $binDir | Out-Null
  $tmpExe = Join-Path $binDir 'snc.new.exe'
  Invoke-WebRequest -Uri $downloadUrl -OutFile $tmpExe -UseBasicParsing -TimeoutSec 60
  Verify-SynapseChecksum -FilePath $tmpExe -AssetName $assetName -BaseUrl $info.BaseUrl

  # PE32+ MZ 시그니처 및 실제 실행 무결성 검증 (AVX2 미지원 구형 CPU 시 snc-sse2.exe 자동 폴백)
  $hdr = [System.IO.File]::ReadAllBytes($tmpExe)
  if ($hdr.Length -lt 4096 -or $hdr[0] -ne 0x4D -or $hdr[1] -ne 0x5A) {
    Remove-Item $tmpExe -Force -ErrorAction SilentlyContinue
    throw '다운로드한 파일이 유효한 Windows PE32+ 실행 파일이 아닙니다.'
  }

  $verOut = (& $tmpExe --version 2>&1 | Out-String).Trim()
  if ($LASTEXITCODE -eq -1073741795 -or $LASTEXITCODE -eq 3221225501) {
    Write-Output '[synapse] AVX2 미지원 CPU 감지 — SSE2 베이스라인(snc-sse2.exe)으로 자동 전환합니다.'
    $assetName = 'snc-sse2.exe'
    $sse2Url = "$($info.BaseUrl)/$assetName"
    Invoke-WebRequest -Uri $sse2Url -OutFile $tmpExe -UseBasicParsing -TimeoutSec 60
    Verify-SynapseChecksum -FilePath $tmpExe -AssetName $assetName -BaseUrl $info.BaseUrl
    $verOut = (& $tmpExe --version 2>&1 | Out-String).Trim()
  }
  if ($LASTEXITCODE -ne 0 -or -not $verOut) {
    Remove-Item $tmpExe -Force -ErrorAction SilentlyContinue
    throw "다운로드한 $assetName 검증 실행에 실패했습니다 (exit=$LASTEXITCODE)."
  }

  Move-Item -Path $tmpExe -Destination $targetExe -Force
  Install-SynapseStdlib -Repo $repo -Tag $info.Tag -InstallDir $installDir

  if (-not $noModifyEnv) {
    Add-SynapseUserPath $binDir
    if (-not $skipIcon) {
      Register-SynapseFileIcons $targetExe
    }
  }

  $sha = (Get-FileHash -Path $targetExe -Algorithm SHA256).Hash
  Write-Output "[synapse] 설치 완료: $targetExe"
  Write-Output "[synapse] 버전: $verOut"
  Write-Output "[synapse] SHA-256: $sha"
  if (-not $noModifyEnv) {
    Write-Output '[synapse] 사용자 PATH 및 .sn/.snb 탐색기 아이콘 연결이 완료되었습니다. 새 터미널에서 `snc --version`을 실행해 보세요.'
  }
} catch {
  Write-Error "[synapse] 설치 중 오류가 발생했습니다: $($_.Exception.Message)"
  exit 1
}
