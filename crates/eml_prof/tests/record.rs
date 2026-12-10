//! プロファイルのファイルの記録と読み手 (docs/implementation/architecture.mdの「`eml_prof`の内部」)。読み手はどのバイト
//! 列でもpanicせず、確かめていない長さから確保せず、切れた末尾か壊れた記録で止まる。

use eml_prof::record::{
    Beat, End, Header, Image, MAGIC, Reader, Record, Same, Sample, Slot, Start, State, Stop, Walk,
};

fn header(images: Option<Vec<Image<'static>>>) -> Header<'static> {
    Header {
        version: 1,
        arch: "x86_64",
        os: "linux",
        hz: 1000,
        origin: 1_700_000_000_000_000_000,
        width: 8,
        states: vec!["run", "idle", "join", "park"],
        images,
    }
}

fn sample(aux: [Option<u64>; 2]) -> Sample {
    Sample {
        tick: 41,
        reg: 3,
        lost: 2,
        walk: Walk::Top,
        pc: 0x5555_0000_1234,
        walked: 70,
        aux,
        leaf: 2,
        slots: vec![
            Slot {
                addr: 0x5555_0000_2000,
                count: 1,
            },
            Slot {
                addr: 0x5555_0000_3000,
                count: 60,
            },
            Slot {
                addr: 0x7f00_0000_4000,
                count: 9,
            },
        ],
    }
}

/// どの種類の記録も1つ以上持つ並び。
fn every_record() -> Vec<Record<'static>> {
    vec![
        Record::Header(header(Some(vec![
            Image {
                start: 0x5555_0000_0000,
                end: 0x5555_0010_0000,
                offset: 0x1000,
                path: "/usr/bin/eml",
            },
            Image {
                start: 0x7f00_0000_0000,
                end: 0x7f00_0020_0000,
                offset: 0,
                path: "/lib/libc.so.6 (deleted)",
            },
        ]))),
        Record::Load(b"\x01\x02payload"),
        Record::Start(Start {
            tick: 40,
            reg: 3,
            id: 1,
            state: 0,
        }),
        Record::Sample(sample([Some(0x5555_0000_2100), None])),
        Record::Sample(Sample {
            walk: Walk::Broken,
            slots: Vec::new(),
            leaf: 0,
            ..sample([None, None])
        }),
        Record::Same(Same { tick: 42, reg: 3 }),
        Record::State(State {
            tick: 43,
            reg: 3,
            state: 1,
        }),
        Record::End(End { tick: 44, reg: 3 }),
        Record::Beat(Beat {
            tick: 100,
            time: 100_000_000,
            foreign: 4,
            unregistered: 1,
        }),
    ]
}

/// 長さと数の欄を持つ2つの種類と、決まった長さの種類を1つずつ並べた、小さい並び。どの長さで切るか、どのビットを反
/// 転するかを1つずつ試すので、Miriの時間に合わせて小さくする。
fn small() -> Vec<Record<'static>> {
    vec![
        Record::Header(Header {
            arch: "a",
            os: "o",
            states: vec!["r"],
            images: Some(vec![Image {
                start: 1,
                end: 2,
                offset: 3,
                path: "/p",
            }]),
            ..header(None)
        }),
        Record::Sample(Sample {
            slots: vec![Slot { addr: 5, count: 2 }],
            leaf: 1,
            ..sample([Some(4), None])
        }),
        Record::Same(Same { tick: 42, reg: 3 }),
    ]
}

/// 記録を並べたファイルと、各記録の終わりの位置。
fn file(records: &[Record<'_>]) -> (Vec<u8>, Vec<usize>) {
    let mut bytes = MAGIC.to_vec();
    let mut ends = Vec::new();
    for record in records {
        record.encode(&mut bytes).unwrap();
        ends.push(bytes.len());
    }
    (bytes, ends)
}

/// 読めた記録と、止まった理由。
fn read(bytes: &[u8]) -> Option<(Vec<Record<'_>>, Stop)> {
    let mut reader = Reader::new(bytes).ok()?;
    let records: Vec<Record<'_>> = reader.by_ref().collect();
    Some((records, reader.stop().unwrap()))
}

#[test]
fn round_trips_every_record() {
    let records = every_record();
    let (bytes, _) = file(&records);
    assert_eq!(read(&bytes), Some((records, Stop::End)));
    let without_images = vec![Record::Header(header(None))];
    let (bytes, _) = file(&without_images);
    assert_eq!(read(&bytes), Some((without_images, Stop::End)));
    for aux in [[None, Some(7)], [Some(0), Some(u64::MAX)]] {
        let one = vec![Record::Sample(sample(aux))];
        let (bytes, _) = file(&one);
        assert_eq!(read(&bytes), Some((one, Stop::End)));
    }
}

#[test]
fn every_truncation_stops_cleanly() {
    let records = small();
    let (bytes, ends) = file(&records);
    for len in 0..=bytes.len() {
        let Some((read, stop)) = read(&bytes[..len]) else {
            assert!(len < MAGIC.len(), "a prefix of {len} bytes is refused");
            continue;
        };
        let whole = ends.iter().filter(|&&end| end <= len).count();
        assert_eq!(read, records[..whole], "a prefix of {len} bytes");
        let expected = if len == MAGIC.len() || ends.contains(&len) {
            Stop::End
        } else {
            Stop::Truncated
        };
        assert_eq!(stop, expected, "a prefix of {len} bytes");
    }
}

#[test]
fn bit_flips_never_panic() {
    let records = small();
    let (mut bytes, _) = file(&records);
    assert_eq!(read(&bytes), Some((records, Stop::End)));
    for bit in 0..bytes.len() * 8 {
        bytes[bit / 8] ^= 1 << (bit % 8);
        // どの記録も5バイトの頭を持つので、読める記録の数はそれで抑えられる
        if let Ok(mut reader) = Reader::new(&bytes) {
            assert!(reader.by_ref().count() <= bytes.len() / 5);
            assert!(reader.stop().is_some());
        }
        bytes[bit / 8] ^= 1 << (bit % 8);
    }
}

#[test]
fn an_unknown_kind_stops_the_reader() {
    let (mut bytes, _) = file(&[Record::Same(Same { tick: 1, reg: 0 })]);
    bytes.extend_from_slice(&[0xee, 3, 0, 0, 0, 1, 2, 3]);
    Record::Same(Same { tick: 2, reg: 0 })
        .encode(&mut bytes)
        .unwrap();
    assert_eq!(
        read(&bytes),
        Some((
            vec![Record::Same(Same { tick: 1, reg: 0 })],
            Stop::Unknown(0xee)
        ))
    );
}

#[test]
fn a_wrong_magic_is_refused() {
    let (bytes, _) = file(&every_record());
    for at in 0..MAGIC.len() {
        let mut wrong = bytes.clone();
        wrong[at] ^= 0x20;
        assert!(Reader::new(&wrong).is_err(), "byte {at} of the magic");
    }
    assert!(Reader::new(&bytes).is_ok());
}

#[test]
fn start_and_end_round_trip() {
    let records = vec![
        Record::Start(Start {
            tick: 0,
            reg: u64::MAX,
            id: u32::MAX,
            state: 3,
        }),
        Record::End(End {
            tick: u64::MAX,
            reg: u64::MAX,
        }),
    ];
    let (bytes, _) = file(&records);
    assert_eq!(read(&bytes), Some((records, Stop::End)));
}

#[test]
fn a_truncated_end_stops_the_reader() {
    let start = Record::Start(Start {
        tick: 7,
        reg: 1,
        id: 0,
        state: 0,
    });
    let (bytes, ends) = file(&[start.clone(), Record::End(End { tick: 9, reg: 1 })]);
    for len in ends[0] + 1..bytes.len() {
        assert_eq!(
            read(&bytes[..len]),
            Some((vec![start.clone()], Stop::Truncated)),
            "a prefix of {len} bytes"
        );
    }
}
