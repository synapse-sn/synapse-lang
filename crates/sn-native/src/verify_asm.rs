//! 방출 직전 네이티브 바이너리(PE32+ / ELF64) 구조 건전성 자체 검증기

use crate::config::{
    ELF64_HEADER_SIZE, ELF64_MACHINE_X86_64, ELF64_PHDR_SIZE, ELF64_VADDR_BASE,
    PE_FILE_ALIGNMENT, PE_MACHINE_AMD64, PE_OPT_MAGIC_PE32_PLUS, PE_SECTION_ALIGNMENT,
};

fn read_u16(b: &[u8], off: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(off..off + 2)?.try_into().ok()?))
}

fn read_u32(b: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(off..off + 4)?.try_into().ok()?))
}

fn read_u64(b: &[u8], off: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(off..off + 8)?.try_into().ok()?))
}

fn read_cstr(b: &[u8], start: usize) -> Option<&str> {
    let slice = b.get(start..)?;
    let end = slice.iter().position(|&c| c == 0)?;
    std::str::from_utf8(&slice[..end]).ok()
}

/// 생성된 PE32+(`.exe`/`.dll`)의 매직·정렬·섹션·`.edata` 사전순 정렬을 검증한다.
pub fn verify_pe64_artifact(bytes: &[u8], expect_dll: bool) -> Result<(), String> {
    if bytes.get(0..2) != Some(b"MZ") {
        return Err("PE32+ 검증 실패: DOS 'MZ' 매직이 없습니다.".to_string());
    }
    let pe_off = read_u32(bytes, 0x3C).ok_or("PE32+ 검증 실패: e_lfanew 누락")? as usize;
    if bytes.get(pe_off..pe_off + 4) != Some(b"PE\0\0") {
        return Err("PE32+ 검증 실패: 'PE\\0\\0' 시그니처 불일치".to_string());
    }
    let coff = pe_off + 4;
    let machine = read_u16(bytes, coff).ok_or("PE32+ 검증 실패: Machine 누락")?;
    if machine != PE_MACHINE_AMD64 {
        return Err(format!("PE32+ 검증 실패: 지원되지 않는 Machine=0x{machine:04x}"));
    }
    let num_sec = read_u16(bytes, coff + 2).ok_or("PE32+ 검증 실패: NumberOfSections 누락")? as usize;
    let opt_size = read_u16(bytes, coff + 16).ok_or("PE32+ 검증 실패: OptionalHeaderSize 누락")? as usize;
    let chars = read_u16(bytes, coff + 18).ok_or("PE32+ 검증 실패: Characteristics 누락")?;
    let is_dll = (chars & 0x2000) != 0;
    if is_dll != expect_dll {
        return Err("PE32+ 검증 실패: EXE/DLL 특성 플래그 불일치".to_string());
    }

    let opt = coff + 20;
    let magic = read_u16(bytes, opt).ok_or("PE32+ 검증 실패: Optional Magic 누락")?;
    if magic != PE_OPT_MAGIC_PE32_PLUS {
        return Err(format!("PE32+ 검증 실패: PE32+ 매직(0x020B) 불일치: 0x{magic:04x}"));
    }
    let sec_align = read_u32(bytes, opt + 0x20).ok_or("PE32+ 검증 실패: SectionAlignment 누락")?;
    let file_align = read_u32(bytes, opt + 0x24).ok_or("PE32+ 검증 실패: FileAlignment 누락")?;
    if sec_align != PE_SECTION_ALIGNMENT || file_align != PE_FILE_ALIGNMENT {
        return Err("PE32+ 검증 실패: 섹션/파일 정렬 값 불일치".to_string());
    }
    let dll_chars = read_u16(bytes, opt + 0x46).ok_or("PE32+ 검증 실패: DllCharacteristics 누락")?;
    if (dll_chars & 0x0140) != 0x0140 {
        return Err(format!("PE32+ 검증 실패: DEP/ASLR 플래그 누락(0x{dll_chars:04x})"));
    }

    // 섹션 범위 비중복 검증
    let sec_tbl = opt + opt_size;
    let mut prev_end = 0u32;
    let mut edata_info: Option<(u32, u32)> = None;
    for i in 0..num_sec {
        let s = sec_tbl + i * 40;
        let name = bytes.get(s..s + 8).ok_or("PE32+ 검증 실패: 섹션 헤더 절단")?;
        let vaddr = read_u32(bytes, s + 12).ok_or("PE32+ 검증 실패: VirtualAddress 누락")?;
        let rsize = read_u32(bytes, s + 16).ok_or("PE32+ 검증 실패: SizeOfRawData 누락")?;
        let raddr = read_u32(bytes, s + 20).ok_or("PE32+ 검증 실패: PointerToRawData 누락")?;
        if raddr < prev_end || (raddr + rsize) as usize > bytes.len() {
            return Err("PE32+ 검증 실패: 섹션 파일 범위가 겹치거나 절단되었습니다.".to_string());
        }
        prev_end = raddr + rsize;
        if name.starts_with(b".edata") {
            edata_info = Some((vaddr, raddr));
        }
    }

    // DLL인 경우 `.edata` 이름 포인터 테이블 ASCII 사전순 정렬 검증
    if expect_dll {
        let (evaddr, eraddr) = edata_info.ok_or("PE32+ DLL 검증 실패: .edata 섹션이 없습니다.")?;
        let eo = eraddr as usize;
        let n_names = read_u32(bytes, eo + 24).ok_or("PE32+ DLL 검증 실패: NumberOfNames 누락")? as usize;
        let npt_rva = read_u32(bytes, eo + 32).ok_or("PE32+ DLL 검증 실패: AddressOfNames 누락")?;
        let npt_off = eo + (npt_rva.saturating_sub(evaddr)) as usize;
        let mut prev_name: Option<&str> = None;
        for i in 0..n_names {
            let name_rva = read_u32(bytes, npt_off + i * 4)
                .ok_or("PE32+ DLL 검증 실패: 이름 포인터 항목 누락")?;
            let name_off = eo + (name_rva.saturating_sub(evaddr)) as usize;
            let cur = read_cstr(bytes, name_off).ok_or("PE32+ DLL 검증 실패: export 이름 문자열 손상")?;
            if let Some(prev) = prev_name {
                if prev.as_bytes() >= cur.as_bytes() {
                    return Err(format!(
                        "PE32+ DLL 검증 실패: .edata export 이름이 사전순이 아닙니다 ('{prev}' >= '{cur}')."
                    ));
                }
            }
            prev_name = Some(cur);
        }
    }
    Ok(())
}

/// 생성된 ELF64 바이너리의 매직·아키텍처·진입점 범위를 검증한다.
pub fn verify_elf64_artifact(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() < ELF64_HEADER_SIZE + ELF64_PHDR_SIZE {
        return Err("ELF64 검증 실패: 파일 크기가 헤더보다 작습니다.".to_string());
    }
    if bytes.get(0..4) != Some(&[0x7F, b'E', b'L', b'F']) {
        return Err("ELF64 검증 실패: '\\x7fELF' 매직이 없습니다.".to_string());
    }
    if bytes[4] != 2 || bytes[5] != 1 {
        return Err("ELF64 검증 실패: 64비트 리틀엔디언 형식이 아닙니다.".to_string());
    }
    let machine = read_u16(bytes, 18).ok_or("ELF64 검증 실패: e_machine 누락")?;
    if machine != ELF64_MACHINE_X86_64 {
        return Err(format!("ELF64 검증 실패: EM_X86_64 불일치({machine})"));
    }
    let entry = read_u64(bytes, 24).ok_or("ELF64 검증 실패: e_entry 누락")?;
    let max_vaddr = ELF64_VADDR_BASE + bytes.len() as u64;
    if entry < ELF64_VADDR_BASE + (ELF64_HEADER_SIZE + ELF64_PHDR_SIZE) as u64 || entry >= max_vaddr {
        return Err(format!("ELF64 검증 실패: 진입점 주소 범위 이탈(0x{entry:x})"));
    }
    Ok(())
}
