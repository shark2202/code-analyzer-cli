pub mod c;
pub mod go;
pub mod java;
pub mod javascript;
pub mod python;
pub mod rust;

use super::detect::DiscoveredFile;
use super::ts;
use super::{CallEdge, ClassDef, FunctionDef, ImportEdge};
use std::collections::HashMap;

pub trait Extractor {
    fn extract_functions(&self, content: &str, file_path: &str) -> Vec<FunctionDef>;
    fn extract_classes(&self, content: &str, file_path: &str) -> Vec<ClassDef>;
    fn extract_calls(
        &self,
        content: &str,
        file_path: &str,
        functions: &[FunctionDef],
    ) -> Vec<CallEdge>;
    fn extract_imports(&self, content: &str, file_path: &str) -> Vec<ImportEdge>;
    fn get_language(&self) -> &str;
}

pub fn get_extractor(language: &str) -> Option<Box<dyn Extractor>> {
    match language.to_lowercase().as_str() {
        "python" => Some(Box::new(python::PythonExtractor)),
        "javascript" | "typescript" => Some(Box::new(javascript::JavaScriptExtractor)),
        "java" => Some(Box::new(java::JavaExtractor)),
        "c" | "cpp" => Some(Box::new(c::CExtractor)),
        "rust" => Some(Box::new(rust::RustExtractor)),
        "go" => Some(Box::new(go::GoExtractor)),
        _ => None,
    }
}

pub fn get_ts_extractor(language: &str) -> Option<Box<dyn ts::TreeSitterExtractor + Send + Sync>> {
    ts::get_extractor(language)
}

pub fn extract_all(files: &[DiscoveredFile]) -> HashMap<String, ExtractionResult> {
    let mut results = HashMap::new();

    for file in files {
        let content = match std::fs::read_to_string(&file.path) {
            Ok(c) => c,
            Err(_) => continue,
        };

        let file_key = file.relative_path.to_string_lossy().to_string();

        if let Some(ts_extractor) = get_ts_extractor(&file.language) {
            let tree = ts_extractor.parse(&content);
            let functions = ts_extractor.extract_functions(&tree, &content, &file_key);
            let classes = ts_extractor.extract_classes(&tree, &content, &file_key);
            let calls = ts_extractor.extract_calls(&tree, &content, &file_key, &functions);
            let imports = ts_extractor.extract_imports(&tree, &content, &file_key);

            results.insert(
                file_key,
                ExtractionResult {
                    file: file.clone(),
                    functions,
                    classes,
                    calls,
                    imports,
                },
            );
        } else if let Some(regex_extractor) = get_extractor(&file.language) {
            let functions = regex_extractor.extract_functions(&content, &file_key);
            let classes = regex_extractor.extract_classes(&content, &file_key);
            let calls = regex_extractor.extract_calls(&content, &file_key, &functions);
            let imports = regex_extractor.extract_imports(&content, &file_key);

            results.insert(
                file_key,
                ExtractionResult {
                    file: file.clone(),
                    functions,
                    classes,
                    calls,
                    imports,
                },
            );
        }
    }

    results
}

#[derive(Debug, Clone)]
pub struct ExtractionResult {
    pub file: DiscoveredFile,
    pub functions: Vec<FunctionDef>,
    pub classes: Vec<ClassDef>,
    pub calls: Vec<CallEdge>,
    pub imports: Vec<ImportEdge>,
}
