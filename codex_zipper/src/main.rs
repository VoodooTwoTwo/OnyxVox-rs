use chrono::Local;
use std::env;
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Component, Path, PathBuf};
use zip::write::FileOptions;
use zip::{CompressionMethod, ZipWriter};

type DynError = Box<dyn std::error::Error>;

fn main() {
    match run() {
        Ok(path) => println!("{}", path.display()),
        Err(err) => {
            eprintln!("\x1b[31;1mError:\x1b[0m {err}");
            std::process::exit(1);
        }
    }
}

fn run() -> Result<PathBuf, DynError> {
    let cwd = env::current_dir()?;
    let timestamp = Local::now().format("%Y%m%d_%H%M%S").to_string();

    let output_path = next_available_path(&cwd, &timestamp)?;

    let file = File::create(&output_path)
        .map_err(|e| format_io_error("creating archive", &output_path, e))?;
    let writer = BufWriter::new(file);
    let mut zip = ZipWriter::new(writer);

    let options = FileOptions::default().compression_method(CompressionMethod::Stored);

    add_directory_contents(&cwd, Path::new(""), &mut zip, options, &output_path)?;

    let mut writer = zip.finish().map_err(format_zip_finish_error)?;
    writer
        .flush()
        .map_err(|e| format_io_error("flushing archive", &output_path, e))?;

    Ok(output_path)
}

fn add_directory_contents(
    root: &Path,
    relative: &Path,
    zip: &mut ZipWriter<BufWriter<File>>,
    options: FileOptions,
    output_path: &Path,
) -> Result<(), DynError> {
    let dir_path = if relative.as_os_str().is_empty() {
        root.to_path_buf()
    } else {
        root.join(relative)
    };

    let mut entries = fs::read_dir(&dir_path)
        .map_err(|e| format_io_error("reading directory", &dir_path, e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format_io_error("reading directory entry", &dir_path, e))?;

    entries.sort_by(|a, b| a.file_name().cmp(&b.file_name()));

    for entry in entries {
        let path = entry.path();
        if path == output_path {
            continue;
        }

        let child_relative = relative.join(entry.file_name());

        if should_skip(&child_relative) {
            continue;
        }

        let file_type = entry
            .file_type()
            .map_err(|e| format_io_error("inspecting entry", &path, e))?;

        if file_type.is_dir() {
            let name = normalize_zip_path(&child_relative, true);
            zip.add_directory(name, options)
                .map_err(|e| format_zip_error("adding directory", &child_relative, e))?;
            add_directory_contents(root, &child_relative, zip, options, output_path)?;
        } else if file_type.is_file() {
            if child_relative
                .extension()
                .map(|ext| ext == "lock")
                .unwrap_or(false)
            {
                continue;
            }

            let name = normalize_zip_path(&child_relative, false);
            zip.start_file(name, options)
                .map_err(|e| format_zip_error("adding file", &child_relative, e))?;

            let mut source =
                File::open(&path).map_err(|e| format_io_error("opening file", &path, e))?;
            io::copy(&mut source, zip).map_err(|e| format_io_error("writing file", &path, e))?;
        }
    }

    Ok(())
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

fn should_skip(relative: &Path) -> bool {
    relative.components().any(|component| {
        matches_component(&component, "target") || matches_component(&component, ".git")
    })
}

fn matches_component(component: &Component, name: &str) -> bool {
    component
        .as_os_str()
        .to_str()
        .map(|s| s.eq_ignore_ascii_case(name))
        .unwrap_or(false)
}

fn normalize_zip_path(path: &Path, is_dir: bool) -> String {
    let mut normalized: String = path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/");

    if is_dir && !normalized.ends_with('/') {
        normalized.push('/');
    }

    normalized
}

fn format_io_error(action: &str, path: &Path, error: io::Error) -> DynError {
    let message = format!("Failed {action} at {}: {error}", path.display());
    message.into()
}

fn format_zip_error(action: &str, path: &Path, error: zip::result::ZipError) -> DynError {
    let message = format!("Zip error while {action} {}: {error}", path.display());
    message.into()
}

fn format_zip_finish_error(error: zip::result::ZipError) -> DynError {
    format!("Failed to finalize zip: {error}").into()
}
