//! `Linked`のobjectの再配置。GOTの再配置はなく、コードの節にはPC相対の再配置と分岐の再配置だけがある。コードの節で
//! moduleの外の記号を名指す再配置は、どれも分岐である。番地を書く再配置はデータの節にだけある
//! (docs/spec/native.mdの「AOTのobject」)。COFFの`object`は、GOTの再配置を`.refptr.<記号>`の局所の物への`REL32`に書き
//! 換えるので、GOTはその物と節の名前で探し、コードの再配置が定義した記号を指すときは、それがmoduleの関数かデータの物で
//! あることも確かめる。
use object::{
    Architecture, Object, ObjectSection, ObjectSymbol, RelocationFlags, RelocationTarget,
    SectionKind, SymbolKind, elf, macho, pe,
};

use crate::common::{SHAPES, SMALL, program, symbol_name, wide};

/// 再配置の種類。
#[derive(Debug, PartialEq, Eq)]
enum Class {
    /// 呼び出しか飛び越し。
    Branch,
    /// PC相対の番地。aarch64ではページとその中の下位12 bitの組である。
    Relative,
    /// 番地そのもの。
    Absolute,
    Got,
    Other,
}

/// 再配置の種類を、形式ごとの生の種類で決める。`code`は節のバイトで、COFFのx86_64は呼び出しも`REL32`で書くので、
/// 直前の命令のバイト (`call`か`jmp`) で分岐を見分ける。
fn class(flags: RelocationFlags, code: &[u8], at: usize) -> Class {
    match flags {
        RelocationFlags::Elf { r_type } => match r_type {
            elf::R_X86_64_PLT32 | elf::R_AARCH64_CALL26 | elf::R_AARCH64_JUMP26 => Class::Branch,
            elf::R_X86_64_PC32
            | elf::R_AARCH64_ADR_PREL_PG_HI21
            | elf::R_AARCH64_ADD_ABS_LO12_NC
            | elf::R_AARCH64_LDST8_ABS_LO12_NC
            | elf::R_AARCH64_LDST16_ABS_LO12_NC
            | elf::R_AARCH64_LDST32_ABS_LO12_NC
            | elf::R_AARCH64_LDST64_ABS_LO12_NC
            | elf::R_AARCH64_LDST128_ABS_LO12_NC => Class::Relative,
            elf::R_X86_64_64 | elf::R_AARCH64_ABS64 => Class::Absolute,
            elf::R_X86_64_GOT32
            | elf::R_X86_64_GOTPCREL
            | elf::R_X86_64_GOTPCRELX
            | elf::R_X86_64_REX_GOTPCRELX
            | elf::R_X86_64_GOTOFF64
            | elf::R_X86_64_GOTPC32
            | elf::R_AARCH64_ADR_GOT_PAGE
            | elf::R_AARCH64_LD64_GOT_LO12_NC => Class::Got,
            _ => Class::Other,
        },
        RelocationFlags::MachO { r_type, .. } => match r_type {
            macho::X86_64_RELOC_BRANCH => Class::Branch,
            macho::X86_64_RELOC_SIGNED
            | macho::X86_64_RELOC_SIGNED_1
            | macho::X86_64_RELOC_SIGNED_2
            | macho::X86_64_RELOC_SIGNED_4 => Class::Relative,
            macho::X86_64_RELOC_UNSIGNED => Class::Absolute,
            macho::X86_64_RELOC_GOT_LOAD | macho::X86_64_RELOC_GOT => Class::Got,
            _ => Class::Other,
        },
        RelocationFlags::Coff { typ } => match typ {
            pe::IMAGE_REL_AMD64_REL32 if matches!(code[at - 1], 0xe8 | 0xe9) => Class::Branch,
            pe::IMAGE_REL_AMD64_REL32 => Class::Relative,
            pe::IMAGE_REL_AMD64_ADDR64 => Class::Absolute,
            _ => Class::Other,
        },
        _ => Class::Other,
    }
}

/// Mach-Oのaarch64の種類。x86_64と同じ値を別の意味に使うので、別に分ける。
fn class_arm64_macho(flags: RelocationFlags) -> Class {
    match flags {
        RelocationFlags::MachO { r_type, .. } => match r_type {
            macho::ARM64_RELOC_BRANCH26 => Class::Branch,
            macho::ARM64_RELOC_PAGE21 | macho::ARM64_RELOC_PAGEOFF12 => Class::Relative,
            macho::ARM64_RELOC_UNSIGNED => Class::Absolute,
            macho::ARM64_RELOC_GOT_LOAD_PAGE21
            | macho::ARM64_RELOC_GOT_LOAD_PAGEOFF12
            | macho::ARM64_RELOC_POINTER_TO_GOT => Class::Got,
            _ => Class::Other,
        },
        _ => Class::Other,
    }
}

fn check(text: &str) -> usize {
    let bytes = eml_aot::object(&program(text))
        .unwrap_or_else(|error| panic!("{error:?}"))
        .bytes;
    let file = object::File::parse(&*bytes).expect("the object parses");
    let arm64_macho = file.format() == object::BinaryFormat::MachO
        && file.architecture() == Architecture::Aarch64;
    for symbol in file.symbols() {
        let name = symbol.name().unwrap_or_default();
        assert!(!name.starts_with(".refptr."), "{name} is a GOT stub");
    }
    let mut seen = 0;
    for section in file.sections() {
        let name = section.name().unwrap_or_default();
        assert!(
            !name.starts_with(".rdata$.refptr"),
            "{name} holds GOT stubs"
        );
        let code = section.kind() == SectionKind::Text;
        let data = section.data().expect("section data");
        for (at, relocation) in section.relocations() {
            seen += 1;
            let class = match arm64_macho {
                true => class_arm64_macho(relocation.flags()),
                false => class(relocation.flags(), data, at as usize),
            };
            let target = match relocation.target() {
                RelocationTarget::Symbol(index) => file.symbol_by_index(index).ok(),
                // 記号のない再配置は、objectの節そのものを指す
                RelocationTarget::Section(index) => {
                    let section = file.section_by_index(index).expect("a section");
                    assert!(
                        matches!(
                            section.kind(),
                            SectionKind::Text
                                | SectionKind::Data
                                | SectionKind::ReadOnlyData
                                | SectionKind::ReadOnlyDataWithRel
                                | SectionKind::UninitializedData
                        ),
                        "{name}+{at:#x} -> {:?}",
                        section.name()
                    );
                    None
                }
                target => panic!("{name}+{at:#x} -> {target:?}"),
            };
            let undefined = target.as_ref().is_some_and(|symbol| symbol.is_undefined());
            if code && let Some(symbol) = target.as_ref().filter(|symbol| !symbol.is_undefined()) {
                // 定義した記号は、moduleの関数か、データの物か、それを持つ節である
                let target = symbol_name(&file, symbol);
                let function = symbol.kind() == SymbolKind::Text
                    && (target.starts_with("eml$") || eml_native::names::name(&target).is_some());
                let data = symbol.kind() == SymbolKind::Data
                    && (target.starts_with(".Ldata") || target == eml_native::names::APP);
                let section = symbol.kind() == SymbolKind::Section;
                assert!(
                    function || data || section,
                    "{name}+{at:#x} -> {target} ({:?})",
                    symbol.kind()
                );
            }
            let target = target.map(|symbol| symbol_name(&file, &symbol));
            assert_ne!(class, Class::Got, "{name}+{at:#x} -> {target:?}");
            assert_ne!(
                class,
                Class::Other,
                "{name}+{at:#x} -> {target:?}: {:?}",
                relocation.flags()
            );
            if code {
                assert_ne!(class, Class::Absolute, "{name}+{at:#x} -> {target:?}");
                if undefined {
                    assert_eq!(class, Class::Branch, "{name}+{at:#x} -> {target:?}");
                }
            } else {
                assert_eq!(class, Class::Absolute, "{name}+{at:#x} -> {target:?}");
            }
        }
    }
    seen
}

#[test]
fn code_has_only_relative_and_branch_relocations() {
    assert!(check(SMALL) > 0);
    assert!(check(&wide()) > 0);
    assert!(check(SHAPES) > 0);
}
