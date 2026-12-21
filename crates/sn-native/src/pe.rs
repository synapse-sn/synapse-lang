//! 순수 Rust 0-Dep Windows PE32+ (`.exe` / `.dll`) 바이너리 빌더

use std::collections::HashMap;

use sn_mir::MirModule;

use crate::codegen::{compile_module, OutputKind};
use crate::config::{
    KERNEL32_DLL_NAME, KERNEL32_IMPORTS, PE_CHAR_DLL, PE_CHAR_EXE, PE_DEFAULT_HEAP_COMMIT,
    PE_DEFAULT_HEAP_RESERVE, PE_DEFAULT_STACK_COMMIT, PE_DEFAULT_STACK_RESERVE,
    PE_DLL_CHAR_HARDENED, PE_DLL_IMAGE_BASE, PE_DOS_STUB_SIZE, PE_EXE_IMAGE_BASE,
    PE_FILE_ALIGNMENT, PE_HEADERS_SIZE, PE_MACHINE_AMD64, PE_OPT_MAGIC_PE32_PLUS,
    PE_SCN_CODE_RX, PE_SCN_EDATA_R, PE_SCN_IDATA_RW, PE_SCN_RELOC_R, PE_SECTION_ALIGNMENT,
    PE_SUBSYSTEM_CONSOLE, PE_TEXT_RVA,
};
use crate::verify_asm::verify_pe64_artifact;
use crate::NativeArtifact;

fn align_up(v: u32, align: u32) -> u32 {
    let rem = v % align;
    if rem == 0 { v } else { v + (align - rem) }
}

fn push_u16(buf: &mut Vec<u8>, v: u16) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_u32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_u64(buf: &mut Vec<u8>, v: u64) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_section_header(
    buf: &mut Vec<u8>,
    name: &[u8; 8],
    vsize: u32,
    vaddr: u32,
    rsize: u32,
    raddr: u32,
    characteristics: u32,
) {
    buf.extend_from_slice(name);
    push_u32(buf, vsize);
    push_u32(buf, vaddr);
    push_u32(buf, rsize);
    push_u32(buf, raddr);
    push_u32(buf, 0); // relocs
    push_u32(buf, 0); // linenums
    push_u16(buf, 0);
    push_u16(buf, 0);
    push_u32(buf, characteristics);
}

#[allow(clippy::too_many_arguments)]
fn build_pe64_headers(
    characteristics: u16,
    image_base: u64,
    text_vsize: u32,
    text_rsize: u32,
    data_name: &[u8; 8],
    data_rva: u32,
    data_vsize: u32,
    data_rsize: u32,
    data_char: u32,
    export_dir: (u32, u32),
    import_dir: (u32, u32),
    iat_dir: (u32, u32),
) -> Vec<u8> {
    let mut h = Vec::with_capacity(PE_HEADERS_SIZE as usize);

    // DOS 헤더 (e_magic = MZ, e_lfanew = 0x80)
    h.extend_from_slice(b"MZ");
    h.resize(0x3C, 0);
    push_u32(&mut h, PE_DOS_STUB_SIZE as u32);
    h.resize(PE_DOS_STUB_SIZE, 0);

    // PE 시그니처 + COFF FileHeader (20바이트)
    h.extend_from_slice(b"PE\0\0");
    push_u16(&mut h, PE_MACHINE_AMD64);
    push_u16(&mut h, 3); // .text + (.idata 또는 .edata) + .reloc (ASLR)
    push_u32(&mut h, 0); // TimeDateStamp
    push_u32(&mut h, 0); // PointerToSymbolTable
    push_u32(&mut h, 0); // NumberOfSymbols
    push_u16(&mut h, 240); // SizeOfOptionalHeader (PE32+)
    push_u16(&mut h, characteristics);

    let reloc_rva = data_rva + align_up(data_vsize.max(1), PE_SECTION_ALIGNMENT);
    let reloc_vsize = 12u32;
    let reloc_rsize = PE_FILE_ALIGNMENT;
    let size_of_image = align_up(reloc_rva + reloc_vsize, PE_SECTION_ALIGNMENT);

    // OptionalHeader64 (240바이트)
    push_u16(&mut h, PE_OPT_MAGIC_PE32_PLUS);
    h.push(1); // MajorLinkerVersion
    h.push(0); // MinorLinkerVersion
    push_u32(&mut h, text_rsize);
    push_u32(&mut h, data_rsize + reloc_rsize);
    push_u32(&mut h, 0); // SizeOfUninitializedData
    push_u32(&mut h, PE_TEXT_RVA); // AddressOfEntryPoint (오프셋 0)
    push_u32(&mut h, PE_TEXT_RVA); // BaseOfCode
    push_u64(&mut h, image_base);
    push_u32(&mut h, PE_SECTION_ALIGNMENT);
    push_u32(&mut h, PE_FILE_ALIGNMENT);
    push_u16(&mut h, 6); // MajorOSVersion
    push_u16(&mut h, 0);
    push_u16(&mut h, 0); // MajorImageVersion
    push_u16(&mut h, 0);
    push_u16(&mut h, 6); // MajorSubsystemVersion
    push_u16(&mut h, 0);
    push_u32(&mut h, 0); // Win32VersionValue
    push_u32(&mut h, size_of_image);
    push_u32(&mut h, PE_HEADERS_SIZE);
    push_u32(&mut h, 0); // CheckSum
    push_u16(&mut h, PE_SUBSYSTEM_CONSOLE);
    push_u16(&mut h, PE_DLL_CHAR_HARDENED);
    push_u64(&mut h, PE_DEFAULT_STACK_RESERVE);
    push_u64(&mut h, PE_DEFAULT_STACK_COMMIT);
    push_u64(&mut h, PE_DEFAULT_HEAP_RESERVE);
    push_u64(&mut h, PE_DEFAULT_HEAP_COMMIT);
    push_u32(&mut h, 0); // LoaderFlags
    push_u32(&mut h, 16); // NumberOfRvaAndSizes

    for idx in 0..16 {
        let (rva, size) = match idx {
            0 => export_dir,
            1 => import_dir,
            5 => (reloc_rva, reloc_vsize),
            12 => iat_dir,
            _ => (0, 0),
        };
        push_u32(&mut h, rva);
        push_u32(&mut h, size);
    }

    // 섹션 헤더 3개 (.text + .idata/.edata + .reloc)
    push_section_header(
        &mut h,
        b".text\0\0\0",
        text_vsize,
        PE_TEXT_RVA,
        text_rsize,
        PE_HEADERS_SIZE,
        PE_SCN_CODE_RX,
    );
    push_section_header(
        &mut h,
        data_name,
        data_vsize,
        data_rva,
        data_rsize,
        PE_HEADERS_SIZE + text_rsize,
        data_char,
    );
    push_section_header(
        &mut h,
        b".reloc\0\0",
        reloc_vsize,
        reloc_rva,
        reloc_rsize,
        PE_HEADERS_SIZE + text_rsize + data_rsize,
        PE_SCN_RELOC_R,
    );

    h.resize(PE_HEADERS_SIZE as usize, 0);
    h
}

fn build_empty_reloc_section() -> Vec<u8> {
    let mut r = Vec::with_capacity(PE_FILE_ALIGNMENT as usize);
    push_u32(&mut r, PE_TEXT_RVA); // VirtualAddress
    push_u32(&mut r, 12); // SizeOfBlock (8B 헤더 + 2 * 2B IMAGE_REL_BASED_ABSOLUTE)
    push_u16(&mut r, 0);
    push_u16(&mut r, 0);
    r.resize(PE_FILE_ALIGNMENT as usize, 0);
    r
}

/// Windows PE32+ 실행 파일(`.exe`)을 생성한다 (`KERNEL32.dll` 임포트만 사용).
pub fn emit_pe64_exe(module: &MirModule) -> Result<NativeArtifact, String> {
    let mut compiled = compile_module(module, OutputKind::WinExe)?;
    let text_vsize = compiled.bytes.len().max(1) as u32;
    let text_rsize = align_up(compiled.bytes.len() as u32, PE_FILE_ALIGNMENT);
    let idata_rva = PE_TEXT_RVA + align_up(text_vsize, PE_SECTION_ALIGNMENT);

    // .idata 레이아웃: [descriptor(20) + null(20)] + ILT(32) + IAT(32) + dll_name + Hint/Name
    let n_imps = KERNEL32_IMPORTS.len();
    let desc_bytes = 40u32;
    let table_bytes = ((n_imps + 1) * 8) as u32;
    let ilt_off = desc_bytes;
    let iat_off = ilt_off + table_bytes;
    let strings_start = iat_off + table_bytes;

    let mut idata = Vec::new();
    idata.resize(strings_start as usize, 0);

    let dll_name_rva = idata_rva + idata.len() as u32;
    idata.extend_from_slice(KERNEL32_DLL_NAME.as_bytes());
    idata.push(0);
    if idata.len() % 2 != 0 {
        idata.push(0);
    }

    let mut iat_rva_map: HashMap<&'static str, u32> = HashMap::new();
    for (i, &sym) in KERNEL32_IMPORTS.iter().enumerate() {
        let hn_rva = idata_rva + idata.len() as u32;
        push_u16(&mut idata, 0); // hint = 0
        idata.extend_from_slice(sym.as_bytes());
        idata.push(0);
        if idata.len() % 2 != 0 {
            idata.push(0);
        }

        let ilt_pos = ilt_off as usize + i * 8;
        let iat_pos = iat_off as usize + i * 8;
        idata[ilt_pos..ilt_pos + 8].copy_from_slice(&(hn_rva as u64).to_le_bytes());
        idata[iat_pos..iat_pos + 8].copy_from_slice(&(hn_rva as u64).to_le_bytes());
        iat_rva_map.insert(sym, idata_rva + iat_pos as u32);
    }

    // IMAGE_IMPORT_DESCRIPTOR 채우기
    let ilt_rva = idata_rva + ilt_off;
    let iat_rva = idata_rva + iat_off;
    idata[0..4].copy_from_slice(&ilt_rva.to_le_bytes());
    idata[12..16].copy_from_slice(&dll_name_rva.to_le_bytes());
    idata[16..20].copy_from_slice(&iat_rva.to_le_bytes());

    // IAT RIP-상대 간접 호출(`call [rip+disp32]`) 패치
    for rel in &compiled.iat_relocs {
        let target_rva = *iat_rva_map
            .get(rel.symbol)
            .ok_or_else(|| format!("미등록 IAT 심볼 '{}'입니다.", rel.symbol))?;
        let rip_rva = PE_TEXT_RVA + rel.next_rip as u32;
        let disp = target_rva as i64 - rip_rva as i64;
        if disp < i32::MIN as i64 || disp > i32::MAX as i64 {
            return Err(format!("IAT 재배치 범위 초과({}): {disp}", rel.symbol));
        }
        compiled.bytes[rel.patch_pos..rel.patch_pos + 4]
            .copy_from_slice(&(disp as i32).to_le_bytes());
    }

    let idata_vsize = idata.len() as u32;
    let idata_rsize = align_up(idata_vsize, PE_FILE_ALIGNMENT);

    let mut out = build_pe64_headers(
        PE_CHAR_EXE,
        PE_EXE_IMAGE_BASE,
        text_vsize,
        text_rsize,
        b".idata\0\0",
        idata_rva,
        idata_vsize,
        idata_rsize,
        PE_SCN_IDATA_RW,
        (0, 0),
        (idata_rva, idata_vsize),
        (iat_rva, table_bytes),
    );

    compiled.bytes.resize(text_rsize as usize, 0);
    idata.resize(idata_rsize as usize, 0);
    out.extend_from_slice(&compiled.bytes);
    out.extend_from_slice(&idata);
    out.extend_from_slice(&build_empty_reloc_section());

    verify_pe64_artifact(&out, false)?;
    Ok(NativeArtifact {
        bytes: out,
        exports: compiled.exports.into_iter().map(|(n, _)| n).collect(),
        entry_rva: PE_TEXT_RVA,
    })
}

/// Windows PE32+ 동적 라이브러리(`.dll`)를 생성한다 (ASCII 정렬된 `.edata` export 포함).
pub fn emit_pe64_dll(module: &MirModule) -> Result<NativeArtifact, String> {
    let mut compiled = compile_module(module, OutputKind::WinDll)?;
    let mut exports = compiled.exports;
    // Windows GetProcAddress 이진 탐색을 위해 ASCII 사전순 정렬 필수
    exports.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));

    let text_vsize = compiled.bytes.len().max(1) as u32;
    let text_rsize = align_up(compiled.bytes.len() as u32, PE_FILE_ALIGNMENT);
    let edata_rva = PE_TEXT_RVA + align_up(text_vsize, PE_SECTION_ALIGNMENT);

    let n = exports.len();
    let dir_size = 40u32;
    let eat_off = dir_size;
    let npt_off = eat_off + (n as u32) * 4;
    let ord_off = npt_off + (n as u32) * 4;
    let str_off = ord_off + (n as u32) * 2;

    let mut edata = Vec::new();
    edata.resize(str_off as usize, 0);

    let dll_name = format!("{}.dll", module.name);
    let dll_name_rva = edata_rva + edata.len() as u32;
    edata.extend_from_slice(dll_name.as_bytes());
    edata.push(0);

    for (i, (sym, fn_off)) in exports.iter().enumerate() {
        let fn_rva = PE_TEXT_RVA + *fn_off;
        let name_rva = edata_rva + edata.len() as u32;
        edata.extend_from_slice(sym.as_bytes());
        edata.push(0);

        let e_pos = eat_off as usize + i * 4;
        let n_pos = npt_off as usize + i * 4;
        let o_pos = ord_off as usize + i * 2;
        edata[e_pos..e_pos + 4].copy_from_slice(&fn_rva.to_le_bytes());
        edata[n_pos..n_pos + 4].copy_from_slice(&name_rva.to_le_bytes());
        edata[o_pos..o_pos + 2].copy_from_slice(&(i as u16).to_le_bytes());
    }

    // IMAGE_EXPORT_DIRECTORY (40바이트)
    edata[12..16].copy_from_slice(&dll_name_rva.to_le_bytes());
    edata[16..20].copy_from_slice(&1u32.to_le_bytes()); // Base
    edata[20..24].copy_from_slice(&(n as u32).to_le_bytes()); // NumberOfFunctions
    edata[24..28].copy_from_slice(&(n as u32).to_le_bytes()); // NumberOfNames
    edata[28..32].copy_from_slice(&(edata_rva + eat_off).to_le_bytes());
    edata[32..36].copy_from_slice(&(edata_rva + npt_off).to_le_bytes());
    edata[36..40].copy_from_slice(&(edata_rva + ord_off).to_le_bytes());

    let edata_vsize = edata.len() as u32;
    let edata_rsize = align_up(edata_vsize, PE_FILE_ALIGNMENT);

    let mut out = build_pe64_headers(
        PE_CHAR_DLL,
        PE_DLL_IMAGE_BASE,
        text_vsize,
        text_rsize,
        b".edata\0\0",
        edata_rva,
        edata_vsize,
        edata_rsize,
        PE_SCN_EDATA_R,
        (edata_rva, edata_vsize),
        (0, 0),
        (0, 0),
    );

    compiled.bytes.resize(text_rsize as usize, 0);
    edata.resize(edata_rsize as usize, 0);
    out.extend_from_slice(&compiled.bytes);
    out.extend_from_slice(&edata);
    out.extend_from_slice(&build_empty_reloc_section());

    verify_pe64_artifact(&out, true)?;
    Ok(NativeArtifact {
        bytes: out,
        exports: exports.into_iter().map(|(n, _)| n).collect(),
        entry_rva: PE_TEXT_RVA,
    })
}
