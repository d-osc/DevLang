mod bundle;
mod engine;
mod json;
mod filesystem;
mod http;
mod platform;
mod memory;
mod native;
mod numeric;
use std::path::PathBuf;
use std::time::Instant;

const HELP: &str = "devrun [run] FILE.dev [--timings] [-- arguments]
devrun bundle FILE.dev [-o OUTPUT]
devrun -e|--eval 'print(40 + 2)' [--timings] [-- arguments]
  -h, --help       Show help
  -v, -V, --version  Show runtime version
  --timings        Print source-load and execution timings to stderr
  --ffi-lib PATH   Load a native shared library (.dll/.so), repeatable
  --debug-runtime  Interactive source debugger (AST, main thread)
  --engine MODE    auto (default numeric plans) or ast (reference interpreter)
  --module-map FILE      Read JSON array of NAME=DIR mappings
  --module-dir NAME=DIR  Map an imported namespace (repeatable)
Interprets Dev directly; source-only C dependencies are prepared automatically.";

fn main() {
    // The AST evaluator permits 128 nested calls; reserve enough stack on Windows
    // for debug frames as well as release frames. Pages commit on demand.
    let result = std::thread::Builder::new().name("dev-runtime".into()).stack_size(32 * 1024 * 1024)
        .spawn(run).map_err(|e| format!("cannot start runtime: {e}"))
        .and_then(|worker| worker.join().map_err(|_| "runtime worker panicked".to_string()))
        .and_then(|result| result);
    match result {
        Ok(code) => std::process::exit(code),
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}
fn run() -> Result<i32, String> {
    let executable = std::env::current_exe().map_err(|e| e.to_string())?;
    if let Some(bundle) = bundle::read(&executable)? {
        let args = std::env::args().skip(1).collect();
        let mut engine = engine::Engine::load_bundle(bundle, args)?;
        return execute(&mut engine);
    }
    let mut remaining = Vec::new();
    let mut timings = false;
    let mut libraries = Vec::new();
    let mut numeric = true;
    let mut debug_runtime = false;
    let mut module_dirs = std::collections::HashMap::new();
    let mut raw = std::env::args().skip(1);
    while let Some(arg) = raw.next() {
        match arg.as_str() {
            "--" => {
                remaining.push(arg);
                remaining.extend(raw);
                break;
            }
            "--timings" => timings = true,
            "--debug-runtime" => debug_runtime = true,
            "--module-map" => {
                let path = std::path::PathBuf::from(raw.next().ok_or("--module-map needs a file")?);
                for (name, path) in dev_syntax::modules::mapping_file(&path)? {
                    if module_dirs.insert(name, path).is_some() { return Err("duplicate module namespace".into()); }
                }
            }
            "--module-dir" => {
                let (name, path) = dev_syntax::modules::mapping(
                    &raw.next().ok_or("--module-dir needs NAME=DIR")?,
                )?;
                if module_dirs.insert(name, path).is_some() {
                    return Err("duplicate module namespace".into());
                }
            }
            "--engine" => {
                numeric = match raw.next().as_deref() {
                    Some("auto") => true,
                    Some("ast") => false,
                    _ => return Err("--engine needs auto or ast".into()),
                };
            }
            "--ffi-lib" => libraries.push(PathBuf::from(
                raw.next().ok_or("--ffi-lib needs a shared-library path")?,
            )),
            "--help" | "-h" => {
                println!("{HELP}");
                return Ok(0);
            }
            "--version" | "-V" | "-v" => {
                println!("devrun {}", env!("CARGO_PKG_VERSION"));
                return Ok(0);
            }
            "-e" | "--eval" => {
                remaining.push(arg);
                remaining.push(raw.next().ok_or("--eval/-e needs code")?);
            }
            _ => remaining.push(arg),
        }
    }
    let mut args = remaining.into_iter();
    let Some(mut entry) = args.next() else {
        println!("{HELP}");
        return Ok(0);
    };
    if entry == "run" {
        entry = args.next().ok_or("run needs a .dev file")?;
    } else if entry == "bundle" {
        if !libraries.is_empty() || debug_runtime {
            return Err("bundle supports source modules and runtime standard libraries; --ffi-lib and --debug-runtime apply to run".into());
        }
        return bundle::build(&executable, args, module_dirs, timings);
    }
    let inline = entry == "-e" || entry == "--eval";
    let path = if inline {
        PathBuf::from("<eval>")
    } else {
        PathBuf::from(entry)
    };
    let source = if inline {
        Some(args.next().ok_or("-e needs code")?)
    } else {
        None
    };
    let mut program_args: Vec<String> = args.collect();
    if !program_args.is_empty() {
        if program_args[0] != "--" {
            return Err("program arguments must follow --".into());
        }
        program_args.remove(0);
    }
    let start = Instant::now();
    let mut engine = engine::Engine::load_with_modules(
        &path,
        source.as_deref(),
        program_args,
        &libraries,
        numeric && !debug_runtime,
        module_dirs,
    )?;
    if debug_runtime { engine.enable_debugger(); }
    let loaded = start.elapsed();
    let executed = Instant::now();
    let result = execute(&mut engine);
    if timings {
        eprintln!(
            "runtime: load {:.3} ms, execute {:.3} ms",
            loaded.as_secs_f64() * 1000.0,
            executed.elapsed().as_secs_f64() * 1000.0
        );
    }
    result
}

fn execute(engine: &mut engine::Engine) -> Result<i32, String> {
    let result = engine.run();
    engine.collect_prototype_cycles(true);
    if engine.debugger_quit() { Ok(0) } else { result }
}
