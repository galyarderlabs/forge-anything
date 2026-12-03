//! Static inspection of compiled binaries: format identification, headers,
//! sections, imports, exports, and printable strings.
//!
//! Parsing uses `goblin` (pinned `=0.10.7`), a pure-Rust parser compiled
//! into the binary: no decompiler, no system tool, no network at runtime.
//! Nothing here executes the binary; it is only ever read as bytes.
//! Strings are a std-only byte scan, no crate needed.

use goblin::Object;

/// How many sections, imports, or exports one report lists before it
/// caps the list with an `... and N more` line.
const MAX_ENTRIES: usize = 500;

/// The overview of one binary: format, architecture, headers, sections,
/// imports, and exports as plain text. An unrecognized file is an error
/// naming its magic bytes, never a crash and never a guessed format.
pub fn overview(bytes: &[u8]) -> Result<String, String> {
    let object = Object::parse(bytes).map_err(|e| format!("cannot parse binary: {e}"))?;
    match object {
        Object::Elf(elf) => Ok(render_elf(&elf)),
        Object::PE(pe) => Ok(render_pe(&pe)),
        Object::Mach(mach) => Ok(render_mach(mach)),
        Object::Archive(archive) => Ok(render_archive(&archive, bytes)),
        Object::TE(_) => Ok(
            "format: TE (UEFI executable image)\narchitecture: unknown\n\
             detail: identification only — section/import/export detail is not rendered for TE images"
                .to_string(),
        ),
        Object::COFF(_) => Ok(
            "format: COFF object\narchitecture: unknown\n\
             detail: identification only — section/import/export detail is not rendered for bare COFF objects"
                .to_string(),
        ),
        Object::Unknown(_) => Err(format!(
            "not a recognized binary: magic {}",
            magic_hex(bytes)
        )),
        // `Object` is `#[non_exhaustive]`: a future goblin version may
        // add a variant; refuse it rather than guessing.
        _ => Err("not a recognized binary: unknown object kind".to_string()),
    }
}

/// The first four bytes as lowercase hex (`7f 45 4c 46`), or fewer when
/// the file is shorter than four bytes.
fn magic_hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .take(4)
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// A NUL-terminated C name field as text (trailing NULs trimmed).
fn cstr(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

/// One capped list: the first `MAX_ENTRIES` lines, then a `... and N
/// more` line when the list was longer.
fn capped(lines: &[String]) -> Vec<String> {
    let mut out: Vec<String> = lines.iter().take(MAX_ENTRIES).cloned().collect();
    if lines.len() > MAX_ENTRIES {
        out.push(format!("  ... and {} more", lines.len() - MAX_ENTRIES));
    }
    out
}

fn elf_machine(machine: u16) -> String {
    use goblin::elf::header::*;
    let name = match machine {
        EM_386 => "x86",
        EM_X86_64 => "x86-64",
        EM_ARM => "ARM",
        EM_AARCH64 => "AArch64",
        EM_RISCV => "RISC-V",
        EM_MIPS => "MIPS",
        EM_PPC => "PowerPC",
        EM_PPC64 => "PowerPC64",
        EM_SPARC => "SPARC",
        EM_S390 => "s390",
        EM_IA_64 => "IA-64",
        EM_MIPS_RS3_LE => "MIPS RS3 LE",
        _ => return format!("unknown (e_machine {machine})"),
    };
    name.to_string()
}

fn elf_section_type(sh_type: u32) -> String {
    use goblin::elf::section_header::*;
    let name = match sh_type {
        SHT_NULL => "NULL",
        SHT_PROGBITS => "PROGBITS",
        SHT_SYMTAB => "SYMTAB",
        SHT_STRTAB => "STRTAB",
        SHT_RELA => "RELA",
        SHT_HASH => "HASH",
        SHT_DYNAMIC => "DYNAMIC",
        SHT_NOTE => "NOTE",
        SHT_NOBITS => "NOBITS",
        SHT_REL => "REL",
        SHT_SHLIB => "SHLIB",
        SHT_DYNSYM => "DYNSYM",
        SHT_INIT_ARRAY => "INIT_ARRAY",
        SHT_FINI_ARRAY => "FINI_ARRAY",
        SHT_PREINIT_ARRAY => "PREINIT_ARRAY",
        SHT_GROUP => "GROUP",
        SHT_SYMTAB_SHNDX => "SYMTAB_SHNDX",
        _ => return format!("type {sh_type:#x}"),
    };
    name.to_string()
}

fn render_elf(elf: &goblin::elf::Elf) -> String {
    let mut out = vec![
        "format: ELF".to_string(),
        format!("architecture: {}", elf_machine(elf.header.e_machine)),
        format!("bits: {}", if elf.is_64 { 64 } else { 32 }),
        format!(
            "endianness: {}",
            if elf.little_endian { "little" } else { "big" }
        ),
        format!(
            "type: {} ({})",
            goblin::elf::header::et_to_str(elf.header.e_type),
            if elf.is_lib {
                "shared object"
            } else {
                "executable"
            }
        ),
        format!("entry point: 0x{:x}", elf.entry),
        format!("interpreter: {}", elf.interpreter.unwrap_or("none")),
        format!("soname: {}", elf.soname.unwrap_or("none")),
    ];
    if elf.libraries.is_empty() {
        out.push("libraries: none".to_string());
    } else {
        out.push(format!("libraries: {}", elf.libraries.join(", ")));
    }

    let sections: Vec<String> = elf
        .section_headers
        .iter()
        .map(|sh| {
            let name = elf.shdr_strtab.get_at(sh.sh_name).unwrap_or("?");
            let name = if name.is_empty() { "(unnamed)" } else { name };
            format!(
                "  {name} {} addr=0x{:x} offset=0x{:x} size=0x{:x}",
                elf_section_type(sh.sh_type),
                sh.sh_addr,
                sh.sh_offset,
                sh.sh_size
            )
        })
        .collect();
    if sections.is_empty() {
        out.push("sections: none (stripped)".to_string());
    } else {
        out.push(format!("sections ({}):", sections.len()));
        out.extend(capped(&sections));
    }

    // Imports are the undefined dynamic symbols; exports are the defined
    // ones. The dynamic table names no per-symbol library, so imports
    // carry no library attribution — the libraries list above is the
    // whole link set.
    let mut imports = Vec::new();
    let mut exports = Vec::new();
    for sym in elf.dynsyms.iter() {
        let Some(name) = elf.dynstrtab.get_at(sym.st_name) else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        if sym.is_import() {
            imports.push(format!("  {name}"));
        } else {
            exports.push(format!(
                "  {name} ({})",
                goblin::elf::sym::get_type(sym.st_info)
            ));
        }
    }
    if imports.is_empty() {
        out.push("imports: none".to_string());
    } else {
        out.push(format!("imports ({}):", imports.len()));
        out.extend(capped(&imports));
    }
    if exports.is_empty() {
        out.push("exports: none".to_string());
    } else {
        out.push(format!("exports ({}):", exports.len()));
        out.extend(capped(&exports));
    }
    out.join("\n")
}

fn render_pe(pe: &goblin::pe::PE) -> String {
    let mut out = vec![
        "format: PE".to_string(),
        format!(
            "architecture: {}",
            goblin::pe::header::machine_to_str(pe.header.coff_header.machine)
        ),
        format!("bits: {}", if pe.is_64 { 64 } else { 32 }),
        format!("type: {}", if pe.is_lib { "DLL" } else { "executable" }),
        format!("image base: 0x{:x}", pe.image_base),
        format!("entry point: 0x{:x} (RVA)", pe.entry),
        format!("name: {}", pe.name.unwrap_or("none")),
    ];
    if pe.libraries.is_empty() {
        out.push("libraries: none".to_string());
    } else {
        out.push(format!("libraries: {}", pe.libraries.join(", ")));
    }

    let sections: Vec<String> = pe
        .sections
        .iter()
        .map(|s| {
            let name = s.real_name.clone().unwrap_or_else(|| cstr(&s.name));
            format!(
                "  {name} virtual_size=0x{:x} virtual_address=0x{:x} raw_size=0x{:x} raw_offset=0x{:x}",
                s.virtual_size, s.virtual_address, s.size_of_raw_data, s.pointer_to_raw_data
            )
        })
        .collect();
    if sections.is_empty() {
        out.push("sections: none".to_string());
    } else {
        out.push(format!("sections ({}):", sections.len()));
        out.extend(capped(&sections));
    }

    let imports: Vec<String> = pe
        .imports
        .iter()
        .map(|i| format!("  {}: {}", i.dll, i.name))
        .collect();
    if imports.is_empty() {
        out.push("imports: none".to_string());
    } else {
        out.push(format!("imports ({}):", imports.len()));
        out.extend(capped(&imports));
    }

    let exports: Vec<String> = pe
        .exports
        .iter()
        .map(|e| {
            let name = e.name.unwrap_or("(ordinal-only)");
            match &e.reexport {
                Some(goblin::pe::export::Reexport::DLLName { export, lib }) => {
                    format!("  {name} (RVA 0x{:x}, re-export: {lib}!{export})", e.rva)
                }
                Some(goblin::pe::export::Reexport::DLLOrdinal { ordinal, lib }) => {
                    format!(
                        "  {name} (RVA 0x{:x}, re-export: {lib} ordinal {ordinal})",
                        e.rva
                    )
                }
                None => format!("  {name} (RVA 0x{:x})", e.rva),
            }
        })
        .collect();
    if exports.is_empty() {
        out.push("exports: none".to_string());
    } else {
        out.push(format!("exports ({}):", exports.len()));
        out.extend(capped(&exports));
    }
    out.join("\n")
}

fn mach_cpu(cputype: u32) -> String {
    use goblin::mach::constants::cputype::*;
    let name = match cputype {
        CPU_TYPE_X86 => "x86",
        CPU_TYPE_X86_64 => "x86-64",
        CPU_TYPE_ARM => "ARM",
        CPU_TYPE_ARM64 => "ARM64",
        CPU_TYPE_ARM64_32 => "ARM64_32",
        CPU_TYPE_POWERPC => "PowerPC",
        CPU_TYPE_POWERPC64 => "PowerPC64",
        _ => return format!("unknown (cputype 0x{cputype:x})"),
    };
    name.to_string()
}

fn render_macho(macho: &goblin::mach::MachO) -> String {
    let mut out = vec![
        "format: Mach-O".to_string(),
        format!("architecture: {}", mach_cpu(macho.header.cputype)),
        format!("bits: {}", if macho.is_64 { 64 } else { 32 }),
        format!(
            "endianness: {}",
            if macho.little_endian { "little" } else { "big" }
        ),
        format!(
            "type: {}",
            goblin::mach::header::filetype_to_str(macho.header.filetype)
        ),
        format!("entry point: 0x{:x}", macho.entry),
        format!("name: {}", macho.name.unwrap_or("none")),
    ];
    if macho.libs.is_empty() {
        out.push("libraries: none".to_string());
    } else {
        out.push(format!("libraries: {}", macho.libs.join(", ")));
    }

    let mut sections = Vec::new();
    for segment in macho.segments.iter() {
        let seg_name = cstr(&segment.segname);
        match segment.sections() {
            Ok(list) => {
                for (section, _) in list {
                    sections.push(format!(
                        "  {}.{} addr=0x{:x} offset=0x{:x} size=0x{:x}",
                        seg_name,
                        cstr(&section.sectname),
                        section.addr,
                        section.offset,
                        section.size
                    ));
                }
            }
            Err(e) => sections.push(format!("  {seg_name}: cannot read sections: {e}")),
        }
    }
    if sections.is_empty() {
        out.push("sections: none".to_string());
    } else {
        out.push(format!("sections ({}):", sections.len()));
        out.extend(capped(&sections));
    }

    match macho.imports() {
        Ok(imports) => {
            let lines: Vec<String> = imports
                .iter()
                .map(|i| format!("  {} (from {})", i.name, i.dylib))
                .collect();
            if lines.is_empty() {
                out.push("imports: none".to_string());
            } else {
                out.push(format!("imports ({}):", lines.len()));
                out.extend(capped(&lines));
            }
        }
        Err(e) => out.push(format!("imports: cannot read: {e}")),
    }
    match macho.exports() {
        Ok(exports) => {
            let lines: Vec<String> = exports
                .iter()
                .map(|e| format!("  {} (offset 0x{:x})", e.name, e.offset))
                .collect();
            if lines.is_empty() {
                out.push("exports: none".to_string());
            } else {
                out.push(format!("exports ({}):", lines.len()));
                out.extend(capped(&lines));
            }
        }
        Err(e) => out.push(format!("exports: cannot read: {e}")),
    }
    out.join("\n")
}

fn render_mach(mach: goblin::mach::Mach) -> String {
    match mach {
        goblin::mach::Mach::Binary(macho) => render_macho(&macho),
        goblin::mach::Mach::Fat(multi) => {
            let mut blocks = vec![format!(
                "format: Mach-O fat ({} architectures)",
                multi.narches
            )];
            for i in 0..multi.narches {
                match multi.get(i) {
                    Ok(goblin::mach::SingleArch::MachO(macho)) => {
                        blocks.push(format!("\n--- slice {i} ---"));
                        blocks.push(render_macho(&macho));
                    }
                    Ok(goblin::mach::SingleArch::Archive(_)) => {
                        blocks.push(format!("\n--- slice {i} ---\nformat: archive (nested)"));
                    }
                    Err(e) => blocks.push(format!("\n--- slice {i} ---\ncannot parse slice: {e}")),
                }
            }
            blocks.join("\n")
        }
    }
}

fn render_archive(archive: &goblin::archive::Archive, bytes: &[u8]) -> String {
    let mut out = vec!["format: Unix archive (.a)".to_string()];
    let members = archive.members();
    if members.is_empty() {
        out.push("members: none".to_string());
        return out.join("\n");
    }
    out.push(format!("members ({}):", members.len()));
    let lines: Vec<String> = members
        .iter()
        .map(|name| match archive.extract(name, bytes) {
            Ok(member_bytes) => {
                let kind = match Object::parse(member_bytes) {
                    Ok(Object::Elf(_)) => "ELF object".to_string(),
                    Ok(Object::Mach(_)) => "Mach-O object".to_string(),
                    Ok(Object::PE(_)) => "PE object".to_string(),
                    Ok(Object::Archive(_)) => "nested archive".to_string(),
                    Ok(Object::Unknown(_)) => {
                        format!("unknown (magic {})", magic_hex(member_bytes))
                    }
                    Ok(Object::TE(_)) => "TE image".to_string(),
                    Ok(Object::COFF(_)) => "COFF object".to_string(),
                    Ok(_) => "other object".to_string(),
                    Err(_) => "unparsable".to_string(),
                };
                format!("  {name}: {kind}")
            }
            Err(e) => format!("  {name}: cannot extract: {e}"),
        })
        .collect();
    out.extend(capped(&lines));
    out.push(
        "detail: per-member sections/imports/exports need one binary-overview call on the extracted member"
            .to_string(),
    );
    out.join("\n")
}

/// Printable ASCII strings in `bytes`: runs of `0x20`–`0x7E` of at
/// least `min_length` characters. Returns the strings with their file
/// offsets, plus how many further strings were cut off by
/// `max_results` (0 when nothing was cut).
pub fn list_strings(
    bytes: &[u8],
    min_length: usize,
    max_results: usize,
) -> (Vec<(usize, String)>, usize) {
    let mut found: Vec<(usize, String)> = Vec::new();
    let mut start: Option<usize> = None;
    for (i, b) in bytes.iter().enumerate() {
        let printable = (0x20..=0x7e).contains(b);
        if printable && start.is_none() {
            start = Some(i);
        } else if !printable {
            if let Some(s) = start {
                if i - s >= min_length {
                    found.push((s, String::from_utf8_lossy(&bytes[s..i]).into_owned()));
                }
                start = None;
            }
        }
    }
    if let Some(s) = start {
        if bytes.len() - s >= min_length {
            found.push((s, String::from_utf8_lossy(&bytes[s..]).into_owned()));
        }
    }
    let total = found.len();
    let truncated = total.saturating_sub(max_results);
    found.truncate(max_results);
    (found, truncated)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_finds_runs_with_offsets() {
        let bytes = b"\x00\x01hello\x00ab\x00world!\x00";
        let (found, truncated) = list_strings(bytes, 4, 100);
        assert_eq!(truncated, 0);
        assert_eq!(
            found,
            vec![(2, "hello".to_string()), (11, "world!".to_string()),]
        );
    }

    #[test]
    fn strings_respects_min_length_and_cap() {
        let bytes = b"aa\x00bbbb\x00ccccc\x00";
        let (found, _) = list_strings(bytes, 4, 100);
        assert_eq!(
            found,
            vec![(3, "bbbb".to_string()), (8, "ccccc".to_string())]
        );
        let (capped_found, truncated) = list_strings(bytes, 2, 1);
        assert_eq!(capped_found.len(), 1);
        assert_eq!(truncated, 2);
    }

    #[test]
    fn strings_at_end_of_file_counts() {
        let bytes = b"\x00tail";
        let (found, _) = list_strings(bytes, 4, 100);
        assert_eq!(found, vec![(1, "tail".to_string())]);
    }

    #[test]
    fn overview_rejects_a_text_file() {
        let err = overview(b"hello, this is plain text\n").unwrap_err();
        assert!(err.contains("not a recognized binary"), "{err}");
        assert!(err.contains("magic 68 65 6c 6c"), "{err}");
    }

    #[test]
    fn overview_rejects_an_empty_file() {
        assert!(overview(b"").is_err());
    }

    #[test]
    fn overview_identifies_the_test_binary_itself() {
        let exe = std::env::current_exe().expect("current exe");
        let bytes = std::fs::read(&exe).expect("read test binary");
        let text = overview(&bytes).expect("overview of the test binary");
        assert!(
            text.starts_with("format: ELF")
                || text.starts_with("format: PE")
                || text.starts_with("format: Mach-O"),
            "{text}"
        );
        assert!(text.contains("architecture:"), "{text}");
        assert!(text.contains("sections"), "{text}");
    }

    #[test]
    fn capped_list_notes_the_remainder() {
        let lines: Vec<String> = (0..505).map(|i| format!("line {i}")).collect();
        let out = capped(&lines);
        assert_eq!(out.len(), 501);
        assert_eq!(out[500], "  ... and 5 more");
    }

    #[test]
    fn cstr_trims_nul_padding() {
        assert_eq!(cstr(b".text\0\0\0"), ".text");
        assert_eq!(cstr(b"no-nul"), "no-nul");
    }
}
