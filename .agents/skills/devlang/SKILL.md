---
name: devlang
description: Write, run, check, format and debug DevLang (.dev) programs, and modify the DevLang implementation itself (devc compiler, devrun runtime, d CLI, syntax crate, native stdlib). Use whenever the user mentions DevLang / Dev Lang, a .dev file, the d/devc/devrun commands, std/* runtime modules, package.don, or d pkg/fmt/lsp/debug — or asks in any language, including Thai ("เขียน/รัน/แก้/ตรวจโปรแกรม Dev"), to write, fix, explain or run DevLang code. Not for other languages or Dev OS package management.
---

# DevLang

DevLang is the language implemented in this repository: a small language with two
execution paths that share one parser, written in Rust.

| Path | Invocation | What it does |
| --- | --- | --- |
| Source runtime | `d FILE.dev` / `d run` (`devrun`) | Interprets `.dev` directly, no C compiler needed. 42 managed `std/*` modules. |
| Native compiler | `d build FILE.dev` (`devc`) | Dev → C11 → executable via Clang/GCC (TinyCC `--fast` on Linux). Full C FFI and hardware. |

The two paths have different standard libraries — never mix their signatures.
`d check` validates the native frontend, so runtime-only APIs can legitimately fail it.

Installer and source versions are independent. Run `d --version` first; if a documented
feature is missing, build from source (`cargo build --release`) and use
`target/release/d[.exe]` or `dist/d/<platform>/d[.exe]`.

## Ground truth — read before writing nontrivial code

Do not invent APIs from memory. In priority order:

1. `docs/modules/index.md` — a per-module page for every runtime module and native
   binding, with signatures, examples and limits. Start here for any `std/*` call.
2. `skills/devlang/references/` — the agent reference shipped in this repo:
   `core.md` (syntax, JSON, modules, value types), `advanced.md` (Ref, traits,
   generics, threads, C ABI), `packages.md`, `tooling.md`.
3. `docs/language.md`, `docs/advanced.md`, `docs/cheat-sheet.md` — full language rules.
4. `examples/` — 100+ runnable programs grouped by topic (`examples/howto/` per
   recipe). Copy a working example instead of writing from zero.
5. Area docs as needed: `docs/sync.md` (channels/mutex/cancellation),
   `control-libs.md` (Result/timers/child_process), `storage-libs.md`
   (SQLite/CSV/TOML/YAML), `secure-network.md` (TLS/WebSocket), `fs-http.md`,
   `node-core.md`, `data-libs.md`, `json.md`, `don.md`, `packages.md`, `tooling.md`.

Repo docs are mixed Thai/English; both state the same contracts.

## Language rules that AI models get wrong

A newline ends a statement (`;` optional); colons and arrows in signatures are optional:

```dev
fn add(a i64, b i64) i64 { return a + b }

fn main() {
    let total = 0
    for i in 0..5 {          # 0..4: ascending, end-exclusive, i64 bounds
        total += i
    }
    print("total = ${total}, add = ${add(19, 23)}")
}

main()                       # declarations never auto-run — call main yourself
```

- Call `main()` explicitly at file level; `return main()` propagates exit status.
  Imported files contain declarations only.
- `let` is mutable and requires an initializer. Integer literals default to `i64`,
  floats to `f64`.
- Numeric types never implicitly mix — cast with `as`. Conditions must be `bool`;
  there is no truthiness.
- `for i in 0..n` only: ascending, end-exclusive, i64 bounds. No for-each over
  collections, no inclusive ranges, no custom step. Iterate collections with an
  index and `.len()`.
- Comments are `#` or `//`. String interpolation is `"${expr}"`; a literal is `\${...}`.
- Structs use positional constructors `Point(19, 23)` and methods
  `fn Point.sum(self Point) i64` with a value receiver. Enums with payloads need an
  exhaustive `match`; refutable guards need a `_` fallback.
- Closures capture by value — captured mutations do not persist across calls.
- `Ref<T>` is immutable shared storage (reference counted); `Vec`/`Map` are
  copy-on-write; `Slice<T>` is a read-only snapshot.
- No try/catch, no JS Promises, no Node `require`, no async event loop. Catch runtime
  errors with `std/result` (`result.attempt`/`result.run`). `async fn`/`spawn` create
  real OS threads — await them before exit and observe worker errors.
- `unsafe { ... }` is required for `extern fn`, raw pointers (`&x`, `*p`), volatile
  access and C callbacks.
- Object literals `{ name: "Dev" }` are JSON values, not JavaScript objects.

## Run and validate

```sh
d main.dev                             # interpret source (also: d run main.dev)
d main.dev -- arg1 arg2                # program arguments follow --
d check main.dev                       # native frontend check
d build main.dev --release -o out/app  # native build (needs Clang/GCC)
d --eval 'print(40 + 2)'
d fmt main.dev                         # formatter; --check exits 1 in CI
python skills/devlang/scripts/verify.py main.dev   # check + both engines + compare
```

Prefer `verify.py` for pure Dev programs: it runs the native check plus both runtime
engines (`auto` and `ast`) and compares stdout. Add `--skip-native-check` only for a
deliberate runtime-only program; pass `--d PATH` when `d` is not on PATH. Always
report which path actually ran (source run vs frontend check vs native build) and do
not promise native performance for interpreted runs.

## Working on the implementation

- Workspace crates: `syntax/` (shared parser), `compiler/` (devc), `runtime/`
  (devrun), `cli/` (d launcher plus pkg/fmt/lsp/debug). `stdlib/` is the independent
  native C library, built with `python stdlib/build.py`.
- Build and test: `cargo build --release`, `cargo test`,
  `cargo clippy --all-targets -- -D warnings`.
- Smoke tests: `python scripts/smoke.py --compiler target/release/devc[.exe]`
  (also `smoke_fast.py`, `smoke_stdlib.py`, `stdlib/tests/test_native.py`).
- Keep compiler, runtime and native stdlib concerns separate when changing the
  implementation; their versions move independently.
