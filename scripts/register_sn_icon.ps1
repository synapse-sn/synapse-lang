<#
.SYNOPSIS
  Windows 탐색기에서 .sn / .snb 파일 확장자에 Synapse Lang 공식 아이콘을 등록·해제합니다.
  (관리자 권한 불필요 — HKCU:\Software\Classes 전용)

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File .\scripts\register_sn_icon.ps1
  powershell -ExecutionPolicy Bypass -File .\scripts\register_sn_icon.ps1 -RebuildIconCache
  powershell -ExecutionPolicy Bypass -File .\scripts\register_sn_icon.ps1 -Uninstall
#>
[CmdletBinding()]
param(
  [switch]$Uninstall,
  [switch]$RebuildIconCache,
  [string]$IconPath = ''
)

$ErrorActionPreference = 'Stop'

function Invoke-ShellAssocRefresh {
  try {
    if (-not ('SynapseShellNotify' -as [type])) {
      Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class SynapseShellNotify {
  [DllImport("shell32.dll")]
  public static extern void SHChangeNotify(int wEventId, uint uFlags, IntPtr dwItem1, IntPtr dwItem2);
}
'@
    }
    [SynapseShellNotify]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)
    & ie4uinit.exe -show 2>$null
  } catch {
    Write-Warning "탐색기 아이콘 캐시 자동 갱신 중 경고가 발생했습니다: $($_.Exception.Message)"
  }
}

function Find-DefaultEditorCommand {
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

try {
  $repoRoot = Split-Path -Parent $PSScriptRoot
  $classesRoot = 'HKCU:\Software\Classes'
  $mappings = @(
    @{ Ext = '.sn';  ProgId = 'SynapseLang.Source';   Desc = 'Synapse Lang Source File'; Perceived = 'text'; Mime = 'text/plain'; NeedsOpen = $true },
    @{ Ext = '.snb'; ProgId = 'SynapseLang.Bytecode'; Desc = 'Synapse Lang Bytecode';    Perceived = '';     Mime = 'application/octet-stream'; NeedsOpen = $false }
  )

  if ($Uninstall) {
    foreach ($m in $mappings) {
      foreach ($sub in @($m.Ext, $m.ProgId)) {
        $regPath = Join-Path $classesRoot $sub
        if (Test-Path $regPath) {
          Remove-Item -Path $regPath -Recurse -Force
        }
      }
    }
    Invoke-ShellAssocRefresh
    Write-Output '[synapse-icon] .sn / .snb 확장자 아이콘 등록을 해제하고 탐색기 캐시를 갱신했습니다.'
    exit 0
  }

  $resolvedIcon = ''
  if ($IconPath -ne '') {
    $resolvedIcon = (Resolve-Path $IconPath).Path
  } else {
    $icoCandidate = Join-Path $repoRoot 'assets\synapse.ico'
    $exeCandidate = Join-Path $repoRoot 'bin\snc.exe'
    if (Test-Path $icoCandidate) {
      $resolvedIcon = (Resolve-Path $icoCandidate).Path
    } elseif (Test-Path $exeCandidate) {
      $resolvedIcon = (Resolve-Path $exeCandidate).Path
    } else {
      throw "아이콘 파일(assets\synapse.ico 또는 bin\snc.exe)을 찾을 수 없습니다."
    }
  }

  # .ico 파일은 따옴표 없이 경로 자체를, .exe는 경로,0 형태로 등록해야 Windows 11 탐색기 호환성이 가장 높음
  if ($resolvedIcon.ToLower().EndsWith('.ico')) {
    $iconSpec = "$resolvedIcon,0"
  } else {
    $iconSpec = "$resolvedIcon,0"
  }
  $openCmd = Find-DefaultEditorCommand

  foreach ($m in $mappings) {
    $extKey = Join-Path $classesRoot $m.Ext
    $owpKey = Join-Path $extKey 'OpenWithProgids'
    $progKey = Join-Path $classesRoot $m.ProgId
    $iconKey = Join-Path $progKey 'DefaultIcon'
    $cmdKey = Join-Path $progKey 'shell\open\command'

    New-Item -Path $extKey -Force | Out-Null
    Set-ItemProperty -Path $extKey -Name '(default)' -Value $m.ProgId
    if ($m.Perceived -ne '') {
      Set-ItemProperty -Path $extKey -Name 'PerceivedType' -Value $m.Perceived
    }
    if ($m.Mime -ne '') {
      Set-ItemProperty -Path $extKey -Name 'Content Type' -Value $m.Mime
    }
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

    $ucPath = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\$($m.Ext)\UserChoice"
    if (Test-Path $ucPath) {
      $ucProg = (Get-ItemProperty -Path $ucPath -Name 'ProgId' -ErrorAction SilentlyContinue).ProgId
      if ($ucProg -and $ucProg -ne $m.ProgId) {
        Write-Warning "$($m.Ext) 확장자에 기존 기본 앱($ucProg)이 고정되어 있어 탐색기에서 해당 앱 아이콘이 우선 표시될 수 있습니다."
      }
    }
  }

  Invoke-ShellAssocRefresh

  if ($RebuildIconCache) {
    Write-Output '[synapse-icon] Windows 탐색기 아이콘 캐시 DB(iconcache_*.db)를 재생성합니다...'
    Stop-Process -Name explorer -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 800
    $cacheDir = Join-Path $env:LOCALAPPDATA 'Microsoft\Windows\Explorer'
    Get-ChildItem -Path $cacheDir -Filter 'iconcache*.db' -Force -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
    Start-Process explorer.exe
    Start-Sleep -Milliseconds 500
    Invoke-ShellAssocRefresh
  }

  Write-Output "[synapse-icon] 등록 완료: .sn / .snb -> $iconSpec (열기: $openCmd)"
  exit 0
} catch {
  Write-Error "[synapse-icon] 아이콘 등록 처리 중 오류가 발생했습니다: $($_.Exception.Message)"
  exit 1
}
