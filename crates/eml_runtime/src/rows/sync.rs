//! 同期の行の一覧。スケジューラに触れない行の本体を持つ (docs/spec/native.mdの「externの失敗」)。展開`rows!`が、行ごとの
//! 本体とエントリ`eml_x_<変種>`と表`SYNC_ENTRIES`を作る。
#![allow(unsafe_code)]

use eml_extern::Extern;
use eml_heap::externs::{Fault, Raised};
use eml_heap::{Form, Handle, ReadAmount, Stream, Word, Write, WriteMode, externs};

use eml_sched::error::RunFault;

use crate::rows::concat::{array_concat, unboxed_concat};
use crate::{gui, tls};

rows! {
    pub(crate) export const SYNC_ENTRIES;
    type Error = RunFault;

    [plain] fn Println(ctx, s: obj) -> unit {
        ctx.println(Stream::Out, s)?;
        Ok(())
    }
    [plain] fn Eprintln(ctx, s: obj) -> unit {
        ctx.println(Stream::Err, s)?;
        Ok(())
    }
    [plain] fn IntShow | ByteDisplay(ctx, n: int) -> obj { Ok(ctx.int_show(n)) }
    // SAFETY: `Char`の語はUnicodeのスカラー値である (docs/spec/lir.mdの「値の表現」)
    [plain] fn CharShow(ctx, c: int) -> obj { Ok(ctx.char_show(c)) }
    [plain] fn CharDisplay(ctx, c: int) -> obj { Ok(ctx.char_display(c)) }
    [plain] fn StrShow(ctx, s: obj) -> obj { Ok(ctx.string_show(s)?) }
    [plain] fn StrNe(ctx, a: obj, b: obj) -> enum { Ok(ctx.string_ne(a, b)?) }
    [plain] fn StrCharAt(ctx, i: int, s: obj) -> int { Ok(ctx.string_char_at(i, s)?) }
    [plain] fn StrSlice(ctx, start: int, end: int, s: obj) -> obj {
        Ok(ctx.string_slice(start, end, s)?)
    }
    // SAFETY: `Char`の語はUnicodeのスカラー値である (docs/spec/lir.mdの「値の表現」)
    [plain] fn StrPush(ctx, c: int, s: obj) -> obj { Ok(ctx.string_push_char(c, s)?) }
    [plain] fn StrTruncate(ctx, n: int, s: obj) -> obj { Ok(ctx.string_truncate(n, s)?) }
    [plain] fn StrFindFrom(ctx, needle: obj, from: int, s: obj) -> int {
        Ok(ctx.string_find_from(needle, from, s)?)
    }
    [plain] fn StringDecode(ctx, b: obj) -> obj { Ok(ctx.string_decode(b)?) }
    [plain] fn BytesEmpty(ctx, _u: unit) -> obj { Ok(ctx.bytes_empty()?) }
    [plain] fn BytesAppend(ctx, a: obj, b: obj) -> obj { Ok(ctx.bytes_append(a, b)?) }
    [plain] fn BytesAppendSlice(ctx, start: int, end: int, src: obj, dst: obj) -> obj {
        Ok(ctx.bytes_append_part(start, end, src, dst)?)
    }
    [plain] fn BytesSlice(ctx, start: int, end: int, b: obj) -> obj {
        Ok(ctx.bytes_slice(start, end, b)?)
    }
    [plain] fn BytesTruncate(ctx, n: int, b: obj) -> obj { Ok(ctx.bytes_truncate(n, b)?) }
    [plain] fn BytesOfString(ctx, s: obj) -> obj { Ok(ctx.bytes_of_string(s)?) }
    [plain] fn BytesEq(ctx, a: obj, b: obj) -> enum { Ok(ctx.bytes_eq(a, b)?) }
    [plain] fn BytesNe(ctx, a: obj, b: obj) -> enum { Ok(ctx.bytes_ne(a, b)?) }
    [plain] fn BytesCompare(ctx, a: obj, b: obj) -> enum { Ok(ctx.bytes_compare(a, b)?) }
    [plain] fn BytesFindFrom(ctx, needle: obj, from: int, b: obj) -> int {
        Ok(ctx.bytes_find_from(needle, from, b)?)
    }
    [plain] fn BytesMake(ctx, n: int, byte: int) -> obj { Ok(ctx.bytes_make(n, byte)?) }
    [plain] fn BytesWithCapacity(ctx, n: int) -> obj { Ok(ctx.bytes_with_capacity(n)?) }
    [plain] fn BytesSet(ctx, i: int, byte: int, b: obj) -> obj {
        Ok(ctx.bytes_set(i, byte, b)?)
    }
    [plain] fn BytesPush(ctx, byte: int, b: obj) -> obj { Ok(ctx.bytes_push(byte, b)?) }
    [plain] fn BytesFindByte(ctx, byte: int, from: int, b: obj) -> int {
        Ok(ctx.bytes_find_byte(byte, from, b)?)
    }
    [plain] fn FloatShow(ctx, x: float) -> obj { Ok(ctx.float_show(x)) }
    [plain] fn StrConcat(ctx, a: obj, b: obj) -> obj { Ok(ctx.string_append(a, b)?) }
    [plain] fn StrEq(ctx, a: obj, b: obj) -> enum { Ok(ctx.string_eq(a, b)?) }
    [plain] fn StrCompare(ctx, a: obj, b: obj) -> enum { Ok(ctx.string_compare(a, b)?) }
    [plain] fn FloatMod(_, a: float, b: float) -> float { Ok(externs::float_rem(a, b)) }
    [plain] fn IntNeg(_, a: int) -> int { Ok(externs::int_negate(a)?) }
    [plain] fn CharToInt | ByteToInt | CharOfByte(_, a: int) -> int { Ok(a) }
    [plain] fn FloatNeg(_, a: float) -> float { Ok(externs::float_negate(a)) }
    [plain] fn IntAdd(_, a: int, b: int) -> int { Ok(externs::int_add(a, b)?) }
    [plain] fn IntSub(_, a: int, b: int) -> int { Ok(externs::int_sub(a, b)?) }
    [plain] fn IntMul(_, a: int, b: int) -> int { Ok(externs::int_mul(a, b)?) }
    [plain] fn IntDiv | ByteDiv(_, a: int, b: int) -> int { Ok(externs::int_div(a, b)?) }
    [plain] fn IntMod | ByteMod(_, a: int, b: int) -> int { Ok(externs::int_rem(a, b)?) }
    [plain] fn IntEq | CharEq | ByteEq(_, a: int, b: int) -> enum { Ok(externs::int_eq(a, b)) }
    [plain] fn IntNe | CharNe | ByteNe(_, a: int, b: int) -> enum { Ok(externs::int_ne(a, b)) }
    [plain] fn IntLt | CharLt | ByteLt(_, a: int, b: int) -> enum { Ok(externs::int_lt(a, b)) }
    [plain] fn IntLe | CharLe | ByteLe(_, a: int, b: int) -> enum { Ok(externs::int_le(a, b)) }
    [plain] fn IntGt | CharGt | ByteGt(_, a: int, b: int) -> enum { Ok(externs::int_gt(a, b)) }
    [plain] fn IntGe | CharGe | ByteGe(_, a: int, b: int) -> enum { Ok(externs::int_ge(a, b)) }
    [plain] fn IntCompare | CharCompare | ByteCompare(_, a: int, b: int) -> enum {
        Ok(externs::int_compare(a, b))
    }
    [plain] fn FloatAdd(_, a: float, b: float) -> float { Ok(externs::float_add(a, b)) }
    [plain] fn FloatSub(_, a: float, b: float) -> float { Ok(externs::float_sub(a, b)) }
    [plain] fn FloatMul(_, a: float, b: float) -> float { Ok(externs::float_mul(a, b)) }
    [plain] fn FloatDiv(_, a: float, b: float) -> float { Ok(externs::float_div(a, b)) }
    [plain] fn FloatEq(_, a: float, b: float) -> enum { Ok(externs::float_eq(a, b)) }
    [plain] fn FloatNe(_, a: float, b: float) -> enum { Ok(externs::float_ne(a, b)) }
    [plain] fn FloatLt(_, a: float, b: float) -> enum { Ok(externs::float_lt(a, b)) }
    [plain] fn FloatLe(_, a: float, b: float) -> enum { Ok(externs::float_le(a, b)) }
    [plain] fn FloatGt(_, a: float, b: float) -> enum { Ok(externs::float_gt(a, b)) }
    [plain] fn FloatGe(_, a: float, b: float) -> enum { Ok(externs::float_ge(a, b)) }
    [plain] fn BoolEq(_, a: enum, b: enum) -> enum { Ok(externs::bool_eq(a, b)) }
    [plain] fn BoolNe(_, a: enum, b: enum) -> enum { Ok(externs::bool_ne(a, b)) }
    [plain] fn CharOfInt(_, n: int) -> int { Ok(externs::char_of_int(n)?) }
    [plain] fn ByteOfInt(_, n: int) -> int { Ok(externs::byte_of_int(n)?) }
    [plain] fn ByteNeg(_, a: int) -> int { Ok(externs::byte_negate(a)?) }
    [plain] fn ByteAdd(_, a: int, b: int) -> int { Ok(externs::byte_add(a, b)?) }
    [plain] fn ByteSub(_, a: int, b: int) -> int { Ok(externs::byte_sub(a, b)?) }
    [plain] fn ByteMul(_, a: int, b: int) -> int { Ok(externs::byte_mul(a, b)?) }
    [plain] fn ByteWrap(_, n: int) -> int { Ok(externs::byte_wrap(n)) }
    [plain] fn IntAnd | ByteAnd(_, a: int, b: int) -> int { Ok(externs::int_and(a, b)) }
    [plain] fn IntOr | ByteOr(_, a: int, b: int) -> int { Ok(externs::int_or(a, b)) }
    [plain] fn IntXor | ByteXor(_, a: int, b: int) -> int { Ok(externs::int_xor(a, b)) }
    [plain] fn IntComplement(_, a: int) -> int { Ok(externs::int_complement(a)) }
    [plain] fn ByteComplement(_, a: int) -> int { Ok(externs::byte_complement(a)) }
    [plain] fn IntShl(_, a: int, n: int) -> int { Ok(externs::int_shl(a, n)) }
    [plain] fn IntShr(_, a: int, n: int) -> int { Ok(externs::int_shr(a, n)) }
    [plain] fn ByteShl(_, a: int, n: int) -> int { Ok(externs::byte_shl(a, n)) }
    [plain] fn ByteShr(_, a: int, n: int) -> int { Ok(externs::byte_shr(a, n)) }
    [plain] fn CheckIndex(_, index: int, len: int) -> unit {
        externs::check_index(index, len)?;
        Ok(())
    }
    [plain] fn FloatCompare(_, a: float, b: float) -> enum { Ok(externs::float_compare(a, b)) }
    [plain] fn FloatShowsMinus(_, x: float) -> enum { Ok(externs::float_shows_minus(x)) }
    [plain] fn FloatOfInt(_, n: int) -> float { Ok(externs::float_of_int(n)) }
    [plain] fn FloatTruncate(_, x: float) -> int { Ok(externs::float_truncate(x)?) }
    [plain] fn FloatFloor(_, x: float) -> int { Ok(externs::float_floor(x)?) }
    [plain] fn FloatCeil(_, x: float) -> int { Ok(externs::float_ceil(x)?) }
    [plain] fn FloatRound(_, x: float) -> int { Ok(externs::float_round(x)?) }
    [plain] fn FloatSqrt(_, x: float) -> float { Ok(externs::float_sqrt(x)) }
    [plain] fn FloatAbs(_, x: float) -> float { Ok(externs::float_abs(x)) }
    [plain] fn FloatSin(_, x: float) -> float { Ok(externs::float_sin(x)) }
    [plain] fn FloatCos(_, x: float) -> float { Ok(externs::float_cos(x)) }
    [plain] fn FloatExp(_, x: float) -> float { Ok(externs::float_exp(x)) }
    [plain] fn FloatLog(_, x: float) -> float { Ok(externs::float_log(x)) }
    [plain] fn FloatPow(_, x: float, y: float) -> float { Ok(externs::float_pow(x, y)) }
    [plain] fn FloatInfinity(_, _u: unit) -> float { Ok(externs::float_infinity()) }
    [plain] fn FloatNan(_, _u: unit) -> float { Ok(externs::float_nan()) }
    [plain] fn FloatToFixed(ctx, digits: int, x: float) -> obj {
        Ok(ctx.float_to_fixed(digits, x)?)
    }
    [plain] fn FloatCanParse(ctx, s: obj) -> enum {
        Ok(if ctx.string_to_float(s)?.is_some() {
            externs::TRUE
        } else {
            externs::FALSE
        })
    }
    // `std.Float.parse`は読める文字列にだけ呼ぶ。読めない文字列にはNaNを返す
    [plain] fn FloatParseRaw(ctx, s: obj) -> float {
        Ok(ctx.string_to_float(s)?.unwrap_or(f64::NAN))
    }
    [plain] fn ArrayMake(ctx, n: int, x: tobj) -> obj { Ok(ctx.array_make(n, x, false)?) }
    [plain] fn MutArrayMake(ctx, n: int, x: tobj) -> obj { Ok(ctx.array_make(n, x, true)?) }
    [plain] fn MutArrayEmpty(ctx, _u: unit) -> obj { Ok(ctx.array_empty(true)?) }
    [plain] fn ArrayThaw(ctx, a: obj) -> obj { Ok(ctx.array_thaw(a)?) }
    [plain] fn ArrayConcat(ctx, chunks: obj) -> obj { Ok(array_concat(ctx, chunks)?) }
    [plain] fn MutArrayFreeze(ctx, m: obj) -> obj { Ok(ctx.array_freeze(m)?) }
    // Floatの行とIntの行は、スロットの生のビットで同じ`Ctx`の操作を呼ぶ
    // (docs/spec/native.mdの「行の下ろし方」)
    [plain] fn UnboxedArrayMakeFloat(ctx, n: int, x: float) -> obj {
        Ok(ctx.unboxed_make(n, x.to_bits(), false)?)
    }
    [plain] fn UnboxedArrayMakeInt(ctx, n: int, x: int) -> obj {
        Ok(ctx.unboxed_make(n, x as u64, false)?)
    }
    [plain] fn MutUnboxedArrayMakeFloat(ctx, n: int, x: float) -> obj {
        Ok(ctx.unboxed_make(n, x.to_bits(), true)?)
    }
    [plain] fn MutUnboxedArrayMakeInt(ctx, n: int, x: int) -> obj {
        Ok(ctx.unboxed_make(n, x as u64, true)?)
    }
    [plain] fn MutUnboxedArrayEmpty(ctx, _u: unit) -> obj { Ok(ctx.unboxed_empty(true)?) }
    [plain] fn MutUnboxedArrayFillFloat(ctx, a: obj, x: float) -> obj {
        Ok(ctx.unboxed_fill(a, x.to_bits())?)
    }
    [plain] fn MutUnboxedArrayFillInt(ctx, a: obj, x: int) -> obj {
        Ok(ctx.unboxed_fill(a, x as u64)?)
    }
    [plain] fn UnboxedArrayThaw(ctx, a: obj) -> obj { Ok(ctx.unboxed_thaw(a)?) }
    [plain] fn UnboxedArrayConcat(ctx, chunks: obj) -> obj {
        Ok(unboxed_concat(ctx, chunks)?)
    }
    [plain] fn MutUnboxedArrayFreeze(ctx, m: obj) -> obj { Ok(ctx.unboxed_freeze(m)?) }
    [plain] fn ArrayLength | MutArrayLength(ctx, a: obj) -> int { Ok(ctx.array_length(a)?) }
    [plain] fn ArrayGet | MutArrayRead(ctx, a: obj, i: int) -> tobj { Ok(ctx.array_get(a, i)?) }
    [plain] fn ArraySet | MutArrayWrite(ctx, a: obj, i: int, x: tobj) -> obj {
        Ok(ctx.array_set(a, i, x)?)
    }
    [plain] fn UnboxedArrayLength | MutUnboxedArrayLength(ctx, a: obj) -> int {
        Ok(ctx.unboxed_length(a)?)
    }
    // Floatの行は`from_bits` / `to_bits`でビットをそのまま写すので、NaNのペイロードも残る。Floatの
    // getとsetの行の代わりにIntの行を呼べる
    [plain] fn UnboxedArrayGetFloat | MutUnboxedArrayReadFloat(ctx, a: obj, i: int) -> float {
        Ok(f64::from_bits(ctx.unboxed_get(a, i)?))
    }
    [plain] fn UnboxedArrayGetInt | MutUnboxedArrayReadInt(ctx, a: obj, i: int) -> int {
        Ok(ctx.unboxed_get(a, i)? as i64)
    }
    [plain] fn UnboxedArraySetFloat | MutUnboxedArrayWriteFloat(
        ctx, a: obj, i: int, x: float
    ) -> obj {
        Ok(ctx.unboxed_set(a, i, x.to_bits())?)
    }
    [plain] fn UnboxedArraySetInt | MutUnboxedArrayWriteInt(
        ctx, a: obj, i: int, x: int
    ) -> obj {
        Ok(ctx.unboxed_set(a, i, x as u64)?)
    }
    [plain] fn StrByteLength(ctx, s: obj) -> int { Ok(ctx.string_byte_length(s)?) }
    [plain] fn StrByteAt(ctx, i: int, s: obj) -> int { Ok(ctx.string_byte_at(i, s)?) }
    [plain] fn BytesLength | ShowBytesLength(ctx, b: obj) -> int { Ok(ctx.bytes_length(b)?) }
    [plain] fn BytesGet | ShowBytesGet(ctx, i: int, b: obj) -> int { Ok(ctx.bytes_get(i, b)?) }
    [plain] fn Open(ctx, path: obj) -> obj { Ok(ctx.fs_open(path, externs::Open::Read)?) }
    [plain] fn FileOutCreate(ctx, path: obj) -> obj {
        Ok(ctx.fs_open(path, externs::Open::Write(WriteMode::Truncate))?)
    }
    [plain] fn FileOutAppend(ctx, path: obj) -> obj {
        Ok(ctx.fs_open(path, externs::Open::Write(WriteMode::Append))?)
    }
    [plain] fn ReadAll(ctx, h: obj) -> obj {
        Ok(ctx.handle_read(h, Handle::FileIn, ReadAmount::All, Form::Text)?)
    }
    [plain] fn ReadLine(ctx, h: obj) -> obj {
        Ok(ctx.handle_read(h, Handle::FileIn, ReadAmount::Line, Form::Text)?)
    }
    [plain] fn ReadAllBytes(ctx, h: obj) -> obj {
        Ok(ctx.handle_read(h, Handle::FileIn, ReadAmount::All, Form::Bytes)?)
    }
    [plain] fn ReadLineBytes(ctx, h: obj) -> obj {
        Ok(ctx.handle_read(h, Handle::FileIn, ReadAmount::Line, Form::Bytes)?)
    }
    [plain] fn StdinReadAll(ctx, h: obj) -> obj {
        Ok(ctx.handle_read(h, Handle::Stdin, ReadAmount::All, Form::Text)?)
    }
    [plain] fn StdinReadLine(ctx, h: obj) -> obj {
        Ok(ctx.handle_read(h, Handle::Stdin, ReadAmount::Line, Form::Text)?)
    }
    [plain] fn StdinReadAllBytes(ctx, h: obj) -> obj {
        Ok(ctx.handle_read(h, Handle::Stdin, ReadAmount::All, Form::Bytes)?)
    }
    [plain] fn StdinReadLineBytes(ctx, h: obj) -> obj {
        Ok(ctx.handle_read(h, Handle::Stdin, ReadAmount::Line, Form::Bytes)?)
    }
    [plain] fn ProcReadAll(ctx, h: obj) -> obj {
        Ok(ctx.handle_read(h, Handle::Child, ReadAmount::All, Form::Text)?)
    }
    [plain] fn ProcReadLine(ctx, h: obj) -> obj {
        Ok(ctx.handle_read(h, Handle::Child, ReadAmount::Line, Form::Text)?)
    }
    [plain] fn ProcReadAllBytes(ctx, h: obj) -> obj {
        Ok(ctx.handle_read(h, Handle::Child, ReadAmount::All, Form::Bytes)?)
    }
    [plain] fn ProcReadLineBytes(ctx, h: obj) -> obj {
        Ok(ctx.handle_read(h, Handle::Child, ReadAmount::Line, Form::Bytes)?)
    }
    [plain] fn ReadChunk(ctx, chunk: obj, h: obj) -> obj {
        Ok(ctx.handle_read(h, Handle::FileIn, ReadAmount::Chunk(chunk), Form::Bytes)?)
    }
    [plain] fn StdinReadChunk(ctx, chunk: obj, h: obj) -> obj {
        Ok(ctx.handle_read(h, Handle::Stdin, ReadAmount::Chunk(chunk), Form::Bytes)?)
    }
    [plain] fn ProcReadChunk(ctx, chunk: obj, h: obj) -> obj {
        Ok(ctx.handle_read(h, Handle::Child, ReadAmount::Chunk(chunk), Form::Bytes)?)
    }
    [plain] fn Close(ctx, h: obj) -> unit {
        ctx.handle_close(h, Handle::FileIn)?;
        Ok(())
    }
    [plain] fn FileOutCloseRaw(ctx, h: obj) -> unit {
        ctx.handle_close(h, Handle::FileOut)?;
        Ok(())
    }
    [plain] fn StdinClose(ctx, h: obj) -> unit {
        ctx.handle_close(h, Handle::Stdin)?;
        Ok(())
    }
    [plain] fn StdoutClose(ctx, h: obj) -> unit {
        ctx.handle_close(h, Handle::Stdout)?;
        Ok(())
    }
    [plain] fn StderrClose(ctx, h: obj) -> unit {
        ctx.handle_close(h, Handle::Stderr)?;
        Ok(())
    }
    [plain] fn StdinOpen(ctx, _u: unit) -> obj { Ok(ctx.handle_open(Handle::Stdin)?) }
    [plain] fn StdoutOpen(ctx, _u: unit) -> obj { Ok(ctx.handle_open(Handle::Stdout)?) }
    [plain] fn StderrOpen(ctx, _u: unit) -> obj { Ok(ctx.handle_open(Handle::Stderr)?) }
    [plain] fn FileOutWrite(ctx, text: obj, h: obj) -> obj {
        Ok(ctx.handle_write(h, Handle::FileOut, text, Write::Text)?)
    }
    [plain] fn FileOutWriteBytes(ctx, text: obj, h: obj) -> obj {
        Ok(ctx.handle_write(h, Handle::FileOut, text, Write::Bytes)?)
    }
    [plain] fn FileOutWriteLine(ctx, text: obj, h: obj) -> obj {
        Ok(ctx.handle_write(h, Handle::FileOut, text, Write::Line)?)
    }
    [plain] fn StdoutWrite(ctx, text: obj, h: obj) -> obj {
        Ok(ctx.handle_write(h, Handle::Stdout, text, Write::Text)?)
    }
    [plain] fn StdoutWriteBytes(ctx, text: obj, h: obj) -> obj {
        Ok(ctx.handle_write(h, Handle::Stdout, text, Write::Bytes)?)
    }
    [plain] fn StdoutWriteLine(ctx, text: obj, h: obj) -> obj {
        Ok(ctx.handle_write(h, Handle::Stdout, text, Write::Line)?)
    }
    [plain] fn StderrWrite(ctx, text: obj, h: obj) -> obj {
        Ok(ctx.handle_write(h, Handle::Stderr, text, Write::Text)?)
    }
    [plain] fn StderrWriteBytes(ctx, text: obj, h: obj) -> obj {
        Ok(ctx.handle_write(h, Handle::Stderr, text, Write::Bytes)?)
    }
    [plain] fn StderrWriteLine(ctx, text: obj, h: obj) -> obj {
        Ok(ctx.handle_write(h, Handle::Stderr, text, Write::Line)?)
    }
    [plain] fn ProcWrite(ctx, text: obj, h: obj) -> obj {
        Ok(ctx.handle_write(h, Handle::Child, text, Write::Text)?)
    }
    [plain] fn ProcWriteBytes(ctx, text: obj, h: obj) -> obj {
        Ok(ctx.handle_write(h, Handle::Child, text, Write::Bytes)?)
    }
    [plain] fn ProcWriteLine(ctx, text: obj, h: obj) -> obj {
        Ok(ctx.handle_write(h, Handle::Child, text, Write::Line)?)
    }
    [plain] fn StdoutFlush(ctx, h: obj) -> obj { Ok(ctx.handle_flush(h, Handle::Stdout)?) }
    [plain] fn FileOutFlush(ctx, h: obj) -> obj { Ok(ctx.handle_flush(h, Handle::FileOut)?) }
    [plain] fn EnvArgCount(ctx, _u: unit) -> int { Ok(ctx.env_arg_count()) }
    [plain] fn EnvArg(ctx, i: int) -> obj { Ok(ctx.env_arg(i)?) }
    [plain] fn EnvHas(ctx, name: obj) -> enum { Ok(ctx.env_has(name)?) }
    [plain] fn EnvLookup(ctx, name: obj) -> obj { Ok(ctx.env_var(name)?) }
    [plain] fn ProcSpawn(ctx, stages: obj, stdin: int, payload: obj, stdout: int, path: obj) -> obj {
        Ok(ctx.proc_spawn(stages, stdin, payload, stdout, path)?)
    }
    [plain] fn ProcWait(ctx, p: obj) -> int { Ok(ctx.proc_wait(p)?) }
    [plain] fn ProcStageCount(ctx, p: obj) -> int { Ok(ctx.proc_stage_count(p)?) }
    [plain] fn ProcWaitStage(ctx, n: int, p: obj) -> int { Ok(ctx.proc_wait_stage(p, n)?) }
    [plain] fn ProcCloseStdin(ctx, p: obj) -> obj { Ok(ctx.proc_close_stdin(p)?) }
    // いつも誤りを返すので、結果はない。届け先は`failed`が決める (docs/spec/native.mdの「externの失敗」)
    [plain] fn FailIo(ctx, kind: enum, message: obj) -> never {
        let message = ctx.copy_string(message, usize::MAX)?;
        Err(RunFault::Extern(Fault::Raised(Box::new(Raised {
            kind,
            message: message.into_boxed_str(),
        }))))
    }
    // channelの番号の語をそのまま`Cell`の値にする(docs/spec/tasks.mdの「命令」)
    [plain] fn ChanToCell | AsyncJobCell(_, a: int) -> int { Ok(a) }
    // TLSの状態の行。待たないので普通のexternである (docs/spec/internal.mdの「`std.Tls`の行」)
    [plain] fn TlsPushTls(ctx, bytes: obj, conn: obj) -> obj { tls::push_tls(ctx, bytes, conn) }
    [plain] fn TlsWritePlain(ctx, bytes: obj, conn: obj) -> obj {
        tls::write_plain(ctx, bytes, conn)
    }
    [plain] fn TlsPushEof(ctx, conn: obj) -> obj { tls::push_eof(ctx, conn) }
    [plain] fn TlsSendCloseNotify(ctx, conn: obj) -> obj { tls::send_close_notify(ctx, conn) }
    [plain] fn TlsPullTls(ctx, conn: obj) -> obj { tls::pull_tls(ctx, conn) }
    [plain] fn TlsReadPlain(ctx, buf: obj, conn: obj) -> obj { tls::read_plain(ctx, buf, conn) }
    [plain] fn TlsStatus(ctx, conn: obj) -> int { tls::status(ctx, conn) }
    [plain] fn TlsErrorMessage(ctx, conn: obj) -> obj { tls::error_message(ctx, conn) }
    [plain] fn TlsLineReady(ctx, conn: obj) -> int { tls::line_ready(ctx, conn) }
    [plain] fn TlsTakeLine(ctx, conn: obj) -> obj { tls::take_line(ctx, conn) }
    // toolkitに触れる行。待たないので普通のexternである (docs/spec/internal.mdの「`std.Gui`の行」)
    [plain] fn GuiCloseUi(ctx, ui: obj) -> unit {
        gui::arm(ctx, Extern::GuiCloseUi, &[ui])?;
        Ok(())
    }
    [plain] fn GuiBeginWindowRaw(ctx, title: obj, ui: obj) -> int {
        Ok(gui::arm(ctx, Extern::GuiBeginWindowRaw, &[title, ui])?.bits() as i64)
    }
    [plain] fn GuiBeginGridRaw(ctx, cols: obj, rows: obj, ui: obj) -> int {
        Ok(gui::arm(ctx, Extern::GuiBeginGridRaw, &[cols, rows, ui])?.bits() as i64)
    }
    [plain] fn GuiEndRaw(ctx, ui: obj) -> obj { gui::arm(ctx, Extern::GuiEndRaw, &[ui]) }
    [plain] fn GuiNextCellRaw(
        ctx, col_span: int, row_span: int, halign: int, valign: int, ui: obj
    ) -> obj {
        let args = [
            Word::from_bits(col_span as usize),
            Word::from_bits(row_span as usize),
            Word::from_bits(halign as usize),
            Word::from_bits(valign as usize),
            ui,
        ];
        gui::arm(ctx, Extern::GuiNextCellRaw, &args)
    }
    [plain] fn GuiCreateRaw(ctx, kind: int, text: obj, n: int, ui: obj) -> int {
        let args =
            [Word::from_bits(kind as usize), text, Word::from_bits(n as usize), ui];
        Ok(gui::arm(ctx, Extern::GuiCreateRaw, &args)?.bits() as i64)
    }
    [plain] fn GuiAddItemRaw(ctx, id: int, item: obj, ui: obj) -> obj {
        gui::arm(ctx, Extern::GuiAddItemRaw, &[Word::from_bits(id as usize), item, ui])
    }
    [plain] fn GuiSetTextRaw(ctx, id: int, text: obj, ui: obj) -> obj {
        gui::arm(ctx, Extern::GuiSetTextRaw, &[Word::from_bits(id as usize), text, ui])
    }
    [plain] fn GuiSetIntRaw(ctx, id: int, prop: int, value: int, ui: obj) -> obj {
        let args = [
            Word::from_bits(id as usize),
            Word::from_bits(prop as usize),
            Word::from_bits(value as usize),
            ui,
        ];
        gui::arm(ctx, Extern::GuiSetIntRaw, &args)
    }
    [plain] fn GuiCloseWindowRaw(ctx, id: int, ui: obj) -> obj {
        gui::arm(ctx, Extern::GuiCloseWindowRaw, &[Word::from_bits(id as usize), ui])
    }
    [plain] fn GuiOpenWindowsRaw(ctx, ui: obj) -> int {
        Ok(gui::arm(ctx, Extern::GuiOpenWindowsRaw, &[ui])?.bits() as i64)
    }
    [plain] fn GuiFlushRaw(ctx, ui: obj) -> obj { gui::arm(ctx, Extern::GuiFlushRaw, &[ui]) }
    [plain] fn GuiPollRaw(ctx, ui: obj) -> int {
        Ok(gui::arm(ctx, Extern::GuiPollRaw, &[ui])?.bits() as i64)
    }
    [plain] fn GuiEventIntRaw(ctx, ui: obj) -> int {
        Ok(gui::arm(ctx, Extern::GuiEventIntRaw, &[ui])?.bits() as i64)
    }
    [plain] fn GuiEventTextRaw(ctx, ui: obj) -> obj {
        gui::arm(ctx, Extern::GuiEventTextRaw, &[ui])
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::io::{self, Write};
    use std::sync::{Arc, Mutex};

    use eml_extern::{Extern, OpRet, Repr};
    use eml_heap::externs::Fault;
    use eml_heap::{Buffering, Control, Ctx, Fast, HostRef, Limits, StdHost, Stop, Word};
    use eml_sched::error::RunFault;

    use super::body::*;

    #[derive(Clone, Default)]
    struct Capture(Arc<Mutex<Vec<u8>>>);

    impl Write for Capture {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn ctx_on(out: Capture) -> Ctx<Fast> {
        let host = StdHost::new(
            Box::new(out),
            Box::new(io::sink()),
            Default::default(),
            Buffering::Line,
        );
        Ctx::<Fast>::new(
            Arc::new(Control::new(Limits::default())),
            HostRef::new(Arc::new(host)),
        )
    }

    #[test]
    fn println_writes_a_line() {
        let out = Capture::default();
        let mut ctx = ctx_on(out.clone());
        let line = ctx.fresh_string("hello");
        unsafe { Println::<Fast>(&mut ctx, line) }.unwrap();
        assert_eq!(out.0.lock().unwrap().as_slice(), b"hello\n");
    }

    /// 失敗しない行は、確保量の上限を使い切った`Ctx`でも`Ok`を返す。表の行は、どれも変種の名前の本体で呼ぶ。表は、物体を
    /// 返して失敗しないすべての行を持つ。除くのは次の行である。`Par`はexternの命令でなく、`NetPeerAddr`と
    /// `StreamSource`の本体はタスクの行のmoduleにある。`std.Arena`の行は、本体が`rows::region`にあるうえ、この速い
    /// モードの`Ctx`では確かめられない。`HeapGet`と`HeapSwap`は、速いモードではいつも内部の誤りを返し
    /// (docs/spec/object-model.mdの「領域とchunk」)、どの行にも生きている領域が要るためである。`rows::region`の
    /// テストが、検査モードの`Ctx`で同じことを確かめる。
    #[test]
    fn infallible_rows_return_ok_on_an_exhausted_budget() {
        let limits = Limits {
            max_bytes: 0,
            ..Limits::default()
        };
        let host = StdHost::new(
            Box::new(io::sink()),
            Box::new(io::sink()),
            Default::default(),
            Buffering::Line,
        );
        let mut ctx =
            Ctx::<Fast>::new(Arc::new(Control::new(limits)), HostRef::new(Arc::new(host)));
        // SAFETY: 引数は行の種類に合い、物体は生きている。行は消費する引数を受け取り、どの引数も1回しか渡さない
        unsafe {
            assert_eq!(ctx.bytes_make(0, 0), Err(Fault::Stopped(Stop::MemoryLimit)));
            let unit = Word::UNIT.bits() as i64;
            let s = |ctx: &mut Ctx<Fast>, text: &str| ctx.fresh_string(text);
            let b = |ctx: &mut Ctx<Fast>, text: &str| {
                let s = ctx.fresh_string(text);
                ctx.bytes_of_string(s).unwrap()
            };
            let array = |ctx: &mut Ctx<Fast>| {
                let m = ctx.array_empty(true).unwrap();
                ctx.array_freeze(m).unwrap()
            };
            let mut_array = |ctx: &mut Ctx<Fast>| ctx.array_empty(true).unwrap();
            let unboxed = |ctx: &mut Ctx<Fast>| {
                let m = ctx.unboxed_empty(true).unwrap();
                ctx.unboxed_freeze(m).unwrap()
            };
            let mut_unboxed = |ctx: &mut Ctx<Fast>| ctx.unboxed_empty(true).unwrap();
            let (concat_a, concat_b) = (s(&mut ctx, "ab"), s(&mut ctx, "cd"));
            let shown = s(&mut ctx, "a\"b");
            let pushed = s(&mut ctx, "ab");
            let (append_a, append_b) = (b(&mut ctx, "ab"), b(&mut ctx, "cd"));
            let text = s(&mut ctx, "ab");
            let bytes = b(&mut ctx, "ab");
            let frozen = array(&mut ctx);
            let thawed = mut_array(&mut ctx);
            let frozen_unboxed = unboxed(&mut ctx);
            let thawed_unboxed = mut_unboxed(&mut ctx);
            let filled_float = mut_unboxed(&mut ctx);
            let filled_int = mut_unboxed(&mut ctx);
            // 行ごとに、変種の名前の本体を呼ぶ。行と呼ぶ本体が食い違わない
            macro_rules! row {
                ($row:ident($($arg:expr),*)) => {
                    (Extern::$row, $row(&mut ctx, $($arg),*))
                };
            }
            let table: Vec<(Extern, Result<Word, RunFault>)> = vec![
                row!(IntShow(-42)),
                row!(CharShow('x' as i64)),
                row!(CharDisplay('x' as i64)),
                row!(ByteDisplay(200)),
                row!(FloatShow(1.5)),
                row!(StrConcat(concat_a, concat_b)),
                row!(StrShow(shown)),
                row!(StrPush('c' as i64, pushed)),
                row!(BytesEmpty(unit)),
                row!(BytesAppend(append_a, append_b)),
                row!(BytesOfString(text)),
                row!(BytesPush(7, bytes)),
                row!(ArrayThaw(frozen)),
                row!(MutArrayEmpty(unit)),
                row!(MutArrayFreeze(thawed)),
                row!(UnboxedArrayThaw(frozen_unboxed)),
                row!(MutUnboxedArrayEmpty(unit)),
                row!(MutUnboxedArrayFreeze(thawed_unboxed)),
                row!(MutUnboxedArrayFillFloat(filled_float, 0.5)),
                row!(MutUnboxedArrayFillInt(filled_int, 3)),
            ];
            let without_a_row_function = [
                Extern::Par,
                Extern::NetPeerAddr,
                Extern::StreamSource,
                Extern::HeapArenaNew,
                Extern::HeapArenaAfter,
                Extern::HeapGet,
                Extern::HeapSwap,
            ];
            let infallible: HashSet<Extern> = Extern::ALL
                .iter()
                .copied()
                .filter(|row| {
                    let row = row.row();
                    !row.faults && matches!(row.ret, OpRet::Repr(Repr::Obj | Repr::TObj))
                })
                .filter(|row| !without_a_row_function.contains(row))
                .collect();
            let listed: HashSet<Extern> = table.iter().map(|(row, _)| *row).collect();
            assert_eq!(listed.len(), table.len());
            assert_eq!(listed, infallible);
            for (row, result) in &table {
                assert!(result.is_ok(), "{row:?}: {result:?}");
            }
        }
    }

    /// Floatの行とIntの行は、配列の要素の同じビットを読み書きする。どの行もその行の関数で呼ぶ。
    #[test]
    fn unboxed_float_row_functions_keep_their_bits() {
        // 正規のNaNではないので、NaNを正規化する変換があればビットが変わる
        const BITS: u64 = 0x7ff8_0000_dead_beef;
        let nan = f64::from_bits(BITS);
        assert!(nan.is_nan() && BITS != f64::NAN.to_bits());
        let mut ctx = ctx_on(Capture::default());
        // SAFETY: 引数は行の種類に合い、配列は生きている。setの行は配列を消費して返し、getの行は借りる
        unsafe {
            let a = UnboxedArrayMakeInt(&mut ctx, 2, 0).unwrap();
            let a = UnboxedArraySetFloat(&mut ctx, a, 0, nan).unwrap();
            let a = UnboxedArraySetInt(&mut ctx, a, 1, BITS as i64).unwrap();
            for i in 0..2 {
                let x = UnboxedArrayGetFloat(&mut ctx, a, i).unwrap();
                assert_eq!(x.to_bits(), BITS, "element {i}");
                assert_eq!(
                    UnboxedArrayGetInt(&mut ctx, a, i),
                    Ok(BITS as i64),
                    "element {i}"
                );
            }
        }
    }
}
