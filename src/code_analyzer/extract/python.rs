use super::super::{CallEdge, ClassDef, FunctionDef, ImportEdge};
use super::Extractor;
use regex::Regex;

pub struct PythonExtractor;

impl Extractor for PythonExtractor {
    fn extract_functions(&self, content: &str, file_path: &str) -> Vec<FunctionDef> {
        let mut functions = Vec::new();

        let func_regex = Regex::new(r"(?m)^(?:\s*@(?:staticmethod|classmethod)\s*\n\s*)?def\s+([a-zA-Z_][a-zA-Z0-9_]*)\s*\(([^)]*)\)\s*(?:->\s*[^:]+)?:").unwrap();

        for cap in func_regex.captures_iter(content) {
            let name = cap.get(1).map(|m| m.as_str()).unwrap_or("");
            let params = cap.get(2).map(|m| m.as_str()).unwrap_or("");

            let line_num = content[..cap.get(0).unwrap().start()]
                .chars()
                .filter(|&c| c == '\n')
                .count()
                + 1;

            let docstring = self.extract_docstring(content, cap.get(0).unwrap().end());

            let params_list: Option<Vec<String>> = if params.trim().is_empty() {
                None
            } else {
                Some(
                    params
                        .split(',')
                        .map(|p| p.trim().split(':').next().unwrap_or(p.trim()).to_string())
                        .collect(),
                )
            };

            functions.push(FunctionDef {
                name: name.to_string(),
                file: file_path.to_string(),
                line: line_num,
                col: 0,
                docstring,
                params: params_list,
            });
        }

        functions
    }

    fn extract_classes(&self, content: &str, file_path: &str) -> Vec<ClassDef> {
        let mut classes = Vec::new();

        let class_regex =
            Regex::new(r"(?m)^class\s+([a-zA-Z_][a-zA-Z0-9_]*)\s*(?:\([^)]+\))?\s*:").unwrap();

        for cap in class_regex.captures_iter(content) {
            let name = cap.get(1).map(|m| m.as_str()).unwrap_or("");
            let line_num = content[..cap.get(0).unwrap().start()]
                .chars()
                .filter(|&c| c == '\n')
                .count()
                + 1;

            let docstring = self.extract_docstring(content, cap.get(0).unwrap().end());

            let methods = self.extract_class_methods(content, cap.get(0).unwrap().end(), name);

            classes.push(ClassDef {
                name: name.to_string(),
                file: file_path.to_string(),
                line: line_num,
                col: 0,
                docstring,
                params: None,
                methods: if methods.is_empty() {
                    None
                } else {
                    Some(methods)
                },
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

        let call_regex = Regex::new(r"\b([a-zA-Z_][a-zA-Z0-9_]*)\s*\(").unwrap();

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

                if let Some(caller) = functions.iter().find(|f| {
                    f.line < from_line && {
                        let next_func = functions
                            .iter()
                            .find(|g| g.line > f.line && g.line <= from_line);
                        next_func.is_none()
                            || next_func.map(|g| g.line == from_line).unwrap_or(false)
                    }
                }) {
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

        let import_regex =
            Regex::new(r"(?m)^(?:from\s+([a-zA-Z_][a-zA-Z0-9_.]*)\s+)?import\s+(.+)").unwrap();

        for cap in import_regex.captures_iter(content) {
            let module = cap.get(1).map(|m| m.as_str()).unwrap_or("");
            let items = cap.get(2).map(|m| m.as_str()).unwrap_or("");

            for item in items.split(',') {
                let item = item.trim();
                let item_name = item.split(" as ").next().unwrap_or(item).trim();

                if !item_name.is_empty() && item_name != "*" {
                    imports.push(ImportEdge {
                        from: file_path.to_string(),
                        to: if module.is_empty() {
                            item_name.to_string()
                        } else {
                            format!("{}.{}", module, item_name)
                        },
                        symbol: item_name.to_string(),
                    });
                }
            }
        }

        imports
    }

    fn get_language(&self) -> &str {
        "python"
    }
}

impl PythonExtractor {
    fn extract_docstring(&self, content: &str, start: usize) -> Option<String> {
        let after = content.get(start..)?;
        let after = after.trim_start();

        if !after.starts_with("\"\"\"") && !after.starts_with("'''") {
            return None;
        }

        let quote = if after.starts_with("\"\"\"") {
            "\"\"\""
        } else {
            "'''"
        };
        let quote_len = quote.len();

        if let Some(end) = after[quote_len..].find(quote) {
            let docstring = &after[quote_len..quote_len + end];
            let trimmed = docstring.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }

        None
    }

    fn extract_class_methods(&self, content: &str, start: usize, _class_name: &str) -> Vec<String> {
        let mut methods = Vec::new();

        let after = content.get(start..).unwrap_or("");
        let indent_regex = Regex::new(r"^(\s*)").unwrap();

        let class_indent = indent_regex
            .find(after)
            .map(|m| m.as_str().len())
            .unwrap_or(0);

        let def_regex = Regex::new(&format!(
            r"(?m)^{}(\s*)def\s+([a-zA-Z_][a-zA-Z0-9_]*)\s*\(",
            " ".repeat(class_indent)
        ))
        .unwrap();

        for cap in def_regex.captures_iter(after) {
            if let Some(name) = cap.get(2) {
                methods.push(name.as_str().to_string());
            }
        }

        methods
    }
}
