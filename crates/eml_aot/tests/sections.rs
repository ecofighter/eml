//! objectの節とload command。巻き戻しの表を持たず、ELFは`.note.GNU-stack`を持ち、Mach-Oはリンカへの指示の
//! `LC_LINKER_OPTION`を持たない (docs/spec/native.mdの「AOTのobject」)。
use object::read::macho::MachOFile64;
use object::{BinaryFormat, Endianness, Object, ObjectSection, macho};

use crate::common::{SHAPES, program, wide};

fn check(text: &str) {
    let bytes = eml_aot::object(&program(text))
        .unwrap_or_else(|error| panic!("{error:?}"))
        .bytes;
    let file = object::File::parse(&*bytes).expect("the object parses");
    let names: Vec<&str> = file
        .sections()
        .map(|section| section.name().unwrap_or_default())
        .collect();
    for name in &names {
        assert!(
            ![
                ".eh_frame",
                "__eh_frame",
                ".pdata",
                ".xdata",
                "__compact_unwind"
            ]
            .contains(name),
            "{name} is an unwind table"
        );
    }
    match file.format() {
        BinaryFormat::Elf => assert!(names.contains(&".note.GNU-stack"), "{names:?}"),
        BinaryFormat::MachO => {
            let macho = MachOFile64::<Endianness>::parse(&*bytes).expect("a 64-bit Mach-O");
            let mut commands = macho.macho_load_commands().expect("load commands");
            while let Some(command) = commands.next().expect("a load command") {
                assert_ne!(command.cmd(), macho::LC_LINKER_OPTION, "a linker option");
            }
        }
        _ => {}
    }
}

#[test]
fn the_object_has_no_unwind_tables_or_linker_options() {
    check(&wide());
    check(SHAPES);
}
