//! 순수 Rust 0-Dep Linux ELF64 (`x86-64`) 정적 실행 파일 빌더

use sn_mir::MirModule;

use crate::codegen::{compile_module, OutputKind};
use crate::config::{
    ELF64_HEADER_SIZE, ELF64_MACHINE_X86_64, ELF64_PAGE_ALIGN, ELF64_PF_RX, ELF64_PHDR_SIZE,
    ELF64_PT_LOAD, ELF64_TYPE_DYN, ELF64_VADDR_BASE,
};
use crate::verify_asm::verify_elf64_artifact;
use crate::NativeArtifact;

/// Linux x86-64 ELF64 실행 파일을 생성한다 (syscall 직결, glibc 의존성 0%).
pub fn emit_elf64_exe(module: &MirModule) -> Result<NativeArtifact, String> {
    let compiled = compile_module(module, OutputKind::LinuxElf)?;
    let entry_off = (ELF64_HEADER_SIZE + ELF64_PHDR_SIZE) as u64;
    let entry_vaddr = ELF64_VADDR_BASE + entry_off;
    let total_size = entry_off + compiled.bytes.len() as u64;

    let mut out = Vec::with_capacity(total_size as usize);

    // e_ident (16바이트)
    out.extend_from_slice(&[
        0x7F, b'E', b'L', b'F', // magic
        2, // ELFCLASS64
        1, // ELFDATA2LSB
        1, // EV_CURRENT
        0, // ELFOSABI_SYSV
        0, 0, 0, 0, 0, 0, 0, 0,
    ]);
    out.extend_from_slice(&ELF64_TYPE_DYN.to_le_bytes()); // ET_DYN (정적 PIE / ASLR)
    out.extend_from_slice(&ELF64_MACHINE_X86_64.to_le_bytes());
    out.extend_from_slice(&1u32.to_le_bytes()); // e_version
    out.extend_from_slice(&entry_vaddr.to_le_bytes());
    out.extend_from_slice(&(ELF64_HEADER_SIZE as u64).to_le_bytes()); // e_phoff
    out.extend_from_slice(&0u64.to_le_bytes()); // e_shoff
    out.extend_from_slice(&0u32.to_le_bytes()); // e_flags
    out.extend_from_slice(&(ELF64_HEADER_SIZE as u16).to_le_bytes()); // e_ehsize
    out.extend_from_slice(&(ELF64_PHDR_SIZE as u16).to_le_bytes()); // e_phentsize
    out.extend_from_slice(&1u16.to_le_bytes()); // e_phnum
    out.extend_from_slice(&0u16.to_le_bytes()); // e_shentsize
    out.extend_from_slice(&0u16.to_le_bytes()); // e_shnum
    out.extend_from_slice(&0u16.to_le_bytes()); // e_shstrndx

    // Program Header (56바이트): PT_LOAD RX
    out.extend_from_slice(&ELF64_PT_LOAD.to_le_bytes());
    out.extend_from_slice(&ELF64_PF_RX.to_le_bytes());
    out.extend_from_slice(&0u64.to_le_bytes()); // p_offset
    out.extend_from_slice(&ELF64_VADDR_BASE.to_le_bytes()); // p_vaddr
    out.extend_from_slice(&ELF64_VADDR_BASE.to_le_bytes()); // p_paddr
    out.extend_from_slice(&total_size.to_le_bytes()); // p_filesz
    out.extend_from_slice(&total_size.to_le_bytes()); // p_memsz
    out.extend_from_slice(&ELF64_PAGE_ALIGN.to_le_bytes()); // p_align

    out.extend_from_slice(&compiled.bytes);

    verify_elf64_artifact(&out)?;
    Ok(NativeArtifact {
        bytes: out,
        exports: compiled.exports.into_iter().map(|(n, _)| n).collect(),
        entry_rva: entry_off as u32,
    })
}
