"""plants.py TREE TARGET EML all|arena DIR... [-- NAME...]: TARGET is a target directory used for this TREE only. plants each fault in a copy of TREE's `crates/`, builds `eml` and compares
`check` with EML over the .em files of the DIRs (`arena`: only those that name `Arena`). Run it in the nix shell. The edits are
written against the prototype; adapt the quoted lines when the implementation differs. Exits 1 when a fault does not apply, when a
program that EML refuses is accepted (for the faults in NOTICED: when a named program or test does not notice), or when nothing notices a fault. A name that starts with D is built with debug assertions."""
import collections, glob, os, shutil, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
args = sys.argv[1:]; names = []
if '--' in args: i = args.index('--'); args, names = args[:i], args[i + 1:]
tree, target, eml, which, *dirs = args
T = 'eml_types/src/'
SETTLED = "        if self.settled_within(a, b) && (!both || self.settled_within(b, a)) {"
PLANTS = {
 'P1 permission relation of a call dropped': (T+'table/permit.rs', SETTLED, "        if !both || self.settled_within(a, b) && self.settled_within(b, a) {"),
 'P1b permission relation of an equality dropped': (T+'table/permit.rs', SETTLED, "        if both || self.settled_within(a, b) {"),
 'P2 decided region not carried': (T+'table/permit.rs', "|_, region| self.is_decided(region));\n            self.flow", "|_, _| false);\n            self.flow"),
 'P3 no scope test for late permissions': (T+'table/permit.rs', "        if new.args().is_empty() {\n            return new;\n        }\n        let info", "        if !new.effects().is_empty() {\n            return new;\n        }\n        let info"),
 'P3b escapes never recorded': (T+'table/level.rs', "        if !walked.escapes {", "        if walked.escapes || !walked.escapes {"),
 'P4 permission not kept in the least set': (T+'table/permit.rs', "            self.row_vars[var.0 as usize].permits = self.concat(&new, &held);\n", ""),
 'P4b permission stops after one step': (T+'table/permit.rs', "            work.extend(flows.iter().map(|&next| (next, new.clone())));", "            let _ = flows;"),
 'P5 inclusion never revisited': (T+'table/flow.rs', "        for at in waiting {\n            self.enqueue(at);\n        }", "        drop(waiting);"),
 'P6 label arguments of a call not unified': (T+'table/flow.rs', "self.unify_label_args(pairs)?;", "drop(pairs);"),
 'P7 refusals of regions dropped': (T+'table/permit.rs', "        for (edge, labels) in refused {", "        for (edge, labels) in refused.into_iter().skip(1 << 30) {"),
 'P8 region variable not remembered': (T+'shape.rs', "            table.wait_region(tys[index]);\n", "            let _ = index;\n"),
 'P9 tail of the current row left open': (T+'table/flow.rs', "            self.close_end(ambient, Provenance::Given, keep);\n", "            let _ = ambient;\n"),
 'E1 undecided region becomes Error silently': (T+'table/regions.rs', "let empty = self.empty_region();", "let empty = self.error;"),
 'E2 unresolved type name without a diagnostic': ('eml_hir/src/lower/mod.rs', "    result: Resolved<T>,\n) -> Option<Diagnostic> {", "    result: Resolved<T>,\n) -> Option<Diagnostic> {\n    if matches!(kind, NameKind::Type) { return None; }"),
 'H1 opening pattern gives a variable': (T+'check/body.rs', "            let (ty, rigid) = table.fresh_region_rigid(&format!(\"{name}{opened}\"), linearity);\n            tokens.push(Token::Rigid(rigid));\n            ty\n", "            let _ = (name, &mut tokens);\n            table.fresh_var_with(linearity)\n"),
 'H1b the same, remembered as a region': (T+'check/body.rs', "            let (ty, rigid) = table.fresh_region_rigid(&format!(\"{name}{opened}\"), linearity);\n            tokens.push(Token::Rigid(rigid));\n            ty\n", "            let _ = (name, &mut tokens);\n            let ty = table.fresh_var_with(linearity);\n            table.wait_region(ty);\n            ty\n"),
 'H1c only the first hidden region is a constant': (T+'check/body.rs', "            let (ty, rigid) = table.fresh_region_rigid(&format!(\"{name}{opened}\"), linearity);\n", "            if !tokens.is_empty() {\n                return table.fresh_var_with(linearity);\n            }\n            let (ty, rigid) = table.fresh_region_rigid(&format!(\"{name}{opened}\"), linearity);\n"),
 'H1d the constant in the type is not the watched one': (T+'check/body.rs', "            tokens.push(Token::Rigid(rigid));\n            ty\n", "            tokens.push(Token::Rigid(rigid));\n            let _ = ty;\n            table.fresh_region_rigid(name, linearity).0\n"),
 'H1e two hidden regions share one constant': (T+'check/body.rs', '        let mut tokens = Vec::new();\n        let opened = &mut self.opened;\n        let mut instantiated = shape.instantiate_hiding(self.table, |table, name, linearity| {\n            *opened += 1;\n            let (ty, rigid) = table.fresh_region_rigid(&format!("{name}{opened}"), linearity);\n            tokens.push(Token::Rigid(rigid));\n            ty\n        });\n', '        let mut tokens = Vec::new();\n        let mut first = None;\n        let opened = &mut self.opened;\n        let mut instantiated = shape.instantiate_hiding(self.table, |table, name, linearity| {\n            *opened += 1;\n            let (ty, rigid) = table.fresh_region_rigid(&format!("{name}{opened}"), linearity);\n            let (ty, rigid) = *first.get_or_insert((ty, rigid));\n            tokens.push(Token::Rigid(rigid));\n            ty\n        });\n'),
 'H2 a row variable takes labels without the bound on multiplicity': (T+'table/row.rs', "        if !row.effects().is_empty() {\n            self.require_mult(\n                Bound::Const(row.effects().multiplicity()),\n                Bound::Var(sigma),\n            );\n        }\n", ""),
 'H3 `ref` takes a linear value': ('eml_extern/src/lib.rs', 'kinded("std.Arena.ref", &[Int, TObj], &[Unr, Unr], Int, Unr, Purity::Stateful)', 'kinded("std.Arena.ref", &[Int, TObj], &[Unr, Lin], Int, Unr, Purity::Stateful)'),
 'H4 the scheme of `ref` does not bind its content to Unr': (T+'check/mod.rs', "            for var in param_type_vars(signature, arity, held, &inert) {\n", "            for var in param_type_vars(signature, arity, held, &inert) {\n                if matches!(function.kind, FunctionKind::Extern(Some(eml_extern::Extern::HeapNew))) { break; }\n"),
 'H5 an address type does not bind its content to Unr': (T+'check/mod.rs', "                        if !ty.row().kind_follows_params && ty.row().address.is_none())", "                        if !ty.row().kind_follows_params)"),
 'C1 deferred labels never carried': (T+'table/flow.rs', "        for at in bound {\n            self.enqueue(at);\n        }", "        drop(bound);"),
 'C2 a label deferred again after the body': (T+'table/flow.rs', "        if self.inclusions.ranks.is_none()\n            && bound", "        if bound"),
 'C3 the body of a clause not related to the result': (T+'check/handle.rs', "        self.check_expr(clause.closure.body, result, Origin::HandlerClause);\n        self.typing", "        self.infer_expr(clause.closure.body);\n        self.typing"),
 'D1 `fit` not listed': (T+'check/inclusion.rs', "        self.uses.push(Use::Fit(found, expected));\n", ""),
 'D2 `include_use` not listed': (T+'check/var.rs', "self.uses.push(", "drop("),
}
# The guards in release do not look at Kinds: here a program may be accepted, but the named programs and tests must notice.
KINDS = ['-p', 'eml_types', '--test', 'integration', '--', 'arena_externs_have_the_written_kinds']
# No guard sees these: C1 and C2 make the solver refuse more (with C1 a release `eml check` refuses chain40, local_functions and
# regionThroughALongChain, which need the carried label, with E2002, and accepts no wrong program), and C3 makes the reading ask the table nothing.
TABLE = ['-p', 'eml_types', '--lib', '--', 'a_row_decides_no_region_in_every_order']
NOTICED = {'C1': ([], TABLE), 'C2': ([], TABLE), 'C3': (['handlerClauseOfAnotherType.em'], None), 'H2': (['arenaMultiDirect.em', 'arenaMultiRowVar.em', 'arenaMultiPartial.em'], None), 'H3': ([], ['-p', 'eml_core_ir', '--test', 'integration', '--', 'externs::']),
           'H4': (['heap_unr_new.em'], KINDS), 'H5': ([], KINDS)}
files = sorted({f for d in dirs for f in ([d] if d.endswith('.em') else glob.glob(d + '/**/*.em', recursive=True))})
if which == 'arena': files = [f for f in files if 'Arena' in open(f).read()]
def check(b, f):
    p = subprocess.run(['timeout', '20', 'prlimit', '--as=8000000000', '--', b, 'check', '--manifest', 'none', f], capture_output=True, text=True, errors='replace', stdin=subprocess.DEVNULL)
    return p.returncode, p.stdout + p.stderr
print(len(files), 'files', flush=True)
pool = ThreadPoolExecutor(4); base = list(pool.map(lambda f: check(eml, f), files)); bad = False
with tempfile.TemporaryDirectory() as tmp:
    copy = tmp + '/tree'
    shutil.copytree(tree, copy, ignore=shutil.ignore_patterns('target', '.git'))
    for name, (f, a, b) in PLANTS.items():
        if names and name.split()[0] not in names: continue
        path = f'{copy}/crates/{f}'; saved = open(path).read()
        if saved.count(a) != 1: print('##', name, 'DOES NOT APPLY', saved.count(a), flush=True); bad = True; continue
        open(path, 'w').write(saved.replace(a, b))
        profile = 'fuzz' if name[0] == 'D' else 'release'
        built = subprocess.run(['cargo', 'build', '--profile', profile, '-p', 'eml_cli', '-j', '4', '--manifest-path', copy + '/Cargo.toml'], env={**os.environ, 'CARGO_TARGET_DIR': target}, capture_output=True, text=True)
        test = NOTICED.get(name.split()[0], ([], None))[1]
        ran = test and not built.returncode and subprocess.run(['cargo', 'test', '-j', '4', '--manifest-path', copy + '/Cargo.toml', *test], env={**os.environ, 'CARGO_TARGET_DIR': target}, capture_output=True, text=True)
        open(path, 'w').write(saved)
        if built.returncode: print('##', name, 'BUILD FAILED', built.stderr[-900:], flush=True); bad = True; continue
        found = collections.defaultdict(list)
        for file, x, y in zip(files, base, pool.map(lambda f: check(f'{target}/{profile}/eml', f), files)):
            k = 'small check' if 'is not verified' in y[1] else 'silent error' if 'only beside a diagnostic' in y[1] else 'count' if 'lists every use' in y[1] else 'other panic' if 'panicked' in y[1] else 'ACCEPTED' if x[0] and not y[0] else 'refused, EML accepts' if y[0] and not x[0] else 'other text' if x[1] != y[1] else 'same'
            found[k].append(os.path.basename(file))
        print('##', name, {k: len(v) for k, v in found.items()}, {k: v[:5] for k, v in found.items() if k not in ('same', 'other text')}, flush=True)
        if name.split()[0] in NOTICED:
            need, _ = NOTICED[name.split()[0]]
            failed = [l for l in ran.stdout.splitlines() if 'FAILED' in l] if ran else []
            print('   named programs', all(n in found['ACCEPTED'] for n in need), 'tests', failed, flush=True)
            bad |= test == TABLE and bool(found['ACCEPTED']) or not all(n in found['ACCEPTED'] for n in need) or bool(test) and not any('FAILED' in l and 'result' not in l for l in failed)
        else:
            bad |= 'ACCEPTED' in found or set(found) == {'same'}
sys.exit(bad)
