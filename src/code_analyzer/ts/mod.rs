pub mod c;
pub mod go;
pub mod java;
pub mod javascript;
pub mod python;
pub mod rust;
pub mod typescript;

use crate::code_analyzer::{CallEdge, ClassDef, FunctionDef, ImportEdge};
use std::path::Path;

pub trait TreeSitterExtractor {
    fn language_name(&self) -> &'static str;
    fn parse(&self, content: &str) -> tree_sitter::Tree;
    fn extract_functions(
        &self,
        tree: &tree_sitter::Tree,
        content: &str,
        file_path: &str,
    ) -> Vec<FunctionDef>;
    fn extract_classes(
        &self,
        tree: &tree_sitter::Tree,
        content: &str,
        file_path: &str,
    ) -> Vec<ClassDef>;
    fn extract_calls(
        &self,
        tree: &tree_sitter::Tree,
        content: &str,
        file_path: &str,
        functions: &[FunctionDef],
    ) -> Vec<CallEdge>;
    fn extract_imports(
        &self,
        tree: &tree_sitter::Tree,
        content: &str,
        file_path: &str,
    ) -> Vec<ImportEdge>;
}

pub fn get_extractor(language: &str) -> Option<Box<dyn TreeSitterExtractor + Send + Sync>> {
    match language.to_lowercase().as_str() {
        "python" => Some(Box::new(python::PythonExtractor)),
        "javascript" => Some(Box::new(javascript::JavaScriptExtractor)),
        "typescript" => Some(Box::new(typescript::TypeScriptExtractor)),
        "rust" => Some(Box::new(rust::RustExtractor)),
        "java" => Some(Box::new(java::JavaExtractor)),
        "c" | "cpp" => Some(Box::new(c::CExtractor)),
        "go" => Some(Box::new(go::GoExtractor)),
        _ => None,
    }
}

pub fn extract_file(
    language: &str,
    file_path: &Path,
    content: &str,
) -> Option<(
    Vec<FunctionDef>,
    Vec<ClassDef>,
    Vec<CallEdge>,
    Vec<ImportEdge>,
)> {
    let extractor = get_extractor(language)?;
    let file_path_str = file_path.to_string_lossy().to_string();

    let tree = extractor.parse(content);

    let functions = extractor.extract_functions(&tree, content, &file_path_str);
    let classes = extractor.extract_classes(&tree, content, &file_path_str);
    let calls = extractor.extract_calls(&tree, content, &file_path_str, &functions);
    let imports = extractor.extract_imports(&tree, content, &file_path_str);

    Some((functions, classes, calls, imports))
}
