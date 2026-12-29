<#
.SYNOPSIS
  Synapse Lang 통합 보안 검증 실행기 (내부 sn-sec + 독립 퍼저 + 외부 표준 도구)
.DESCRIPTION
  1) 내부 도구: sn-sec (순수 .sn 0-dep 보안 검사기 + SARIF), snc verify --strict, scripts/sec_fuzz.py, ratchet_gate.py --with-security
  2) 외부 언어 검증: pefile PE64 하드닝(DEP/NX/ASLR/RWX=0), wasm-tools validate + wasmtime 독립 교차 실행
  3) 외부 공급망/시크릿: gitleaks(전체 Git 이력), osv-scanner, cargo clippy, cargo audit, cargo deny, bun audit
#>
param(
  [switch]$Strict,
  [int]$FuzzCases = 40,
  [string]$WikiDir = 'D:\synapse-lang-wiki',
  [string]$SarifOut = 'build\sn-sec.sarif'
)

$ErrorActionPreference = 'Continue'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

# 사용자 설치 경로 보강 (winget Links / .cargo/bin)
$extraPaths = @(
  (Join-Path $env:USERPROFILE '.cargo\bin'),
  (Join-Path $env:LOCALAPPDATA 'Microsoft\WinGet\Links')
)
foreach ($ep in $extraPaths) {
  if ((Test-Path $ep) -and ($env:Path -notlike "*$ep*")) {
    $env:Path = "$ep;$env:Path"
  }
}

$results = @()
$failed = 0

function Run-Check {
  param([string]$Name, [scriptblock]$Action)
  Write-Host "`n=== [$Name] ===" -ForegroundColor Cyan
  $sw = [System.Diagnostics.Stopwatch]::StartNew()
  try {
    $global:LASTEXITCODE = 0
    & $Action
    $rc = if ($null -eq $LASTEXITCODE) { 0 } else { [int]$LASTEXITCODE }
  } catch {
    Write-Host "ERROR: $_" -ForegroundColor Red
    $rc = 1
  }
  $sw.Stop()
  $st = if ($rc -eq 0) { 'PASS' } elseif ($rc -eq -2) { 'SKIP' } else { 'FAIL' }
  if ($st -eq 'FAIL' -or ($Strict -and $st -eq 'SKIP')) { $script:failed++ }
  $script:results += [pscustomobject]@{ Check = $Name; Status = $st; Code = $rc; Ms = $sw.ElapsedMilliseconds }
  Write-Host "-> $st (rc=$rc, $($sw.ElapsedMilliseconds)ms)"
}

New-Item -ItemType Directory -Force -Path build | Out-Null

# [내부 1] 컴파일러 & sn-sec 엄격 정적 증명 (--strict --forbid-unsafe)
Run-Check 'Internal: snc verify --strict --forbid-unsafe (snc + sn-sec + std/island)' {
  .\bin\snc.exe verify selfhost\snc_self.sn --strict --forbid-unsafe
  if ($LASTEXITCODE -ne 0) { return }
  .\bin\snc.exe verify tools\sn_sec\main.sn --strict --forbid-unsafe
  if ($LASTEXITCODE -ne 0) { return }
  .\bin\snc.exe verify std\island.sn --strict --forbid-unsafe
}

# [내부 2] 순수 .sn 보안 검사기 sn-sec 빌드 + 전수 스캔 + SARIF 2.1.0
Run-Check 'Internal: sn-sec (pure .sn scanner + binary W^X + SARIF)' {
  .\bin\snc.exe build tools\sn_sec\main.sn --release -o build\sn-sec.exe
  if ($LASTEXITCODE -ne 0) { return }
  $mf = Join-Path $env:TEMP 'sn_sec_audit_manifest.txt'
  $fl = @()
  $fl += Get-ChildItem selfhost\*.sn, std\*.sn, tools\sn_sec\*.sn, scripts\*, .github\workflows\*.yml | Select-Object -ExpandProperty FullName
  if (Test-Path (Join-Path $WikiDir 'src')) {
    $fl += Get-ChildItem (Join-Path $WikiDir 'src') -Recurse -File | Select-Object -ExpandProperty FullName
  }
  if (Test-Path (Join-Path $WikiDir '.github\workflows')) {
    $fl += Get-ChildItem (Join-Path $WikiDir '.github\workflows\*.yml') -File | Select-Object -ExpandProperty FullName
  }
  $fl | Set-Content $mf -Encoding UTF8
  .\build\sn-sec.exe --list $mf --bin bin\snc.exe --bin build\sn-sec.exe --sarif $SarifOut
  $rc = $LASTEXITCODE
  Remove-Item -Force $mf -ErrorAction SilentlyContinue
  $global:LASTEXITCODE = $rc
}

# [내부 3] 4-트랙 독립 보안 퍼저 (전처리기·VM샌드박스·.snb역직렬화·WASM)
Run-Check "Internal+External: scripts/sec_fuzz.py (--cases $FuzzCases)" {
  python scripts\sec_fuzz.py --cases $FuzzCases --seed 2026
}

# [내부 4] Ratchet 단조 품질 + 보안 게이트
Run-Check 'Internal: scripts/ratchet_gate.py --with-security' {
  python scripts\ratchet_gate.py --with-security
}

# [외부 1] PE64 바이너리 하드닝 외부 검증 (pefile: RWX=0, PE 구조 정합성)
Run-Check 'External: pefile PE64 binary hardening (snc.exe + sn-sec.exe)' {
  python -c "import pefile, sys; bad=[]
for p in ('bin/snc.exe', 'build/sn-sec.exe'):
    pe = pefile.PE(p, fast_load=False)
    rwx = [s.Name.decode(errors='ignore').strip('\x00') for s in pe.sections if (s.Characteristics & 0xA0000000) == 0xA0000000]
    dllc = pe.OPTIONAL_HEADER.DllCharacteristics
    print(f'  {p}: sections={len(pe.sections)} rwx={rwx} NX={bool(dllc&0x100)} ASLR={bool(dllc&0x40)}')
    if rwx: bad.append((p, rwx))
sys.exit(1 if bad else 0)"
}

# [외부 2] Bytecode Alliance wasm-tools validate + wasmtime 독립 교차 실행
Run-Check 'External: wasm-tools validate + wasmtime cross-exec' {
  $wt = Get-Command wasm-tools -ErrorAction SilentlyContinue
  $wm = Get-Command wasmtime -ErrorAction SilentlyContinue
  if (-not $wt -or -not $wm) { Write-Host 'wasm-tools or wasmtime missing'; $global:LASTEXITCODE = -2; return }
  $tmpw = Join-Path $env:TEMP 'sn_ext_wasm_chk'
  New-Item -ItemType Directory -Force -Path $tmpw | Out-Null
  $tests = @('tests\v6_2_wasm_simd_ctfe_test.sn', 'tests\v6_2_ctfe_qspec_test.sn', 'tests\v6_2_security_hardening_test.sn')
  $err = 0
  foreach ($t in $tests) {
    $bn = [IO.Path]::GetFileNameWithoutExtension($t)
    $wo = Join-Path $tmpw "$bn.wasm"
    .\bin\snc.exe build $t --target wasm --release -o $wo | Out-Null
    if ($LASTEXITCODE -ne 0) { $err = 1; break }
    & $wt.Source validate $wo
    if ($LASTEXITCODE -ne 0) { $err = 1; break }
    $out = ((& $wm.Source run --invoke main $wo 2>$null) | Out-String).Trim()
    Write-Host "  wasmtime $bn => $out"
    if ($LASTEXITCODE -ne 0 -or $out -ne '0') { $err = 1; break }
  }
  Remove-Item -Recurse -Force $tmpw -ErrorAction SilentlyContinue
  $global:LASTEXITCODE = $err
}

# [외부 3] Gitleaks 전체 Git 이력 시크릿 스캔
Run-Check 'External: gitleaks (synapse-lang + wiki full git history)' {
  $gl = Get-Command gitleaks -ErrorAction SilentlyContinue
  if (-not $gl) { Write-Host 'gitleaks missing'; $global:LASTEXITCODE = -2; return }
  & $gl.Source detect --source $root --config (Join-Path $root '.gitleaks.toml') --no-banner --redact
  if ($LASTEXITCODE -ne 0) { return }
  if (Test-Path (Join-Path $WikiDir '.git')) {
    & $gl.Source detect --source $WikiDir --no-banner --redact
  }
}

# [외부 4] Google OSV-Scanner (Cargo.lock + bun.lock + package.json)
Run-Check 'External: osv-scanner (Cargo.lock + wiki lockfiles)' {
  $osv = Get-Command osv-scanner -ErrorAction SilentlyContinue
  if (-not $osv) { Write-Host 'osv-scanner missing'; $global:LASTEXITCODE = -2; return }
  $cargoLock = Join-Path $root 'Cargo.lock'
  $hasExtCrate = Select-String -Path $cargoLock -Pattern '^source\s*=' -Quiet
  & $osv.Source scan source -L $cargoLock
  $rcCargo = $LASTEXITCODE
  if ($rcCargo -eq 128 -and -not $hasExtCrate) {
    Write-Host '  Cargo.lock: 0 external crates (100% 0-dep workspace verified)'
    $global:LASTEXITCODE = 0
  } elseif ($rcCargo -ne 0) {
    $global:LASTEXITCODE = $rcCargo
    return
  }
  $wlock = Join-Path $WikiDir 'bun.lock'
  if (Test-Path $wlock) {
    & $osv.Source scan source -L $wlock
  }
}

# [외부 5] Rust 워크스페이스 clippy + cargo-audit + cargo-deny
Run-Check 'External: cargo clippy + cargo-audit + cargo-deny' {
  cargo clippy --workspace --all-targets -- -D warnings
  if ($LASTEXITCODE -ne 0) { return }
  $ca = Get-Command cargo-audit -ErrorAction SilentlyContinue
  $cd = Get-Command cargo-deny -ErrorAction SilentlyContinue
  if ($ca) { cargo audit; if ($LASTEXITCODE -ne 0) { return } } else { Write-Host 'cargo-audit missing'; $global:LASTEXITCODE = -2; return }
  if ($cd) { cargo deny check advisories licenses sources; if ($LASTEXITCODE -ne 0) { return } } else { Write-Host 'cargo-deny missing'; $global:LASTEXITCODE = -2; return }
}

# [외부 6] Bun 의존성 CVE 감사 (wiki)
Run-Check 'External: bun audit (synapse-lang-wiki)' {
  if (-not (Test-Path (Join-Path $WikiDir 'package.json'))) { $global:LASTEXITCODE = -2; return }
  Push-Location $WikiDir
  bun audit
  $rc = $LASTEXITCODE
  Pop-Location
  $global:LASTEXITCODE = $rc
}

Write-Host "`n================ SECURITY AUDIT SUMMARY ================" -ForegroundColor Yellow
$results | Format-Table -AutoSize
if ($failed -gt 0) {
  Write-Host "AUDIT FAILED ($failed checks)" -ForegroundColor Red
  exit 1
}
Write-Host "ALL SECURITY AUDIT CHECKS PASSED" -ForegroundColor Green
exit 0
