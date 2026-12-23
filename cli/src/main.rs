use std::{env, ffi::OsString, process::Command};
mod debug;
mod don;
mod format;
mod lsp;
mod packages;
mod unused;
mod update;

const HELP: &str = "Dev Lang

  d FILE.dev|SCRIPT [-- arguments]                 Run source with the runtime
  d run|--run|-r FILE.dev|SCRIPT [-- arguments]     Run source with the runtime
  d build|--build|-b FILE.dev [options]      Compile a native program
  d bundle FILE.dev [-o OUTPUT]              Bundle a program and the source runtime into an executable
  d compiler|--compiler|-c FILE.dev [options]  Alias for build
  d -e|--eval 'print(40 + 2)'               Run inline source
  d check|--check FILE.dev [options]        Check a native program
  d emit|--emit FILE.dev [options]          Emit C source
  d new NAME                              Create a project with package.don
  d update [--check] [--version vX.Y.Z]  Update DevLang to the latest release
  d exec NAME [-- arguments]              Run a local or installed package bin
  d task [NAME] [-- arguments]            List or run explicit package scripts
  d pkg ci [--production]                 Verify/install the frozen lock
  d pkg install [--offline] [--auto-peers] Cache-only or opt-in peer installation
  d pkg tree|why NAME|dedupe               Explain dependencies or try sharing versions
  d pkg cache list|clean                  Manage the shared download cache
  d pkg audit [--database URL]            Check OSV commits or explicit advisory feeds
  d pkg verify FILE --github OWNER/REPO   Verify a GitHub artifact attestation
  d pkg verify-tag TAG --key FINGERPRINT  Verify a signed Git tag against a pinned key
  d pkg bin                              List available bin commands
  d pkg install -g|--global               Install bins on the user PATH
  d pkg uninstall -g|--global [NAME]      Remove global bins by project/name
  d pkg list --global                    List installed global packages
  d pkg add NAME --peer --version REQ     Require a consumer-provided version
  d pkg add NAME --registry URL           Resolve a static registry package
  d pkg search [QUERY] [--store URL]      Search the GitHub Package Store
  d pkg info NAME [--store URL]           Show Store package versions
  d pkg add @OWNER/REPO [--as NAME]       Install a scoped Store package
  d pkg outdated                         Show current, wanted and latest versions
  d pkg upgrade [NAME] [--latest]         Upgrade tracked Git/registry dependencies
  d pkg publish --github OWNER/REPO       Upload a tagged package release with gh
  d pkg search --registry URL [QUERY]     List registry package versions
  d pkg inspect --json                   Validate manifest without installing
  d pkg publish --registry DIRECTORY     Publish into a local static registry
  d pkg add|install|update|remove|list|workspace  Manage path/Git/workspace dependencies
  d don check|fmt|fmt-source|to-json|from-json FILE   Validate or convert data (output to stdout)
  d fmt [--check|--stdout] [FILES/DIRS]     Format source (defaults to src/)
  d lsp [--stdio]                         Start the language server
  d debug FILE.dev [--no-launch]           Build with symbols and launch LLDB
  d debug --vscode                        Generate VS Code debug configuration
  d run|build|bundle|check                Use package.don/dev.toml entry when FILE is omitted

Common options (before --):
  -h, --help       Show help, including after a command or filename
  -v, -V, --version  Show d version
  -C, --cwd DIR    Run from a working directory
  --package NAME   Select a named workspace package (changes working directory)
  --timings        Print runtime or compiler timings to stderr
  --ffi-lib PATH   Load a native shared library in runtime mode (repeatable)
  --debug-runtime  Runtime: interactive source debugger (AST)
  --engine MODE    Runtime: auto (default) or ast
  -- ARGUMENTS     Forward program arguments in runtime mode

Compiler options (after FILE.dev):
  -o, --output PATH  Set executable/archive/generated-source output
  --debug          Use -O0 with DWARF symbols (Windows MSVC Clang needs LLD)
  --release        Use -O3
  --native         Tune for this CPU
  --fast           Use TinyCC for fast builds
  --jobs N         Set compilation concurrency
  --cc PATH        Select a C compiler
  --module-map FILE      Read JSON array of NAME=DIR mappings
  --module-dir NAME=DIR  Map an imported module namespace
  --link PATH      Link a C source/object/library (repeatable)
  --lib            Build a static library
  --freestanding   Disable hosted features
  --cache-dir DIR  Set the object cache directory

devrun and devc are separate executables next to d.
Build mode requires a C backend; runtime mode does not.";

fn main() {
    match run() {
        Ok(code) => std::process::exit(code),
        Err(error) => {
            eprintln!("d: {error}");
            std::process::exit(1);
        }
    }
}

/// Arguments after a script path belong to the script. `dev` always forwards
/// them; `d` does so for scripts that start with `#!` (so `#!/usr/bin/env d`
/// works too), except for options, which stay with the launcher.
fn shebang_arguments(raw: &mut Vec<OsString>) {
    let as_dev = env::current_exe()
        .ok()
        .is_some_and(|p| p.file_stem().is_some_and(|n| n == "dev"));
    let at = usize::from(raw.first().is_some_and(|a| a == "run"));
    let is_script = raw.get(at).is_some_and(|a| {
        let name = a.to_string_lossy();
        let path = std::path::Path::new(a);
        !name.starts_with('-')
            && if as_dev {
                path.is_file() || name.ends_with(".dev")
            } else {
                has_shebang(path)
            }
    });
    let forward = raw
        .get(at + 1)
        .is_some_and(|a| a != "--" && (as_dev || !a.to_string_lossy().starts_with('-')));
    if is_script && forward {
        raw.insert(at + 1, "--".into());
    }
}

fn has_shebang(path: &std::path::Path) -> bool {
    use std::io::Read;
    let mut head = [0u8; 2];
    std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut head))
        .is_ok()
        && &head == b"#!"
}

fn run() -> Result<i32, String> {
    let mut raw: Vec<OsString> = env::args_os().skip(1).collect();
    shebang_arguments(&mut raw);
    let mut args = Vec::new();
    let mut cwd = None;
    let mut selected_package = None;
    let mut timings = false;
    let mut at = 0;
    while at < raw.len() {
        if args.first().is_some_and(|a| a == "exec") && args.len() >= 2 {
            args.extend_from_slice(&raw[at..]);
            break;
        }
        match raw[at].to_str().unwrap_or("") {
            "--" => {
                args.extend_from_slice(&raw[at..]);
                break;
            }
            "--help" | "-h" => {
                println!("{HELP}");
                return Ok(0);
            }
            "--version"
                if (args.first().is_some_and(|a| a == "pkg")
                    && args.get(1).is_some_and(|a| a == "add"))
                    || args.first().is_some_and(|a| a == "update") =>
            {
                args.push(raw[at].clone());
                at += 1;
                args.push(raw.get(at).ok_or("--version needs a requirement")?.clone());
            }
            "--package" => {
                if selected_package.is_some() {
                    return Err("duplicate --package".into());
                }
                at += 1;
                selected_package = Some(
                    raw.get(at)
                        .and_then(|s| s.to_str())
                        .ok_or("--package needs a UTF-8 name")?
                        .to_owned(),
                );
            }
            "--version" | "-V" | "-v" => {
                println!("d {}", env!("CARGO_PKG_VERSION"));
                return Ok(0);
            }
            "--cwd" | "-C" => {
                at += 1;
                cwd = Some(std::path::PathBuf::from(
                    raw.get(at).ok_or("--cwd/-C needs a directory")?,
                ));
            }
            "--timings" => timings = true,
            "-e" | "--eval" | "-o" | "--output" | "--cc" | "--ar" | "--link" | "--cflag"
            | "--ldflag" | "--module-map" | "--module-dir" | "--jobs" | "--cache-dir" | "--ffi-lib" | "--engine" => {
                args.push(raw[at].clone());
                at += 1;
                args.push(raw.get(at).ok_or("option needs a value")?.clone());
            }
            _ => args.push(raw[at].clone()),
        }
        at += 1;
    }
    let Some(first) = args.first() else {
        println!("{HELP}");
        return Ok(0);
    };
    let selector = first.to_str().unwrap_or("");
    if let Some(dir) = &cwd {
        env::set_current_dir(dir)
            .map_err(|e| format!("working directory {}: {e}", dir.display()))?;
    }
    if let Some(name) = selected_package {
        let selected =
            packages::select_project(&env::current_dir().map_err(|e| e.to_string())?, &name)?;
        env::set_current_dir(selected).map_err(|e| e.to_string())?;
    }
    // Explicit source paths and commands with file/options keep their built-in meaning.
    let run_alias = matches!(selector, "run" | "--run" | "-r");
    let script_index = usize::from(run_alias);
    if let Some(name) = args.get(script_index).and_then(|a| a.to_str()) {
        let reserved = matches!(selector, "new" | "pkg" | "fmt" | "lsp" | "debug" | "don" | "exec" | "task" | "update" | "help" | "build" | "bundle" | "compiler" | "emit");
        let bare_builtin = matches!(selector, "check" | "format")
            && args.get(1).is_none_or(|a| a == "--");
        let candidate = !name.starts_with('-') && !name.ends_with(".dev")
            && !name.contains('/') && !name.contains('\\')
            && !std::path::Path::new(name).is_file();
        if candidate && (run_alias || (!reserved && (!matches!(selector, "check" | "format") || bare_builtin))) {
            if let Some(project) = packages::root(&env::current_dir().map_err(|e| e.to_string())?) {
                if packages::manifest(&project)?.scripts.contains_key(name) {
                    let values = args[script_index..].iter().map(|a| a.to_str()
                        .map(str::to_owned).ok_or("script arguments must be UTF-8"))
                        .collect::<Result<Vec<_>, _>>()?;
                    return packages::task(&values);
                }
            }
        }
    }
    if selector == "update" {
        let values = args.iter().skip(1).map(|a| a.to_str().map(str::to_owned)
            .ok_or("update arguments must be UTF-8")).collect::<Result<Vec<_>, _>>()?;
        return update::command(&values);
    }
    if matches!(selector, "new" | "pkg" | "fmt" | "lsp" | "debug" | "don" | "exec" | "task") {
        let values = args
            .iter()
            .skip(1)
            .map(|a| {
                a.to_str()
                    .map(str::to_owned)
                    .ok_or("tooling arguments must be UTF-8")
            })
            .collect::<Result<Vec<_>, _>>()?;
        return match selector {
            "new" if values.len() == 1 => packages::new(std::path::Path::new(&values[0])),
            "new" => Err("usage: d new NAME".into()),
            "pkg" => packages::command(&values),
            "task" => packages::task(&values),
            "exec" => packages::exec_bin(&values),
            "don" => don::command(&values),
            "fmt" => format::command(&values),
            "lsp" => lsp::command(&values),
            "debug" => debug::command(&values),
            _ => unreachable!(),
        };
    }
    if matches!(selector, "--help" | "-h" | "help") {
        println!("{HELP}");
        return Ok(0);
    }
    if matches!(selector, "--version" | "-V") {
        println!("d {}", env!("CARGO_PKG_VERSION"));
        return Ok(0);
    }
    let inline_mode = matches!(selector, "-e" | "--eval");
    let (tool, command) = match selector {
        "run" | "--run" | "-r" => ("devrun", Some("run")),
        "bundle" => ("devrun", Some("bundle")),
        "build" | "--build" | "-b" | "compiler" | "--compiler" | "-c" => ("devc", Some("build")),
        "check" | "--check" => ("devc", Some("check")),
        "emit" | "--emit" => ("devc", Some("emit")),
        "-e" | "--eval" => ("devrun", None),
        s if s.starts_with('-') => return Err(format!("unknown option '{s}'\n{HELP}")),
        _ => ("devrun", None),
    };
    if let Some(command) = command {
        args.remove(0);
        if args
            .first()
            .is_none_or(|a| a.to_string_lossy().starts_with('-') && a != "--eval" && a != "-e")
        {
            let here = env::current_dir().map_err(|e| e.to_string())?;
            let project = packages::root(&here)
                .ok_or("expected a .dev entry file or package.don/dev.toml project")?;
            args.insert(
                0,
                project
                    .join(packages::manifest(&project)?.package.entry)
                    .into_os_string(),
            );
        }
        args.insert(0, command.into());
    }
    if timings {
        let boundary = args.iter().position(|a| a == "--").unwrap_or(args.len());
        args.insert(boundary, "--timings".into());
    }
    let executable = env::current_exe().map_err(|e| e.to_string())?;
    let directory = executable
        .parent()
        .ok_or("cannot find executable directory")?;
    let binary = directory.join(if cfg!(windows) {
        format!("{tool}.exe")
    } else {
        tool.into()
    });
    let mut child = Command::new(&binary);
    if !inline_mode {
        let entry_index = usize::from(command.is_some());
        if let Some(entry) = args.get(entry_index) {
            let entry = std::path::PathBuf::from(entry);
            if let Ok(entry) = entry.canonicalize() {
                if let Some(project) = packages::root(entry.parent().unwrap()) {
                    let boundary = args.iter().position(|a| a == "--").unwrap_or(args.len());
                    let mut maps = Vec::<OsString>::new();
                    if let Some(path) = packages::mapping_file(&project)? {
                        maps.push("--module-map".into());
                        maps.push(path.into_os_string());
                    }
                    args.splice(boundary..boundary, maps);
                }
            }
        }
    }
    child.args(args);
    let status = child.status().map_err(|e| {
        format!(
            "cannot start {}: {e}; place {tool} next to d",
            binary.display()
        )
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        Ok(status
            .code()
            .unwrap_or_else(|| 128 + status.signal().unwrap_or(1)))
    }
    #[cfg(not(unix))]
    Ok(status.code().unwrap_or(1))
}
