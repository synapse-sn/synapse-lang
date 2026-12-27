---
id: deploy-risk-score
kind: score
version: 1
description: 프로덕션 배포 변경사항의 위험도를 1(low)~4(critical) 순서형 등급으로 평가합니다.
threshold: 62
escalate_band: [0.20, 0.55]
calibration_target_ece: 0.06
tags: ["devops", "release", "risk"]
rubric_levels:
  - level: 1
    label: low
    description: 문서·오타·주석·CSS 스타일·테스트 파일만 변경하는 무위험 배포
    anchors:
      - "README 오타 수정 및 주석 문서 업데이트"
      - "버튼 색상 CSS 스타일 및 텍스트 문구 오타 교정"
      - "단위 테스트 픽스처 추가 및 포맷팅 정리"
    symbolic_guards:
      - expr: "files_changed <= 3 && db_migration == false && touches_auth == false"
        effect: "bias:+40"
  - level: 2
    label: medium
    description: 일반 UI 컴포넌트 또는 격리된 신규 API 엔드포인트 추가
    anchors:
      - "대시보드 통계 차트 UI 컴포넌트 추가 및 필터 개선"
      - "신규 조회용 GET API 엔드포인트와 캐시 헤더 추가"
      - "비핵심 백그라운드 리포트 생성 로직 리팩터링"
  - level: 3
    label: high
    description: 결제·인증·권한 로직 변경 또는 대규모 핵심 모듈 리팩터링
    anchors:
      - "OAuth2 인증 토큰 검증 및 권한 미들웨어 핵심 로직 변경"
      - "결제 정산 파이프라인 및 웹훅 서명 검증 대규모 수정"
      - "핵심 코어 40개 파일 동시 리팩터링 및 워커 풀 교체"
    symbolic_guards:
      - expr: "touches_auth == true || files_changed >= 30"
        effect: "bias:+45"
  - level: 4
    label: critical
    description: 운영 DB 파괴적 마이그레이션, 스키마 DROP/ALTER, 무중단 불가 인프라 교체
    anchors:
      - "프로덕션 운영 DB 스키마 마이그레이션 및 테이블 DROP 컬럼 삭제"
      - "마스터 데이터베이스 샤딩 전환 및 다운타임 발생 인프라 전면 교체"
      - "결제 원장 테이블 ALTER 마이그레이션과 롤백 불가 데이터 이전"
    symbolic_guards:
      - expr: "db_migration == true && destructive_ddl == true"
        effect: "bias:+90"
---

## 경계 반례
- "README 문서 오타 수정" -> 1 | state={"files_changed": 1, "db_migration": false, "touches_auth": false}
- "대시보드 신규 필터 컴포넌트 추가" -> 2 | state={"files_changed": 5, "db_migration": false, "touches_auth": false}
- "인증 토큰 미들웨어 로직 전면 개편" -> 3 | state={"files_changed": 18, "db_migration": false, "touches_auth": true}
- "운영 DB 결제 테이블 DROP 및 비가역 마이그레이션" -> 4 | state={"files_changed": 12, "db_migration": true, "destructive_ddl": true}
