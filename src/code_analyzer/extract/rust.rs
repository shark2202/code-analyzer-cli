use super::super::{CallEdge, ClassDef, FunctionDef, ImportEdge};
use super::Extractor;

pub struct RustExtractor;

impl Extractor for RustExtractor {
    fn extract_functions(&self, content: &str, file_path: &str) -> Vec<FunctionDef> {
        let mut functions = Vec::new();

        let func_regex = regex::Regex::new(
            r"(?m)^(?:pub\s+)?(?:async\s+)?(?:unsafe\s+)?(?:extern\s+[^}]+\s+)?fn\s+([a-zA-Z_][a-zA-Z0-9_]*)\s*(?:<[^>]+>)?\(([^)]*)\)(?:\s*->\s*[^=]+)?\s*\{?"
        ).unwrap();

        for cap in func_regex.captures_iter(content) {
            let name = cap.get(1).map(|m| m.as_str()).unwrap_or("");
            let params = cap.get(2).map(|m| m.as_str()).unwrap_or("");

            let line_num = content[..cap.get(0).unwrap().start()]
                .chars()
                .filter(|&c| c == '\n')
                .count()
                + 1;

            let params_list: Option<Vec<String>> = if params.trim().is_empty() {
                None
            } else {
                Some(
                    params
                        .split(',')
                        .map(|p| {
                            let parts: Vec<_> = p.trim().split(':').collect();
                            parts.first().unwrap_or(&p.trim()).trim().to_string()
                        })
                        .collect(),
                )
            };

            functions.push(FunctionDef {
                name: name.to_string(),
                file: file_path.to_string(),
                line: line_num,
                col: 0,
                docstring: None,
                params: params_list,
            });
        }

        functions
    }

    fn extract_classes(&self, content: &str, file_path: &str) -> Vec<ClassDef> {
        let mut classes = Vec::new();

        let struct_regex = regex::Regex::new(
            r"(?m)^(?:pub\s+)?(?:(?:unsafe\s+)?(?:extern\s+[^}]+\s+)?)?struct\s+([a-zA-Z_][a-zA-Z0-9_]*)"
        ).unwrap();

        let impl_regex = regex::Regex::new(
            r"(?m)^(?:pub\s+)?impl(?:<[^>]+>)?\s+(?:[a-zA-Z_][a-zA-Z0-9_]*)\s*\{",
        )
        .unwrap();

        for cap in struct_regex.captures_iter(content) {
            let name = cap.get(1).map(|m| m.as_str()).unwrap_or("");
            let line_num = content[..cap.get(0).unwrap().start()]
                .chars()
                .filter(|&c| c == '\n')
                .count()
                + 1;

            classes.push(ClassDef {
                name: name.to_string(),
                file: file_path.to_string(),
                line: line_num,
                col: 0,
                docstring: None,
                params: None,
                methods: None,
            });
        }

        for cap in impl_regex.captures_iter(content) {
            let name = cap.get(0).map(|m| m.as_str()).unwrap_or("");
            let line_num = content[..cap.get(0).unwrap().start()]
                .chars()
                .filter(|&c| c == '\n')
                .count()
                + 1;

            classes.push(ClassDef {
                name: format!("impl@{}", line_num),
                file: file_path.to_string(),
                line: line_num,
                col: 0,
                docstring: None,
                params: None,
                methods: None,
            });
        }

        classes
    }

    fn extract_calls(
        &self,
        content: &str,
        file_path: &str,
        functions: &[FunctionDef],
    ) -> Vec<CallEdge> {
        let mut calls = Vec::new();
        let mut seen = std::collections::HashSet::new();

        let call_regex = regex::Regex::new(r"\b([a-zA-Z_][a-zA-Z0-9_]*)\s*\(").unwrap();

        let function_names: std::collections::HashSet<_> =
            functions.iter().map(|f| f.name.clone()).collect();

        for cap in call_regex.captures_iter(content) {
            let callee = cap.get(1).map(|m| m.as_str()).unwrap_or("");

            if function_names.contains(callee) {
                let from_line = content[..cap.get(0).unwrap().start()]
                    .chars()
                    .filter(|&c| c == '\n')
                    .count()
                    + 1;

                if let Some(caller) = functions.iter().find(|f| f.line < from_line) {
                    let from = format!("{}:{}", file_path, caller.name);
                    let to = format!("{}:{}", file_path, callee);
                    let key = format!("{}->{}", from, to);

                    if !seen.contains(&key) {
                        seen.insert(key);
                        calls.push(CallEdge {
                            from,
                            to,
                            edge_type: "direct".to_string(),
                            line: Some(from_line),
                            col: None,
                        });
                    }
                }
            }
        }

        calls
    }

    fn extract_imports(&self, content: &str, file_path: &str) -> Vec<ImportEdge> {
        let mut imports = Vec::new();

        let use_regex = regex::Regex::new(r"(?m)^use\s+([^;]+);").unwrap();

        for cap in use_regex.captures_iter(content) {
            let module = cap.get(1).map(|m| m.as_str()).unwrap_or("");
            let symbol = module
                .split("::")
                .last()
                .unwrap_or(module)
                .trim()
                .to_string();

            imports.push(ImportEdge {
                from: file_path.to_string(),
                to: module.to_string(),
                symbol,
            });
        }

        imports
    }

    fn get_language(&self) -> &str {
        "rust"
    }
}
