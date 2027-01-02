//! IRのテキストの綴りの規則(docs/spec/lir.mdの「字句」)。Core IRとLIRのテキストのどちらも、文字列と浮動小数点数を
//! ここの規則だけで書いて読む。値ごとに綴りが1つなので、書いたテキストのバイトを比べられる。依存のない葉のcrateに
//! 置くのは、両方のIRとCSTのdumpが同じ規則を使うためである。

use std::fmt::Write;

use crate::{
    Address, EffectRow, Extern, ExternEffect, ExternType, FloatBits, FunctionRow, RuntimeEntry,
    TypeRow,
};

/// 文字列を`"`で囲んで書く。逃がすのは`"`、`\`、制御文字だけで、ほかのスカラー値はそのまま書く。
pub fn quote(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\0' => out.push_str("\\0"),
            c if is_control(c) => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `text`の先頭の引用した文字列を1つ読み、値と使ったバイト数を返す。`quote`が書く綴りだけを受け付け、ほかはどれも
/// `None`にする。生の制御文字、`\'`、そのまま書ける文字の`\u{…}`も断る。
pub fn unquote(text: &str) -> Option<(String, usize)> {
    let mut chars = text.char_indices();
    if chars.next()?.1 != '"' {
        return None;
    }
    let mut value = String::new();
    while let Some((at, c)) = chars.next() {
        match c {
            '"' => return Some((value, at + 1)),
            '\\' => {
                let escaped = match chars.next()?.1 {
                    '"' => '"',
                    '\\' => '\\',
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    '0' => '\0',
                    'u' => unicode_escape(&mut chars)?,
                    _ => return None,
                };
                value.push(escaped);
            }
            c if is_control(c) || matches!(c, '\n' | '\r' | '\t' | '\0') => return None,
            c => value.push(c),
        }
    }
    None
}

/// `\u`の後の`{h}`。`quote`が`\u{…}`で書く制御文字だけを、小文字の16進で先頭の0なしに書いたときだけ受け付ける。
fn unicode_escape(chars: &mut std::str::CharIndices<'_>) -> Option<char> {
    if chars.next()?.1 != '{' {
        return None;
    }
    let mut hex = String::new();
    loop {
        match chars.next()?.1 {
            '}' => break,
            c @ ('0'..='9' | 'a'..='f') if hex.len() < 6 => hex.push(c),
            _ => return None,
        }
    }
    if hex.is_empty() || hex.starts_with('0') {
        return None;
    }
    let c = char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?;
    is_control(c).then_some(c)
}

/// `quote`が`\u{…}`で書く制御文字。名前のある逃がし(`\n`、`\r`、`\t`、`\0`)を持つものは含まない。
fn is_control(c: char) -> bool {
    matches!(c, '\u{1}'..='\u{1f}' | '\u{7f}') && !matches!(c, '\n' | '\r' | '\t')
}

/// 浮動小数点数の綴り。同じビットに読み戻る最も短い10進を書く。`1e-4 ≤ |x| < 1e16`と0は小数部を1桁以上持つ
/// 位取りの形で、ほかは`d[.ddd]e<exp>`の形である。特別な値は`inf`、`-inf`、`NaN`である。
pub fn write_float(bits: FloatBits) -> String {
    let value = bits.value();
    if value.is_nan() {
        return "NaN".to_string();
    }
    let sign = if value.is_sign_negative() { "-" } else { "" };
    if value.is_infinite() {
        return format!("{sign}inf");
    }
    // `{:e}`は最も短い桁を`d[.ddd]e<exp>`で書く。桁と指数だけを取り、形はここで決める
    let scientific = format!("{:e}", value.abs());
    let (mantissa, exponent) = scientific
        .split_once('e')
        .expect("`{:e}` writes an exponent");
    let exponent: i32 = exponent.parse().expect("`{:e}` writes a decimal exponent");
    let digits: String = mantissa.chars().filter(|&c| c != '.').collect();
    if value != 0.0 && !(-4..16).contains(&exponent) {
        return format!("{sign}{mantissa}e{exponent}");
    }
    let point = exponent + 1;
    if point <= 0 {
        let zeros = "0".repeat(point.unsigned_abs() as usize);
        return format!("{sign}0.{zeros}{digits}");
    }
    let point = point as usize;
    if digits.len() <= point {
        let zeros = "0".repeat(point - digits.len());
        format!("{sign}{digits}{zeros}.0")
    } else {
        format!("{sign}{}.{}", &digits[..point], &digits[point..])
    }
}

/// `write_float`が書く綴りだけを読む。`NaN`は`f64::NAN`のビットに読む。
pub fn read_float(word: &str) -> Option<FloatBits> {
    let value: f64 = word.parse().ok()?;
    let bits = if value.is_nan() {
        FloatBits::new(f64::NAN)
    } else {
        FloatBits::new(value)
    };
    (write_float(bits) == word).then_some(bits)
}

/// 表の行を、表の順に1行ずつ書く。ABIの識別子(docs/spec/native.mdの「ABIの識別子」)と継ぎ目の要約値
/// (docs/spec/seam.mdの「要約値」)が、同じ文を使う。行の型は`..`なしで分解するので、欄が増えるとコンパイルの誤りになる。
pub fn rows() -> String {
    let mut out = String::new();
    for &item in Extern::ALL {
        let FunctionRow {
            name,
            params,
            ret,
            param_marks,
            ret_mark,
            purity,
            faults,
            writes,
            borrowed,
            with_args,
            held,
        } = *item.row();
        let _ = writeln!(
            out,
            "extern fn {name} params={params:?} ret={ret:?} param_marks={param_marks:?} \
             ret_mark={ret_mark:?} purity={purity:?} faults={faults} writes={writes} \
             borrowed={borrowed:?} with_args={with_args:?} held={held:?}"
        );
    }
    for &item in ExternType::ALL {
        let TypeRow {
            name,
            linearity,
            params,
            kind_follows_params,
            region,
            repr,
            address,
        } = item.row();
        let address = match address {
            Some(Address { made_by, used_by }) => {
                format!("made_by={made_by:?} used_by={used_by:?}")
            }
            None => "-".into(),
        };
        let _ = writeln!(
            out,
            "extern type {name} linearity={linearity:?} params={params} \
             kind_follows_params={kind_follows_params} region={region} repr={repr:?} address={address}"
        );
    }
    for &item in ExternEffect::ALL {
        let EffectRow {
            name,
            params,
            multiplicity,
        } = item.row();
        let _ = writeln!(
            out,
            "extern effect {name} params={params} multiplicity={multiplicity:?}"
        );
    }
    for &item in RuntimeEntry::ALL {
        let _ = writeln!(
            out,
            "extern entry {} params={:?} ret={:?}",
            item.name(),
            item.params(),
            item.ret()
        );
    }
    out
}
