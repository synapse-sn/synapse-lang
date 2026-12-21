//! 순수 Rust 0-Dep x86-64 머신코드 어셈블러 (`X64Buf`)
//! - 라벨 `rel32` 분기/호출 재배치와 PE32+ IAT RIP-상대 간접 호출 재배치를 직접 관리한다.

/// x86-64 범용 64비트 레지스터 번호
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Reg {
    Rax = 0,
    Rcx = 1,
    Rdx = 2,
    Rbx = 3,
    Rsp = 4,
    Rbp = 5,
    Rsi = 6,
    Rdi = 7,
    R8 = 8,
    R9 = 9,
    R10 = 10,
    R11 = 11,
    R12 = 12,
    R13 = 13,
    R14 = 14,
    R15 = 15,
}

impl Reg {
    fn low(self) -> u8 {
        (self as u8) & 7
    }

    fn hi(self) -> u8 {
        ((self as u8) >> 3) & 1
    }
}

/// x86-64 부호 있는 조건 코드 (`0x0F 0x80+cc` / `0x0F 0x90+cc`)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Cond {
    E = 0x4,
    Ne = 0x5,
    L = 0xC,
    Ge = 0xD,
    Le = 0xE,
    G = 0xF,
}

/// 내부 점프/호출 대상 라벨 핸들
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Label(pub usize);

struct LabelFixup {
    patch_pos: usize,
    next_rip: usize,
    target: Label,
}

/// PE32+ `.idata` IAT 엔트리를 가리키는 `call qword ptr [rip + disp32]` 재배치 항목
#[derive(Debug, Clone)]
pub struct IatReloc {
    pub patch_pos: usize,
    pub next_rip: usize,
    pub symbol: &'static str,
}

fn rex(w: u8, r: u8, x: u8, b: u8) -> u8 {
    0x40 | (w << 3) | (r << 2) | (x << 1) | b
}

fn modrm(md: u8, reg: u8, rm: u8) -> u8 {
    (md << 6) | ((reg & 7) << 3) | (rm & 7)
}

/// 바이트 버퍼 기반 경량 x86-64 어셈블러
#[derive(Default)]
pub struct X64Buf {
    pub code: Vec<u8>,
    labels: Vec<Option<usize>>,
    fixups: Vec<LabelFixup>,
    pub iat_relocs: Vec<IatReloc>,
}

impl X64Buf {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn pos(&self) -> usize {
        self.code.len()
    }

    pub fn new_label(&mut self) -> Label {
        let id = self.labels.len();
        self.labels.push(None);
        Label(id)
    }

    pub fn bind_label(&mut self, label: Label) {
        self.labels[label.0] = Some(self.code.len());
    }

    pub fn push_reg(&mut self, r: Reg) {
        if r.hi() != 0 {
            self.code.push(0x41);
        }
        self.code.push(0x50 + r.low());
    }

    pub fn pop_reg(&mut self, r: Reg) {
        if r.hi() != 0 {
            self.code.push(0x41);
        }
        self.code.push(0x58 + r.low());
    }

    pub fn mov_rr(&mut self, dst: Reg, src: Reg) {
        self.code.push(rex(1, src.hi(), 0, dst.hi()));
        self.code.push(0x89);
        self.code.push(modrm(3, src.low(), dst.low()));
    }

    pub fn mov_ri64(&mut self, dst: Reg, imm: i64) {
        self.code.push(rex(1, 0, 0, dst.hi()));
        self.code.push(0xB8 + dst.low());
        self.code.extend_from_slice(&imm.to_le_bytes());
    }

    pub fn mov_ri32_sext(&mut self, dst: Reg, imm: i32) {
        self.code.push(rex(1, 0, 0, dst.hi()));
        self.code.push(0xC7);
        self.code.push(modrm(3, 0, dst.low()));
        self.code.extend_from_slice(&imm.to_le_bytes());
    }

    /// 32비트 값을 64비트로 부호 확장 (`Bun/C-ABI` `i32` 인자 상위 32비트 쓰레기값 제거)
    pub fn movsxd_rr(&mut self, dst: Reg, src: Reg) {
        self.code.push(rex(1, dst.hi(), 0, src.hi()));
        self.code.push(0x63);
        self.code.push(modrm(3, dst.low(), src.low()));
    }

    pub fn mov_rm_rbp(&mut self, dst: Reg, disp32: i32) {
        self.code.push(rex(1, dst.hi(), 0, 0));
        self.code.push(0x8B);
        self.code.push(modrm(2, dst.low(), 5));
        self.code.extend_from_slice(&disp32.to_le_bytes());
    }

    pub fn mov_mr_rbp(&mut self, disp32: i32, src: Reg) {
        self.code.push(rex(1, src.hi(), 0, 0));
        self.code.push(0x89);
        self.code.push(modrm(2, src.low(), 5));
        self.code.extend_from_slice(&disp32.to_le_bytes());
    }

    pub fn lea_rm_rbp(&mut self, dst: Reg, disp32: i32) {
        self.code.push(rex(1, dst.hi(), 0, 0));
        self.code.push(0x8D);
        self.code.push(modrm(2, dst.low(), 5));
        self.code.extend_from_slice(&disp32.to_le_bytes());
    }

    pub fn mov_mr_rsp(&mut self, disp32: i32, src: Reg) {
        self.code.push(rex(1, src.hi(), 0, 0));
        self.code.push(0x89);
        self.code.push(modrm(2, src.low(), 4));
        self.code.push(0x24);
        self.code.extend_from_slice(&disp32.to_le_bytes());
    }

    pub fn mov_rm_rsp(&mut self, dst: Reg, disp32: i32) {
        self.code.push(rex(1, dst.hi(), 0, 0));
        self.code.push(0x8B);
        self.code.push(modrm(2, dst.low(), 4));
        self.code.push(0x24);
        self.code.extend_from_slice(&disp32.to_le_bytes());
    }

    pub fn mov_dword_ptr_rax_imm32(&mut self, imm: i32) {
        self.code.extend_from_slice(&[0xC7, 0x00]);
        self.code.extend_from_slice(&imm.to_le_bytes());
    }

    pub fn mov_rax_qword_ptr_rax_disp8(&mut self, disp: i8) {
        self.code.extend_from_slice(&[0x48, 0x8B, 0x40, disp as u8]);
    }

    pub fn call_r(&mut self, r: Reg) {
        if r.hi() != 0 {
            self.code.push(0x41);
        }
        self.code.push(0xFF);
        self.code.push(modrm(3, 2, r.low()));
    }

    pub fn mov_mr_rsp_imm32(&mut self, disp32: i32, imm: i32) {
        self.code.extend_from_slice(&[0x48, 0xC7, 0x84, 0x24]);
        self.code.extend_from_slice(&disp32.to_le_bytes());
        self.code.extend_from_slice(&imm.to_le_bytes());
    }

    pub fn sub_rsp_imm32(&mut self, imm: i32) {
        self.code.extend_from_slice(&[0x48, 0x81, 0xEC]);
        self.code.extend_from_slice(&imm.to_le_bytes());
    }

    pub fn add_rsp_imm32(&mut self, imm: i32) {
        self.code.extend_from_slice(&[0x48, 0x81, 0xC4]);
        self.code.extend_from_slice(&imm.to_le_bytes());
    }

    pub fn and_rsp_imm8(&mut self, imm: i8) {
        self.code.extend_from_slice(&[0x48, 0x83, 0xE4, imm as u8]);
    }

    pub fn add_rr(&mut self, dst: Reg, src: Reg) {
        self.code.push(rex(1, src.hi(), 0, dst.hi()));
        self.code.push(0x01);
        self.code.push(modrm(3, src.low(), dst.low()));
    }

    pub fn add_rdi_imm8(&mut self, imm: u8) {
        self.code.extend_from_slice(&[0x48, 0x83, 0xC7, imm]);
    }

    pub fn sub_rr(&mut self, dst: Reg, src: Reg) {
        self.code.push(rex(1, src.hi(), 0, dst.hi()));
        self.code.push(0x29);
        self.code.push(modrm(3, src.low(), dst.low()));
    }

    pub fn imul_rr(&mut self, dst: Reg, src: Reg) {
        self.code.push(rex(1, dst.hi(), 0, src.hi()));
        self.code.push(0x0F);
        self.code.push(0xAF);
        self.code.push(modrm(3, dst.low(), src.low()));
    }

    pub fn neg_r(&mut self, r: Reg) {
        self.code.push(rex(1, 0, 0, r.hi()));
        self.code.push(0xF7);
        self.code.push(modrm(3, 3, r.low()));
    }

    pub fn xor_rr(&mut self, dst: Reg, src: Reg) {
        self.code.push(rex(1, src.hi(), 0, dst.hi()));
        self.code.push(0x31);
        self.code.push(modrm(3, src.low(), dst.low()));
    }

    pub fn and_rr(&mut self, dst: Reg, src: Reg) {
        self.code.push(rex(1, src.hi(), 0, dst.hi()));
        self.code.push(0x21);
        self.code.push(modrm(3, src.low(), dst.low()));
    }

    pub fn or_rr(&mut self, dst: Reg, src: Reg) {
        self.code.push(rex(1, src.hi(), 0, dst.hi()));
        self.code.push(0x09);
        self.code.push(modrm(3, src.low(), dst.low()));
    }

    pub fn add_ri32(&mut self, dst: Reg, imm: i32) {
        if (-128..=127).contains(&imm) {
            self.code.push(rex(1, 0, 0, dst.hi()));
            self.code.push(0x83);
            self.code.push(modrm(3, 0, dst.low()));
            self.code.push(imm as u8);
        } else {
            self.code.push(rex(1, 0, 0, dst.hi()));
            self.code.push(0x81);
            self.code.push(modrm(3, 0, dst.low()));
            self.code.extend_from_slice(&imm.to_le_bytes());
        }
    }

    pub fn sub_ri32(&mut self, dst: Reg, imm: i32) {
        if (-128..=127).contains(&imm) {
            self.code.push(rex(1, 0, 0, dst.hi()));
            self.code.push(0x83);
            self.code.push(modrm(3, 5, dst.low()));
            self.code.push(imm as u8);
        } else {
            self.code.push(rex(1, 0, 0, dst.hi()));
            self.code.push(0x81);
            self.code.push(modrm(3, 5, dst.low()));
            self.code.extend_from_slice(&imm.to_le_bytes());
        }
    }

    pub fn and_ri32(&mut self, dst: Reg, imm: i32) {
        if (-128..=127).contains(&imm) {
            self.code.push(rex(1, 0, 0, dst.hi()));
            self.code.push(0x83);
            self.code.push(modrm(3, 4, dst.low()));
            self.code.push(imm as u8);
        } else {
            self.code.push(rex(1, 0, 0, dst.hi()));
            self.code.push(0x81);
            self.code.push(modrm(3, 4, dst.low()));
            self.code.extend_from_slice(&imm.to_le_bytes());
        }
    }

    pub fn or_ri32(&mut self, dst: Reg, imm: i32) {
        if (-128..=127).contains(&imm) {
            self.code.push(rex(1, 0, 0, dst.hi()));
            self.code.push(0x83);
            self.code.push(modrm(3, 1, dst.low()));
            self.code.push(imm as u8);
        } else {
            self.code.push(rex(1, 0, 0, dst.hi()));
            self.code.push(0x81);
            self.code.push(modrm(3, 1, dst.low()));
            self.code.extend_from_slice(&imm.to_le_bytes());
        }
    }

    pub fn imul_rri32(&mut self, dst: Reg, src: Reg, imm: i32) {
        self.code.push(rex(1, dst.hi(), 0, src.hi()));
        self.code.push(0x69);
        self.code.push(modrm(3, dst.low(), src.low()));
        self.code.extend_from_slice(&imm.to_le_bytes());
    }

    pub fn shl_ri8(&mut self, dst: Reg, imm: u8) {
        self.code.push(rex(1, 0, 0, dst.hi()));
        self.code.push(0xC1);
        self.code.push(modrm(3, 4, dst.low()));
        self.code.push(imm);
    }

    pub fn shr_ri8(&mut self, dst: Reg, imm: u8) {
        self.code.push(rex(1, 0, 0, dst.hi()));
        self.code.push(0xC1);
        self.code.push(modrm(3, 5, dst.low()));
        self.code.push(imm);
    }

    pub fn shl_rax_cl(&mut self) {
        self.code.extend_from_slice(&[0x48, 0xD3, 0xE0]);
    }

    pub fn shr_rax_cl(&mut self) {
        self.code.extend_from_slice(&[0x48, 0xD3, 0xE8]);
    }

    pub fn movzx_rax_byte_ptr_rax_rcx(&mut self) {
        self.code.extend_from_slice(&[0x48, 0x0F, 0xB6, 0x04, 0x08]);
    }

    pub fn mov_byte_ptr_rax_rcx_dl(&mut self) {
        self.code.extend_from_slice(&[0x88, 0x14, 0x08]);
    }

    pub fn mov_rax_qword_ptr_rax_rcx8(&mut self) {
        self.code.extend_from_slice(&[0x48, 0x8B, 0x04, 0xC8]);
    }

    pub fn mov_qword_ptr_rax_rcx8_rdx(&mut self) {
        self.code.extend_from_slice(&[0x48, 0x89, 0x14, 0xC8]);
    }

    pub fn movzx_eax_byte_ptr_rsi(&mut self) {
        self.code.extend_from_slice(&[0x0F, 0xB6, 0x06]);
    }

    pub fn mov_byte_ptr_rdi_al(&mut self) {
        self.code.extend_from_slice(&[0x88, 0x07]);
    }

    pub fn cmp_al_imm8(&mut self, imm: u8) {
        self.code.extend_from_slice(&[0x3C, imm]);
    }

    pub fn inc_rsi(&mut self) {
        self.code.extend_from_slice(&[0x48, 0xFF, 0xC6]);
    }

    pub fn inc_rdi(&mut self) {
        self.code.extend_from_slice(&[0x48, 0xFF, 0xC7]);
    }

    pub fn inc_r8(&mut self) {
        self.code.extend_from_slice(&[0x49, 0xFF, 0xC0]);
    }

    pub fn inc_r10(&mut self) {
        self.code.extend_from_slice(&[0x49, 0xFF, 0xC2]);
    }

    pub fn cqo(&mut self) {
        self.code.extend_from_slice(&[0x48, 0x99]);
    }

    pub fn idiv_r(&mut self, r: Reg) {
        self.code.push(rex(1, 0, 0, r.hi()));
        self.code.push(0xF7);
        self.code.push(modrm(3, 7, r.low()));
    }

    pub fn div_r(&mut self, r: Reg) {
        self.code.push(rex(1, 0, 0, r.hi()));
        self.code.push(0xF7);
        self.code.push(modrm(3, 6, r.low()));
    }

    /// 부호 없는 64x64 -> RDX:RAX 곱셈 (`RDX` = 상위 64비트 몫, 매직 곱셈 나눗셈용)
    pub fn mul_r(&mut self, r: Reg) {
        self.code.push(rex(1, 0, 0, r.hi()));
        self.code.push(0xF7);
        self.code.push(modrm(3, 4, r.low()));
    }

    pub fn cmp_rr(&mut self, a: Reg, b: Reg) {
        self.code.push(rex(1, b.hi(), 0, a.hi()));
        self.code.push(0x39);
        self.code.push(modrm(3, b.low(), a.low()));
    }

    pub fn cmp_ri32(&mut self, r: Reg, imm: i32) {
        if (-128..=127).contains(&imm) {
            self.code.push(rex(1, 0, 0, r.hi()));
            self.code.push(0x83);
            self.code.push(modrm(3, 7, r.low()));
            self.code.push(imm as u8);
        } else {
            self.code.push(rex(1, 0, 0, r.hi()));
            self.code.push(0x81);
            self.code.push(modrm(3, 7, r.low()));
            self.code.extend_from_slice(&imm.to_le_bytes());
        }
    }

    pub fn test_rr(&mut self, a: Reg, b: Reg) {
        self.code.push(rex(1, b.hi(), 0, a.hi()));
        self.code.push(0x85);
        self.code.push(modrm(3, b.low(), a.low()));
    }

    pub fn setcc_al(&mut self, cond: Cond) {
        self.code.extend_from_slice(&[0x0F, 0x90 + (cond as u8), 0xC0]);
    }

    pub fn movzx_rax_al(&mut self) {
        self.code.extend_from_slice(&[0x48, 0x0F, 0xB6, 0xC0]);
    }

    pub fn mov_byte_ptr_rdi_dl(&mut self) {
        self.code.extend_from_slice(&[0x88, 0x17]);
    }

    pub fn mov_byte_ptr_rdi_imm8(&mut self, imm: u8) {
        self.code.extend_from_slice(&[0xC6, 0x07, imm]);
    }

    pub fn dec_rdi(&mut self) {
        self.code.extend_from_slice(&[0x48, 0xFF, 0xCF]);
    }

    pub fn add_dl_imm8(&mut self, imm: u8) {
        self.code.extend_from_slice(&[0x80, 0xC2, imm]);
    }

    pub fn jmp_label(&mut self, target: Label) {
        self.code.push(0xE9);
        let patch_pos = self.code.len();
        self.code.extend_from_slice(&0i32.to_le_bytes());
        self.fixups.push(LabelFixup {
            patch_pos,
            next_rip: self.code.len(),
            target,
        });
    }

    pub fn jcc_label(&mut self, cond: Cond, target: Label) {
        self.code.push(0x0F);
        self.code.push(0x80 + (cond as u8));
        let patch_pos = self.code.len();
        self.code.extend_from_slice(&0i32.to_le_bytes());
        self.fixups.push(LabelFixup {
            patch_pos,
            next_rip: self.code.len(),
            target,
        });
    }

    pub fn call_label(&mut self, target: Label) {
        self.code.push(0xE8);
        let patch_pos = self.code.len();
        self.code.extend_from_slice(&0i32.to_le_bytes());
        self.fixups.push(LabelFixup {
            patch_pos,
            next_rip: self.code.len(),
            target,
        });
    }

    pub fn call_iat(&mut self, symbol: &'static str) {
        self.code.extend_from_slice(&[0xFF, 0x15]);
        let patch_pos = self.code.len();
        self.code.extend_from_slice(&0i32.to_le_bytes());
        self.iat_relocs.push(IatReloc {
            patch_pos,
            next_rip: self.code.len(),
            symbol,
        });
    }

    pub fn ret(&mut self) {
        self.code.push(0xC3);
    }

    pub fn ud2(&mut self) {
        self.code.extend_from_slice(&[0x0F, 0x0B]);
    }

    pub fn syscall(&mut self) {
        self.code.extend_from_slice(&[0x0F, 0x05]);
    }

    pub fn emit_raw(&mut self, bytes: &[u8]) {
        self.code.extend_from_slice(bytes);
    }

    /// 미해결 라벨 오프셋을 모두 `rel32`로 패치한다.
    pub fn patch_labels(&mut self) -> Result<(), String> {
        for fx in &self.fixups {
            let target_pos = self.labels[fx.target.0]
                .ok_or_else(|| format!("내부 x86-64 라벨(#{} )이 바인딩되지 않았습니다.", fx.target.0))?;
            let rel = target_pos as i64 - fx.next_rip as i64;
            if rel < i32::MIN as i64 || rel > i32::MAX as i64 {
                return Err(format!("x86-64 분기 오프셋 범위 초과: {rel}"));
            }
            self.code[fx.patch_pos..fx.patch_pos + 4].copy_from_slice(&(rel as i32).to_le_bytes());
        }
        Ok(())
    }

    pub fn label_offset(&self, label: Label) -> Option<usize> {
        self.labels.get(label.0).copied().flatten()
    }
}
