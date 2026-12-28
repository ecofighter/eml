# Masks as values, and names that hold a hash

Design of units 6 to 10. Work, commands and order: `units.md`. Test changes: `tests.md`. Rows and effect sets: `rows.md`. Line numbers are those of commit 2ef9f1251. "Ir" is executed instructions; "M" is a million.

## 1. What changes

- **One table of masks per program**, in the text of both IRs: `mask #0 = [E0, E1@1*2]`, between `effect` and `chandle`. It is checked once per program in every build (unit 6).
- **At run time** a mask's slot is one word: the address of the image's own row, written and read as a pointer (unit 7).
- **In the IRs a mask is an ordinary value** (unit 8): Repr `mask` (one raw word, not counted), atom `Atom::Mask(MaskRef)`, and one helper function `mask$(m, κ, v)`. No function name contains a mask. `prim evv_mask(mask #0, w.1)` has no immediate; `Immediates` goes.
- **CLIF text** shows a data name longer than 128 bytes as `#<128-bit hash>:<head>`, for display only (unit 9).
- **Function names that stand for a key** use the first 128 bits of SHA-256 (unit 10).

Why: today every use of an n-item mask writes its items, in the text and in the name of a helper. For n uses under a row of n labels the LIR text grows with n²: 2.0 / 6.5 / 22.5 / 89.0 MB at 256 / 512 / 1,024 / 2,048, and 0.94 / 1.90 / 3.85 / 7.72 MB after unit 8.

## 2. Types and signatures

```rust
// eml_extern
pub enum Repr { /* .. */ Evv, Mask, Token, /* .. */ }   // unit 8; name() "mask", is_rc() false, is_context() true

// eml_lir
impl Masks { pub fn len(&self) -> usize; pub fn is_empty(&self) -> bool; }                   // unit 6
pub fn check::masks(effects: &[EffectInfo], masks: &Masks) -> Result<(), VerifyError>;       // unit 6
pub enum Atom { /* .. */ Fn(FnIdx), Mask(MaskRef) }      // unit 8; fits only Repr::Mask
pub enum Prim { /* .. */ EvvMask, /* .. */ }             // unit 8: no payload; units 6 and 7 keep EvvMask(MaskRef)
//   params [Mask, Evv], borrowed [false, true], ret Evv, marks [Unr, Unr] -> Unr
impl Prim { pub fn root(&self) -> Option<u32>; }         // unit 8; replaces Immediates / immediates()
pub const EP_MASK: &str = "mask$";                       // unit 8; replaces EP_MASK_PREFIX
pub fn syntax::prim_text(prim: &Prim) -> String;         // unit 8; the name, and `[root]` where there is one
impl Context<'_> { pub fn known_mask(&self, mask: MaskRef) -> Result<(), String>; }          // unit 8
//   context_captures: exempt Repr::Rev and Repr::Mask

// eml_core_ir::evidence, unit 8
struct Helpers { /* .. */ mask: Option<FnIdx> }
impl Helpers { pub(crate) fn mask(&mut self, program: &mut Program) -> FnIdx; }
pub(super) fn helpers::mask(this: FnIdx, root: SourceId) -> CoreFn;   // (m: mask, k: tobj poly, v: tobj poly)

// eml_heap, unit 7: a fixed layout, with the fields in this order (another order costs instructions on long masks)
#[repr(C)] pub struct MaskItem { pub keep: u32, pub skip: u32, pub effect: u16 }

// eml_runtime, unit 7
pub use eml_heap::MaskItem as MaskRow;                   // image.rs; replaces the struct; `mask_bytes` goes
shim[Service] fn evv_mask(ctx, mask: mask, w: evv) -> evv;   // `mask` is *const Slice<MaskRow>
//   entries.rs: the shim token `mask` is Kind::I64 and *const Word

// eml_native::lower::names
pub fn mask(items: &[(&str, u32, u32)]) -> String;       // unit 7, section 5
const SHOWN: usize = 128;                                // unit 9, section 6
pub fn shown_data_name(&self, id: DataId) -> &str;       // on Symbols; unit 9

// eml_types / eml_core_ir, unit 6: one shared table per body
BodyTypes::mask_table: Arc<[Vec<MaskItem>]>              // filled with `.into()` in check/mod.rs
fn translate::masks(builder: &mut ProgramBuilder, types: &BodyTypes) -> Rc<[MaskRef]>;
//   the instance loop keeps body_masks: FxHashMap<FunctionId, Rc<[MaskRef]>> and clones the entry
```

- `Datum::bytes()` takes no program: 8 for every loaded datum, the `keep` bytes rounded up for the others (unit 7).
- `unwind::placeholder(Repr::Mask)` is `unreachable!` (unit 8).
- `Atom::Mask` lowers to one load from the slot of its content key (unit 8). In unit 7 `Prim::EvvMask(mask)` lowers to the same load.

The one helper, as Core IR after evidence passing:

```
yields fn mask$(m.0: mask, k.1: tobj poly, v.2: tobj poly) -> tobj poly {
  let w.3: evv = prim evv_get()
  let w.4: evv = prim evv_mask(m.0, w.3)
  let u.5: unit = prim evv_set(w.4)
  let r.6: tobj poly = yields apply k.1(v.2)
  let y.7: int = prim yielding()
  switch y.7 { 0 -> b2, _ -> b1 }
b1:
  let u.8: unit = drop r.6
  let k.9: tobj poly = prim yield_cont_take()
  let k.10: tobj poly = closure mask$(m.0, k.9)
  let u.11: unit = prim yield_cont_set(k.10)
  let d.12: obj poly = prim dummy()
  return d.12
b2:
  let u.13: unit = prim evv_set(w.3)
  return r.6
}
```

## 3. Text

```
effect E0 { .. }
mask #0 = [E0, E1@1*2]
entry entry$main
  let w.2: evv = prim evv_mask[#0](w.1)             // units 6 and 7
  let w.2: evv = prim evv_mask(mask #0, w.1)        // from unit 8; LIR, and Core IR after EP
  let k.8: tobj poly = closure mask$(mask #0, k.7)  // from unit 8
  let t.1: int = mask #0 yields apply c.0(2)        // Core IR before EP
```

- Declaration (unit 6): `"mask" "#" nat "=" "[" item ("," item)* "]"`, between `effect` and `chandle`. Functions lose their `mask` lines. `atom` gains `"mask" "#" nat` (unit 8).
- **Writer** (normal form): masks numbered by first appearance in the written text, unused masks not written, items in effect-number order.
- **Reader**: numbers run 0, 1, 2, ..; no list is repeated, so the written number is the `MaskRef`. An unused entry and any order of the table are accepted.
- Reader messages: ``expected `#0`, found `#1` ``, `an empty mask`, ``mask `#1` repeats `#0` ``, ``unknown mask `#2` ``, ``expected a mask `#N`, found `A` ``, ``` `E*0` skips no handler ```.
- `check::masks` messages, each followed by `` in `mask #N` ``: ``the mask `[F, E]` is not in ascending effect order``, ``the mask `[#7]` names effect 7, which is not in the effect table``, ``the mask `[..]` masks no effect``, ``the mask `[..]` has an item that skips no handler``. It is called in both `verify_at` functions and checks every entry, used or not.
- `LIR_VERSION` stays 2; the samples change `DIGEST`. Adding a mask in one function can renumber `mask #N` in the dump of others.

## 4. Run-time form (unit 7)

- The slot is written as a pointer, never as an integer, so its provenance survives:

```rust
// constants::write_raw
match row.kind {
    DATUM_MASK => row.slot.cast::<*const Slice<MaskRow>>().write(&raw const row.items),
    _ => row.slot.write(row.bits),
}
// run::fill_data, DATUM_C: the same treatment
row.slot.cast::<*const CRow>().write(address)
```

- The `# Safety` sections of `run::run`, `fill_data`, `Session::attach`, `constants::write_raw` and `evv_mask` say: every slot is one word, and a `DATUM_MASK` *row itself* and its `items` stay at their address, unchanged, for as long as code of the load can run.
- The `assert!` on empty items in `lower/effects.rs` goes; `check::masks` refuses an empty mask in every build.
- `abi::ID` changes. The `layout MaskItem=` and `encode mask_bytes` lines go; the fields of `MaskRow` are listed like those of the other rows.

## 5. Data key of a mask (unit 7)

`m:` + `<byte length>:<name>@<keep>*<skip>` per item, joined by `,`, the items sorted by (effect name, keep, skip). `keep` and `skip` are always written. The length in front ends the name, so the key is injective whatever characters a name holds. With today's key, effects named `A, B` or `A@1` make two masks collide.

## 6. Shown data names (unit 9)

A data name longer than `SHOWN` = 128 bytes is written in CLIF text as `#<32 hex>:<head>`: the hash is the `fnv1a128` that `names.rs` has already, over the whole name; the head is the first `SHOWN / 2` = 64 bytes, cut down to a character boundary. Every data name begins with a letter, so no whole name equals a shown one. The hash need not be cryptographic: the only reader is the CLIF text, and no code or datum is found by it.

## 7. Name hash (unit 10)

New file `crates/eml_core_ir/src/name_hash.rs` replaces `fnv.rs`. Own code: no dependency, licence or crate-graph change.

```rust
pub(crate) enum Domain { Type = 0, Args = 1, Copy = 2, Effects = 3 }   // `as u8` is the first byte of every key
pub(crate) struct Key(Vec<u8>);
impl Key {
    pub(crate) fn new(domain: Domain) -> Key;
    pub(crate) fn number(&mut self, value: u64);         // 8 bytes, little endian
    pub(crate) fn text(&mut self, text: &str);           // number(byte length), then the bytes
    pub(crate) fn hash(&mut self, hash: u128);           // 16 bytes, big endian
    pub(crate) fn finish(self) -> u128;                  // the first four state words of SHA-256 (FIPS 180-4), big endian
}
```

The discriminants are written out, because a reordering would change every hashed name.

| Key | Bytes after the domain byte |
|---|---|
| `Args` | number of arguments, then the hash of each |
| `Type`, constructor | number 0, text(name), children(args), number of rows, each row |
| `Type`, tuple | number 1, children |
| `Type`, function | number 2, hash(param), lin, row, hash(ret) |
| `Type`, rigid / operation variable / flexible / error | number 3, text / number 4, text, lin / number 5, lin / number 6 |
| row, inside a `Type` key | hash of its `Effects` key; children(all label arguments in canonical order); tail: 0, or 1 and text, or 2 (flexible), or 3 (error) |
| `Effects`, one effect set | number of distinct effects; per effect in canonical order text(name), number(count) |
| `Copy` | text(full name before shortening) |

- children = count, then one hash each. lin = number 0 (`Unr`), 1 (`Lin`), 2 (`Poly`), or 3 and the index (`Var`). Names are those of `NameTable`.
- Every key can be read back in one way only, so equal hashes mean equal keys up to a SHA-256 collision. The arity of an effect is not in the key; it follows from the name (G-S2-11).
- `NameTable.hashes` becomes `RefCell<FxHashMap<TypeId, u128>>`. New: `NameTable.sets: RefCell<FxHashMap<EffectSet, u128>>`, which remembers the hash of a set under the set itself, never under a number:

```rust
fn set_hash(&self, effects: &EffectSet) -> u128 {
    if let Some(&hash) = self.sets.borrow().get(effects) {
        return hash;
    }
    let mut state = Key::new(Domain::Effects);
    state.number(effects.iter().len() as u64);
    for (effect, count) in effects.counts() {
        state.text(&self.effects[&effect]);
        state.number(u64::from(count));
    }
    let hash = state.finish();
    self.sets.borrow_mut().insert(effects.clone(), hash);
    hash
}
```

**Every place that builds a function name from a hash**

| Place | Name |
|---|---|
| `translate/instances.rs:993`, from `args_hash` | `<item>@#<32 hex><suffix>` |
| `optimize/specialize.rs` `limited` | `<base>@#<32 hex>` |

`limited` is called by `copy_name` (`specialize.rs:295`, also from `fuse/copies.rs:524`), `handlers/passing.rs:308` and `handlers/mod.rs:1097, 1123, 1132, 1150`. Not in scope, because no function is found by them: native symbols, `shown_data_name`, `abi::ID`, `DIGEST`.

`NAME_LIMIT` of `optimize` goes from 64 to 80: the hash inside a copy's base name is 16 digits longer, so this keeps the same copies readable in dumps. The limit of `translate` stays 64; it does not count the hash. Update the comments at `specialize.rs:258, 299`.

**Test vectors** of `the_hash_is_sha_256` (hexadecimal of all eight words):

| Input | SHA-256 |
|---|---|
| empty | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `abc` | `ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad` |
| `abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq` | `248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1` |
| 55 times `a` | `9f4390f8d30c2dd92ec9f095b65e2b9ae9b0a925a5258e241c9f1e910f734318` |
| 56 times `a` | `b35439a4ac6f0948b6d6f9e3c6af0f5f590ce20f1bde7090ef7970686ec6738a` |
| 64 times `a` | `ffe054fe7ae0cb6dc65c3af9b61d5209f439851db43d0ba5997337df154668eb` |
| 1,000 times `a` | `41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3` |

**Known limit.** The hash is taken once per distinct set. n uses that each have their own set of n effects hash n² effect names. At 256 / 512 / 1,024 the translation costs 141 / 485 / 1,752 M Ir (56 / 140 / 403 M today); check and translation together 242 / 665 / 2,093 M (358 / 1,130 / 4,030 M today). A fix would need a second canonical tree ordered by a hash of each effect's name. The program: effects `E{k}` with `op{k} : Unit -> Unit` and `H{k}` with `h{k} : Unit -> Unit` for k < n; `w : Unit -> <E0, .., E{n-1}> Unit` with `w () = ()`; `keep : a -> Unit` with `keep x = ()`; `f : Unit -> <E0, .., E{n-1}, H0, .., H{n-1}> Unit`, whose body is for each k `keep (fn () ->` with the lines `w ()` and `h{k} ()`; and `main` passes `f` to a function that ignores it.

## 8. Why it is sound

- `mask` is compatible only with `mask`; no primitive, call, field or leaf gives one; no uniform position takes one. So a `mask` variable is a function or block parameter, and its value traces back to an `Atom::Mask` whose number the table bounds.
- The word has the lifetime obligation of the code pointer in the same closure: both point into the machine's module.
- `mask #N` never reaches a name or native code. `Atom::Mask` loads from the slot of a content key, so renumbering between REPL inputs changes no code.
- A function that has a name already is not lowered again in release, so a name must fix its key. A constructed collision of the 64-bit hash of today would run code of other Reprs.
- In a session, inputs that are not kept can reuse the name of a `var` effect. The declarations that share it agree in kind and in having no type arguments, so an instance named with it has the same code.

## 9. Criteria

| ID | Rule | Why | Check |
|---|---|---|---|
| G-S2-1 | No function, helper or symbol name MUST contain a mask's items, a hash of them or its table number. | "Same name, same code" must not depend on a mask or on a per-program number. | the grep of unit 8; `every_mask_shares_one_helper` |
| G-S2-2 | `mask` MUST be compatible only with `mask`. A `mask` variable MUST be a function parameter or a block parameter. No statement binds one; no result, field, leaf, operation, extern row, clause parameter, run-time entered function or uniform position has that Repr. Applies to both verifiers, `Repr::compatible`, `is_uniform`, `no_context_reprs`, `binding`. | `evv_mask` dereferences the word without a check in every mode. | `a_mask_comes_only_from_its_constant`, `a_mask_is_in_no_declaration_and_every_table_entry_is_checked`, `a_clause_parameter_is_not_a_mask`, `an_entered_function_takes_no_mask` |
| G-S2-3 | `Atom::Mask` MUST be the only origin of a `mask` word, and its number MUST be in the table. | The same. | the same tests; `an_evv_mask_names_a_known_mask` |
| G-S2-4 | The data key of a mask MUST be an injective function of its items as (effect name, `keep`, `skip`). | Two masks on one slot is a wrong mask. | `masks_under_awkward_effect_names_have_their_own_data`; the two effect-order tests |
| G-S2-5 | The table MUST be checked in every build, once per program, and every entry MUST be valid whether used or not. A pass MUST NOT intern a list that is empty, unordered or has `skip` 0. | The check at each use is gone. | verifier tests per fault, on unused entries |
| G-S2-6 | The reader MUST make the written number equal `MaskRef`: consecutive numbers, no repeated list. | A use names its mask by number. | the reader tests of unit 6 |
| G-S2-7 | A mask's slot MUST hold the address of a row that lives, unmoved and unchanged, as long as the code that reads the slot. It MUST be written as a pointer, before any code of the load runs and never after. Item rows MUST NOT be copied. Applies to `write_raw`, `fill_data`, `Session::attach`, `eml_native::image`. | The word is a raw pointer with the code's lifetime, and its provenance must survive. | `raw_rows_are_written_in_place` under both Miri settings; the transcript `masked_calls_across_inputs`; review of the contracts of section 4 |
| G-S2-8 | Among context Reprs only `rev` and `mask` MAY be captured, and only `mask` MAY be live at a yield point. | The others belong to a running extent. | `a_captured_mask_survives_partial_application`; `no_context_variable_is_live_at_a_yield_point` |
| G-S2-9 | `placeholder` MUST NOT produce a `mask`. | It would be a forged pointer. | the arm is `unreachable!` |
| G-S2-10 | A shown data name MUST NOT be used to look anything up and MUST NOT equal a whole data name. Two shown names are equal only when two names with one head have the same 128-bit hash; only the comparison of appended code in the checking mode reads them. | It is hashed. The CLIF text it stands in is hashed too, to compare appended code, so an ambiguous name would weaken that comparison. | only `symbol_name` calls `shown_data_name`; `a_long_data_name_is_shown_as_its_hash_and_head`; no data name begins with `#` |
| G-S2-11 | A hash that stands for a key in a function name MUST be collision resistant (at least 128 bits of a cryptographic hash), and the hashed bytes MUST determine the key. The hash of an effect set MUST depend only on the names and counts of its own effects: not on ranks, node numbers, the shape of the tree or other declarations. Every name in a hashed key MUST name one declaration among everything a session appends, or declarations that agree in kind and number of type arguments (the `var` effects of inputs that are not kept). | An existing name is not lowered again in release. | `the_hash_is_sha_256`; `a_row_hash_depends_only_on_its_own_labels`, with its rows that have arguments; `a_set_of_another_check_has_the_same_hash`; review against the table of section 7 |

## 10. Docs text

English content; translate it into Japanese.

**Unit 6**

- lir.md 400, 413, 422, 489: the `mask` line is a declaration of the program, not a line of a function; its place, numbering and what the reader refuses, as section 3 says. 452: the number in `prim evv_mask[#0]` is one of the program's masks. 1087: the table is checked once, every entry, with the messages of section 3.
- core-ir.md 644, 646: the same for the text of Core IR. 369: a mask enters the table once per body, also when the body has several instances.

**Unit 7**

- native.md 40: the token `mask` is "the address of a mask's row (`*const Word`, `I64`)", listed beside `ptr`, apart from the names of Reprs; `ptr` loses "the items of `evv_mask`". 166: `slot` and `items` of a `DATUM_MASK` row. 184: the line on the size of `MaskItem` goes; `MaskRow`'s fields are listed. 186: `mask_bytes` goes. 863, 867: the entry takes the address of the row's `items` and no count. 874: the key of section 5; the slot is read by one load. 876: the lowering's own check of the empty list goes; the verifier's table check remains. 1026: every such datum has 8 bytes; the key of section 5. 1027: a mask's slot is read by one load, like every other datum; the sentence that only its address is used goes. 1028: the items are not copied into the slot; the slot holds the address of the row's `items`, and the items are in the row in ascending order of the machine's effect numbers.
- native.md 「データ」, lifetime rule: "A mask's row lives in the same module as the code that reads its slot, and as long as that code. The slot holds the address of `DatumRow.items`."
- object-model.md 1098: `MaskItem` is `#[repr(C)]` with `keep`, `skip`, `effect`, and a row of the image is read in place.

**Unit 8**

- lir.md 「値の表現」 139 to 147 define the class once: "A context Repr is produced and consumed only by primitives, never sits in a value, and never crosses a result, an operation, an extern or a uniform position. `ev`, `cev`, `rev`, `evv` are counted run-time objects. `mask` is a load-time constant, not counted and bound to no running extent, so it may be captured and may be live at a yield point." The RC sentence of 139 excepts `mask`, and the table of 143 to 147 gets a row for it.
- lir.md 271 (`mask$` takes a `mask` first; the other helpers take only `tobj`), 413 and the `atom` rule, 452, 489 (`mask$[…]` goes), 541, 546, 563 (operands `mask`, `evv`), 588 (marks `unr`, `unr`), 1086, 1087, 「追記」.
- core-ir.md 147, 166, 630, 644, 1004, 1006, 1012 (the invariant excepts `mask`), 1018, 1209 to 1229.
- native.md 40: `mask` moves into the list of context Reprs. 863: `evv_mask` has no immediate any more.
- docs/implementation/testing.md 676: the example `` `prim evv_mask[#0](w.1)` `` becomes `` `unpack v L #t[k](f)` ``, which also holds `](`. The rule itself stays. 「深さのコーパス」, new sentence: "`depth::the_text_of_masked_calls_grows_with_the_program` guards the size of a text, not the stack: it writes Core IR and LIR of `wide_row_live` at three doubled sizes and requires the ratio of the increments in bytes to be below 2.2. It is here because it uses the generators of the corpus."
- docs/implementation/architecture.md 457: `` `mask$[…]` `` becomes `` `mask$` ``.
- docs/implementation/status.md 100: what is left of it goes.

**Unit 9**: native.md 1031 and the text on the hash that compares appended code: the shown form of section 6 and what it is for.

**Unit 10**

| Line | Change |
|---|---|
| core-ir.md 360 | the hash has 128 bits in 32 hexadecimal digits; the example gets 32 digits. The limit of 64 characters stays. After the sentence on the nodes of the type's DAG: "The set of effects of a row is hashed once per set, from the names of its effects in canonical order and how often each occurs. The hash of a row is made from that hash, the hashes of the type arguments of its labels and its tail. The arguments of a row's labels are hashed as one list in canonical order. Which label an argument belongs to follows from the names in the set's hash, because a name fixes its effect's number of type arguments." Replace the sentences from "入力をまたいだハッシュの衝突は" to the end: "The hash is the first 128 bits of SHA-256 over bytes that determine the type arguments, so a name fixes its type arguments up to a collision of that hash, in every build." |
| core-ir.md 463 | the example `ident@#3fa91c0d5e2b7a10<e>` gets 32 digits |
| core-ir.md 721 | 64字 becomes 80字; the 64-bit hash becomes a 128-bit hash, the same function as for instances; `<16 hex>` becomes `<32 hex>` |
| core-ir.md 800, 801 | 64字 becomes 80字; every `<16 hex>` becomes `<32 hex>` |
| core-ir.md 823, 857, 922 | 64字 becomes 80字 |
| lir.md 「追記」 | "A name that holds a hash fixes its key up to a collision of a 128-bit cryptographic hash." |
| docs/implementation/status.md | beside the sentence of `rows.md` section 7: "The name of an instance hashes each different set of effects once. A program with n uses that each have their own set of n effects therefore hashes n² effect names, and its translation grows with the square: at 1,024 the translation costs 1.8 G instructions, and the check before it 0.3 G." |

## 11. Rejected alternatives

- One helper per site, `f$mN(κ, v)`: 2n functions that differ by one constant.
- `let m: mask = prim mask[#N]()` instead of the atom: immediates stay, and one statement more per use.
- A mask through a string, function or `int` constant: needs a validity check at run time, or lets any word be read as an address.
- A helper per mask: spelled names are quadratic, hashed names can run the wrong mask in the REPL, numbered names are not stable across inputs.
- Mask lines per function, or items at each use: items × functions, items × uses.
- A mask as a heap object: a new object kind in the verified heap for a value that is never freed.
- An integer id into a run-time table: shared state and a lookup per call.
- One wrapper per item, or a marker node in `evv`: more closures at run time; slower lookup and a changed proof model.
- A slot with a header, `{len, items..}`: keeps a sized datum and a copy at load.
- The crate `sha2`: several new crates and notices, and the port to eml needs its own code anyway.
- FNV-1a with 128 bits for names: not collision resistant. Exact names: they grow with the type.
- A Merkle hash over the effect trie: its shape comes from ranks, so other declarations would change names. A sum of per-label hashes: not collision resistant at 128 bits.
