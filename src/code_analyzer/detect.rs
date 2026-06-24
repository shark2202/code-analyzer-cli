use globset::{Glob, GlobSet, GlobSetBuilder};
use ignore::WalkBuilder;
use rayon::prelude::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct FileType {
    pub extension: String,
    pub language: String,
    pub is_code: bool,
}

pub fn detect_file_types() -> HashMap<String, FileType> {
    let mut types = HashMap::new();

    let code_extensions = vec![
        ("py", "python"),
        ("js", "javascript"),
        ("jsx", "javascript"),
        ("ts", "typescript"),
        ("tsx", "typescript"),
        ("java", "java"),
        ("c", "c"),
        ("h", "c"),
        ("cpp", "cpp"),
        ("cc", "cpp"),
        ("cxx", "cpp"),
        ("hpp", "cpp"),
        ("go", "go"),
        ("rs", "rust"),
        ("rb", "ruby"),
        ("php", "php"),
        ("kt", "kotlin"),
        ("kts", "kotlin"),
        ("scala", "scala"),
        ("swift", "swift"),
        ("cs", "csharp"),
        ("fs", "fsharp"),
        ("fsx", "fsharp"),
        ("lua", "lua"),
        ("pl", "perl"),
        ("pm", "perl"),
        ("r", "r"),
        ("R", "r"),
        ("jl", "julia"),
        ("ex", "elixir"),
        ("exs", "elixir"),
        ("erl", "erlang"),
        ("hs", "haskell"),
        ("lhs", "haskell"),
        ("ml", "ocaml"),
        ("fs", "ocaml"),
        ("ps1", "powershell"),
        ("psm1", "powershell"),
        ("sh", "bash"),
        ("bash", "bash"),
        ("zsh", "bash"),
        ("fish", "fish"),
        ("zig", "zig"),
        ("v", "verilog"),
        ("sv", "systemverilog"),
    ];

    for (ext, lang) in code_extensions {
        types.insert(
            ext.to_string(),
            FileType {
                extension: ext.to_string(),
                language: lang.to_string(),
                is_code: true,
            },
        );
    }

    types
}

pub fn is_supported_language(ext: &str, languages: &[String]) -> bool {
    if languages.is_empty() {
        return true;
    }
    let types = detect_file_types();
    if let Some(ft) = types.get(ext) {
        languages
            .iter()
            .any(|l| l.eq_ignore_ascii_case(&ft.language))
    } else {
        false
    }
}

pub fn detect_files(
    root: &Path,
    languages: &[String],
    ignore_patterns: &[String],
) -> Result<Vec<DiscoveredFile>, Box<dyn std::error::Error>> {
    let types = detect_file_types();
    let mut files = Vec::new();
    let ignore_set = build_ignore_set(ignore_patterns)?;

    let mut walker = WalkBuilder::new(root);
    walker
        .hidden(true)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .parents(true)
        .add_ignore(".code_analyzerignore");

    for result in walker.build() {
        let entry = result?;
        let path = entry.path();

        if !path.is_file() {
            continue;
        }

        let relative_path = path.strip_prefix(root).unwrap_or(path);
        if ignore_set.is_match(relative_path) {
            continue;
        }

        if let Some(ext) = path.extension() {
            let ext_str = ext.to_string_lossy().to_lowercase();

            if let Some(file_type) = types.get(&ext_str) {
                if !is_supported_language(&ext_str, languages) {
                    continue;
                }

                let metadata = std::fs::metadata(path)?;
                let content = std::fs::read(path)?;
                let lines = content.iter().filter(|&&b| b == b'\n').count() + 1;

                files.push(DiscoveredFile {
                    path: path.to_path_buf(),
                    relative_path: relative_path.to_path_buf(),
                    size: metadata.len(),
                    lines,
                    language: file_type.language.clone(),
                    extension: ext_str,
                });
            }
        }
    }

    Ok(files)
}

fn build_ignore_set(patterns: &[String]) -> Result<GlobSet, Box<dyn std::error::Error>> {
    let mut builder = GlobSetBuilder::new();
    for pattern in patterns {
        builder.add(Glob::new(pattern)?);
    }
    Ok(builder.build()?)
}

pub fn detect_files_parallel(
    root: &Path,
    languages: &[String],
    ignore_patterns: &[String],
) -> Result<Vec<DiscoveredFile>, Box<dyn std::error::Error>> {
    detect_files(root, languages, ignore_patterns)
}

#[derive(Debug, Clone)]
pub struct DiscoveredFile {
    pub path: PathBuf,
    pub relative_path: PathBuf,
    pub size: u64,
    pub lines: usize,
    pub language: String,
    pub extension: String,
}

pub fn get_directory_structure(files: &[DiscoveredFile]) -> (Vec<String>, Vec<super::FileInfo>) {
    let mut directories = std::collections::HashSet::new();
    let mut file_infos = Vec::new();

    for file in files {
        if let Some(parent) = file.relative_path.parent() {
            if parent.as_os_str().len() > 0 {
                directories.insert(parent.to_path_buf());
            }
        }

        file_infos.push(super::FileInfo {
            path: file.relative_path.to_string_lossy().to_string(),
            size: file.size,
            lines: file.lines,
            language: file.language.clone(),
        });
    }

    let dirs: Vec<String> = directories
        .into_iter()
        .map(|p| p.to_string_lossy().to_string().replace('\\', "/"))
        .collect();

    (dirs, file_infos)
}

pub fn count_stats(files: &[DiscoveredFile]) -> super::Stats {
    let total_files = files.len();
    let lines_of_code: usize = files.iter().map(|f| f.lines).sum();

    super::Stats {
        total_files,
        total_functions: 0,
        total_classes: 0,
        lines_of_code,
    }
}
