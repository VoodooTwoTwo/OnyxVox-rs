use chrono::Local;
use colored::Colorize;
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::{Component, Path, PathBuf};
use std::process;
use walkdir::WalkDir;
use zip::write::FileOptions;
use zip::CompressionMethod;

type DynError = Box<dyn std::error::Error>;

fn main() {
    match run() {
        Ok(path) => println!("{}", path.display()),
        Err(err) => {
            eprintln!("{}", format!("Error: {err}").red().bold());
            process::exit(1);
        }
    }
}

fn run() -> Result<PathBuf, DynError> {
    let cwd = std::env::current_dir()?;
    let timestamp = Local::now().format("%Y%m%d_%H%M%S").to_string();

    let output_path = next_available_path(&cwd, &timestamp)?;

    let file = File::create(&output_path)
        .map_err(|e| format_io_error("creating archive", &output_path, e))?;
    let writer = BufWriter::new(file);
    let mut zip = zip::ZipWriter::new(writer);

    let options = FileOptions::default().compression_method(CompressionMethod::Deflated);

    for entry in WalkDir::new(&cwd)
        .into_iter()
        .filter_entry(|e| should_descend(e.path(), &cwd))
    {
        let entry = entry.map_err(format_walkdir_error)?;
        let path = entry.path();

        if path == output_path {
            continue;
        }

        let relative = match path.strip_prefix(&cwd) {
            Ok(rel) if rel.as_os_str().is_empty() => continue,
            Ok(rel) => rel,
            Err(_) => continue,
        };

        if entry.file_type().is_dir() {
            let name = normalize_zip_path(relative, true);
            zip.add_directory(name, options)
                .map_err(|e| format_zip_error("adding directory", relative, e))?;
        } else if entry.file_type().is_file() {
            if relative
                .extension()
                .map(|ext| ext == "lock")
                .unwrap_or(false)
            {
                continue;
            }

            let name = normalize_zip_path(relative, false);
            zip.start_file(name, options)
                .map_err(|e| format_zip_error("adding file", relative, e))?;

            let mut source =
                File::open(path).map_err(|e| format_io_error("opening file", path, e))?;
            io::copy(&mut source, &mut zip)
                .map_err(|e| format_io_error("writing file", path, e))?;
        }
    }

    let mut writer = zip.finish().map_err(format_zip_finish_error)?;
    writer
        .flush()
        .map_err(|e| format_io_error("flushing archive", &output_path, e))?;

    Ok(output_path)
}

fn next_available_path(cwd: &Path, timestamp: &str) -> Result<PathBuf, DynError> {
    let mut index = 0u32;
    loop {
        let candidate_name = if index == 0 {
            format!("workspace_{timestamp}.zip")
        } else {
            format!("workspace_{timestamp}_{index}.zip")
        };

        let candidate_path = cwd.join(&candidate_name);
        if !candidate_path.exists() {
            return Ok(candidate_path);
        }
        index += 1;
    }
}

fn should_descend(path: &Path, root: &Path) -> bool {
    if !path.is_dir() {
        return true;
    }

    match path.strip_prefix(root) {
        Ok(relative) if relative.as_os_str().is_empty() => true,
        Ok(relative) => {
            if let Some(first) = relative.components().next() {
                if matches_component(&first, "target") || matches_component(&first, ".git") {
                    return false;
                }
            }
            true
        }
        Err(_) => true,
    }
}

fn matches_component(component: &Component, name: &str) -> bool {
    component
        .as_os_str()
        .to_str()
        .map(|s| s.eq_ignore_ascii_case(name))
        .unwrap_or(false)
}

fn normalize_zip_path(path: &Path, is_dir: bool) -> String {
    let parts: Vec<String> = path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();

    let mut normalized = parts.join("/");

    if is_dir && !normalized.ends_with('/') {
        normalized.push('/');
    }

    normalized
}

fn format_io_error(action: &str, path: &Path, error: io::Error) -> DynError {
    let message = format!("Failed {action} at {}: {error}", path.display());
    message.into()
}

fn format_walkdir_error(error: walkdir::Error) -> DynError {
    format!("Traversal error: {error}").into()
}

fn format_zip_error(action: &str, path: &Path, error: zip::result::ZipError) -> DynError {
    let message = format!("Zip error while {action} {}: {error}", path.display());
    message.into()
}

fn format_zip_finish_error(error: zip::result::ZipError) -> DynError {
    format!("Failed to finalize zip: {error}").into()
}
