---
id: support-routing
kind: choice
version: 1
description: 고객 문의를 4개 전담 부서(billing / technical_support / shipping / refund_policy) 중 하나로 분류합니다.
threshold: 64
escalate_band: [0.20, 0.62]
calibration_target_ece: 0.05
tags: ["routing", "support"]
options:
  - key: billing
    description: 결제, 카드 청구, 영수증, 중복결제, 정기구독 요금 문의
    aliases: ["결제문의", "영수증", "중복결제", "billing", "invoice"]
    should_trigger:
      - "신용카드 결제가 두 번 중복 청구되었습니다 영수증 확인해 주세요"
      - "정기구독 요금 인보이스와 세금계산서 발급 부탁합니다"
      - "자동결제 카드 변경 및 청구 내역 조회하고 싶어요"
      - "결제 실패 오류가 떠서 요금 납부가 안 됩니다"
    should_not_trigger:
      - "택배 배송이 일주일째 멈춰 있어요"
      - "앱이 실행하자마자 크래시 납니다"
  - key: technical_support
    description: 앱 오류, 크래시, 로그인 장애, API 500 에러, 기술 지원
    aliases: ["기술지원", "버그신고", "앱오류", "500에러"]
    should_trigger:
      - "로그인 버튼을 누르면 500 서버 에러가 뜨고 접속이 안 됩니다"
      - "윈도우 앱 업데이트 후 실행하자마자 크래시로 꺼집니다"
      - "API 호출 시 타임아웃 오류와 인증 토큰 실패가 반복됩니다"
      - "화면이 먹통이 되고 무한 로딩 버그가 발생합니다"
    should_not_trigger:
      - "카드 영수증 발급해 주세요"
      - "운송장 번호 조회 부탁해요"
  - key: shipping
    description: 택배 배송, 운송장 추적, 배송 지연, 분실, 주소 변경
    aliases: ["배송조회", "운송장", "택배지연", "shipping"]
    should_trigger:
      - "운송장 번호가 등록됐는데 택배가 5일째 이동하지 않고 지연됩니다"
      - "배송지 주소를 잘못 입력해서 출고 전에 변경하고 싶어요"
      - "물건이 배송 완료로 뜨는데 문 앞에 택배가 분실되었습니다"
      - "해외 직구 물류 통관 및 도착 예정일이 궁금합니다"
    should_not_trigger:
      - "구독 결제 취소하고 환불해 주세요"
      - "서버 API 500 오류 문의입니다"
  - key: refund_policy
    description: 반품, 환불, 청약철회, 단순 변심 교환 규정 문의
    aliases: ["반품문의", "환불규정", "청약철회"]
    should_trigger:
      - "개봉한 상품 단순 변심 반품과 환불 규정이 어떻게 되나요"
      - "구매 후 14일 이내 미개봉 제품 청약철회 반품 접수합니다"
      - "상품이 마음에 들지 않아 환불 절차를 안내받고 싶습니다"
      - "반품 수거 완료 후 환불금 입금 일정이 궁금합니다"
    should_not_trigger:
      - "세금계산서 발행 요청합니다"
      - "모바일 앱 크래시 로그 첨부합니다"
---

## 경계 반례
- "카드 이중 결제된 내역 확인 부탁드립니다" -> billing
- "앱 로그인 자체가 먹통이라 접속 불가합니다" -> technical_support
- "송장 번호 추적이 안 되고 택배가 분실된 것 같습니다" -> shipping
- "제품 반품 접수 후 환불 규정 확인하고 싶어요" -> refund_policy
