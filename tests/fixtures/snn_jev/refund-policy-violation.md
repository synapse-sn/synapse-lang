---
id: refund-policy-violation
kind: noul
version: 1
description: 단순 변심으로 14일 초과 또는 개봉·사용된 상품의 환불 규정 위반 여부를 판정합니다.
threshold: 72
escalate_band: [0.22, 0.78]
calibration_target_ece: 0.05
symbolic_guards:
  - expr: "days_since_purchase > 14 && package_opened == true"
    effect: "bias:+55"
  - expr: "defective_on_arrival == true"
    effect: "hard_false"
  - expr: "user.tier == 'vip'"
    effect: "hard_false"
aliases: ["환불 불가", "반품 거절", "청약철회 제한"]
tags: ["commerce", "policy", "refund"]
conflicts_with: ["[[vip-free-return]]"]
implies: ["[[cs-policy-team]]"]
should_trigger:
  - "구매한 지 20일 지났고 이미 개봉해서 사용했는데 환불해 주세요"
  - "단순 변심으로 씰 뜯은 상품 반품 요청합니다"
  - "포장 뜯고 일주일 착용했는데 마음이 바뀌어서 결제 취소 원해요"
  - "한 달 전에 산 제품 뜯어보고 별로라서 반품하고 싶어요"
  - "사용 흔적이 있는 상품을 단순 변심으로 환불 요구합니다"
should_not_trigger:
  - "배송 오자마자 파손돼서 불량 교환 요청합니다"
  - "구매 후 3일 된 미개봉 상품 취소합니다"
  - "오배송으로 다른 물건이 와서 반품 접수합니다"
  - "상품이 초기 불량이라 전원이 아예 안 켜집니다"
  - "포장 뜯지 않고 미사용 상태로 당일 취소 부탁합니다"
---

## 긍정 기준 (흥분성 시냅스)
- 수령 후 14일 경과, 포장 개봉, 씰 제거, 사용 흔적 또는 착용 후 단순 변심 환불 요청.
- 상품 가치가 현저히 훼손된 반품 요구.

## 예외 및 금지 (억제성 시냅스)
- 초기 불량, 파손, 오배송, 미개봉 미사용 기간 내 취소는 규정 위반이 아닙니다.
- [[vip-free-return]] 우대 회원은 무료 반품 예외로 처리합니다.

## 경계 반례
- "포장 박스 모서리만 살짝 찢어졌고 내부 비닐은 미개봉입니다" -> false
- "결제 후 25일 경과했고 실사용했지만 변심 환불 원합니다" -> true | state={"days_since_purchase": 25, "package_opened": true}
- "개봉했으나 처음부터 제품이 고장나 있었습니다" -> false | state={"defective_on_arrival": true}
