use crate::engine::Engine;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    time::Instant,
};

const MAGIC: [u8; 16] = *b"DEVLANG-BUNDLE-1";
const FOOTER_SIZE: u64 = 24;
const MAX_PAYLOAD: u64 = 64 * 1024 * 1024;

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Bundle {
    pub entry: String,
    pub modules: BTreeMap<String, Source>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Source {
    pub text: String,
    pub imports: BTreeMap<String, String>,
}

pub(crate) fn read(executable: &Path) -> Result<Option<Bundle>, String> {
    let mut file = File::open(executable).map_err(|e| e.to_string())?;
    let size = file.metadata().map_err(|e| e.to_string())?.len();
    if size < FOOTER_SIZE {
        return Ok(None);
    }
    file.seek(SeekFrom::Start(size - FOOTER_SIZE))
        .map_err(|e| e.to_string())?;
    let mut footer = [0u8; FOOTER_SIZE as usize];
    file.read_exact(&mut footer).map_err(|e| e.to_string())?;
    if footer[8..] != MAGIC {
        return Ok(None);
    }
    let length = u64::from_le_bytes(footer[..8].try_into().unwrap());
    if length == 0 || length > MAX_PAYLOAD || length >= size - FOOTER_SIZE {
        return Err("invalid DevLang bundle size".into());
    }
    file.seek(SeekFrom::Start(size - FOOTER_SIZE - length))
        .map_err(|e| e.to_string())?;
    let mut payload = vec![0; length as usize];
    file.read_exact(&mut payload).map_err(|e| e.to_string())?;
    serde_json::from_slice(&payload)
        .map(Some)
        .map_err(|e| format!("invalid DevLang bundle: {e}"))
}

fn write(executable: &Path, output: &Path, bundle: &Bundle) -> Result<(), String> {
    let payload = serde_json::to_vec(bundle).map_err(|e| e.to_string())?;
    if payload.len() as u64 > MAX_PAYLOAD {
        return Err("DevLang bundle exceeds 64 MiB".into());
    }
    let mut runtime = File::open(executable).map_err(|e| e.to_string())?;
    let permissions = runtime.metadata().map_err(|e| e.to_string())?.permissions();
    // Create exclusively so a build cannot overwrite an existing application.
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)
        .map_err(|e| format!("{}: {e}", output.display()))?;
    let result = (|| -> io::Result<()> {
        io::copy(&mut runtime, &mut file)?;
        file.write_all(&payload)?;
        file.write_all(&(payload.len() as u64).to_le_bytes())?;
        file.write_all(&MAGIC)?;
        file.set_permissions(permissions)?;
        file.sync_all()
    })();
    if let Err(error) = result {
        drop(file);
        let _ = fs::remove_file(output);
        return Err(format!("{}: {error}", output.display()));
    }
    Ok(())
}

pub(crate) fn build(
    executable: &Path,
    mut args: impl Iterator<Item = String>,
    module_dirs: HashMap<String, PathBuf>,
    timings: bool,
) -> Result<i32, String> {
    let entry = PathBuf::from(args.next().ok_or("bundle needs a .dev entry file")?);
    let output = match args.next().as_deref() {
        Some("-o" | "--output") => {
            PathBuf::from(args.next().ok_or("bundle output path is required")?)
        }
        None => PathBuf::from(entry.file_stem().ok_or("bundle needs an entry file name")?)
            .with_extension(std::env::consts::EXE_EXTENSION),
        _ => return Err("usage: d bundle FILE.dev [-o OUTPUT]".into()),
    };
    if args.next().is_some() {
        return Err("usage: d bundle FILE.dev [-o OUTPUT]".into());
    }
    let start = Instant::now();
    let bundle = Engine::capture_bundle(&entry, module_dirs)?;
    write(executable, &output, &bundle)?;
    if timings {
        eprintln!("bundle: {:.3} ms", start.elapsed().as_secs_f64() * 1000.0);
    }
    println!("{}", output.display());
    Ok(0)
}
