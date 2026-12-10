//! Linuxの`/proc/self/maps`の文を読む。ファイルを読むのは呼ぶ側で、ここは文だけを受け取るので、どのtargetでも組める
//! (docs/implementation/architecture.mdの「`eml_prof`の内部」)。

use crate::record::Image;

/// 1行の欄。
struct Line<'a> {
    start: usize,
    end: usize,
    perms: &'a [u8],
    offset: u64,
    path: &'a str,
}

/// `start-end perms offset dev inode path`の1行を読む。道は空白を含みうるので、inodeの後の残りをすべて取る。
fn line(text: &str) -> Option<Line<'_>> {
    let (range, rest) = text.split_once(' ')?;
    let (perms, rest) = rest.split_once(' ')?;
    let (offset, rest) = rest.split_once(' ')?;
    let (_dev, rest) = rest.split_once(' ')?;
    let path = rest
        .split_once(' ')
        .map_or("", |(_inode, path)| path.trim());
    let (start, end) = range.split_once('-')?;
    Some(Line {
        start: usize::from_str_radix(start, 16).ok()?,
        end: usize::from_str_radix(end, 16).ok()?,
        perms: perms.as_bytes(),
        offset: u64::from_str_radix(offset, 16).ok()?,
        path,
    })
}

/// 番地`addr`を持つ行の始まりと終わり。その行が読めないか、持つ行がなければ`None`である。
pub(crate) fn line_of(text: &str, addr: usize) -> Option<(usize, usize)> {
    let line = text
        .lines()
        .filter_map(line)
        .find(|line| line.start <= addr && addr < line.end)?;
    (line.perms.first() == Some(&b'r')).then_some((line.start, line.end))
}

/// ファイルに裏打ちされた、実行できる写像。
pub(crate) fn images(text: &str) -> Vec<Image<'_>> {
    text.lines()
        .filter_map(line)
        .filter(|line| line.perms.get(2) == Some(&b'x') && line.path.starts_with('/'))
        .map(|line| Image {
            start: line.start as u64,
            end: line.end as u64,
            offset: line.offset,
            path: line.path,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAPS: &str = "\
555555554000-555555556000 r--p 00000000 08:01 1234                       /usr/bin/eml
555555556000-55555555a000 r-xp 00002000 08:01 1234                       /usr/bin/eml
7ffff7d00000-7ffff7dd0000 ---p 00000000 00:00 0
7ffff7dd0000-7ffff7df8000 r-xp 00028000 08:01 99                         /usr/lib/my libc.so.6 (deleted)
7ffff7ff9000-7ffff7ffd000 r--p 00000000 00:00 0                          [vvar]
7ffff7ffd000-7ffff7fff000 r-xp 00000000 00:00 0                          [vdso]
7ffffffdd000-7ffffffff000 rw-p 00000000 00:00 0                          [stack]
ffffffffff600000-ffffffffff601000 --xp 00000000 00:00 0                  [vsyscall]
";

    #[test]
    fn finds_the_line_that_holds_an_address() {
        let stack = Some((0x7fff_fffd_d000, 0x7fff_ffff_f000));
        assert_eq!(line_of(MAPS, 0x7fff_ffff_e123), stack);
        assert_eq!(line_of(MAPS, 0x7fff_fffd_d000), stack);
        assert_eq!(line_of(MAPS, 0x7fff_ffff_efff), stack);
        // 終わりは含まない。行の間の番地を持つ行はない
        assert_eq!(line_of(MAPS, 0x7fff_ffff_f000), None);
        assert_eq!(line_of(MAPS, 0x7fff_f7df_8000), None);
        assert_eq!(line_of("", 0x1000), None);
        assert_eq!(line_of("not a maps line\n", 0x1000), None);
    }

    #[test]
    fn a_grown_stack_has_a_lower_start() {
        let grown = MAPS.replace("7ffffffdd000-7ffffffff000", "7ffffffbd000-7ffffffff000");
        assert_eq!(
            line_of(MAPS, 0x7fff_ffff_e000),
            Some((0x7fff_fffd_d000, 0x7fff_ffff_f000))
        );
        assert_eq!(
            line_of(&grown, 0x7fff_ffff_e000),
            Some((0x7fff_fffb_d000, 0x7fff_ffff_f000))
        );
    }

    #[test]
    fn a_split_stack_gives_the_line_that_holds_the_address() {
        let split = MAPS.replace(
            "7ffffffdd000-7ffffffff000 rw-p",
            "7ffffffbd000-7ffffffdd000 rw-p 00000000 00:00 0\n7ffffffdd000-7ffffffff000 rw-p",
        );
        assert_eq!(
            line_of(&split, 0x7fff_ffff_e000),
            Some((0x7fff_fffd_d000, 0x7fff_ffff_f000))
        );
        assert_eq!(
            line_of(&split, 0x7fff_fffc_0000),
            Some((0x7fff_fffb_d000, 0x7fff_fffd_d000))
        );
    }

    #[test]
    fn an_unreadable_line_is_none() {
        assert_eq!(line_of(MAPS, 0x7fff_f7d0_1000), None);
        assert_eq!(line_of(MAPS, 0xffff_ffff_ff60_0000), None);
    }

    #[test]
    fn lists_the_file_backed_executable_mappings() {
        assert_eq!(
            images(MAPS),
            [
                Image {
                    start: 0x5555_5555_6000,
                    end: 0x5555_5555_a000,
                    offset: 0x2000,
                    path: "/usr/bin/eml",
                },
                Image {
                    start: 0x7fff_f7dd_0000,
                    end: 0x7fff_f7df_8000,
                    offset: 0x28000,
                    path: "/usr/lib/my libc.so.6 (deleted)",
                },
            ]
        );
        assert_eq!(images(""), []);
    }
}
