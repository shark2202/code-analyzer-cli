use super::super::{CallEdge, ClassDef, FunctionDef, ImportEdge};
use super::Extractor;

pub struct JavaScriptExtractor;

impl Extractor for JavaScriptExtractor {
    fn extract_functions(&self, content: &str, file_path: &str) -> Vec<FunctionDef> {
        let mut functions = Vec::new();

        let func_regexes = vec![
            regex::Regex::new(r"(?m)^(?:export\s+)?(?:async\s+)?function\s+([a-zA-Z_$][a-zA-Z0-9_$]*)\s*\(([^)]*)\)").unwrap(),
            regex::Regex::new(r"(?m)^(?:export\s+)?(?:const|let|var)\s+([a-zA-Z_$][a-zA-Z0-9_$]*)\s*=\s*(?:async\s+)?\([^)]*\)\s*=>").unwrap(),
            regex::Regex::new(r"(?m)^(?:export\s+)?(?:const|let|var)\s+([a-zA-Z_$][a-zA-Z0-9_$]*)\s*=\s*(?:async\s+)?function").unwrap(),
        ];

        for regex in &func_regexes {
            for cap in regex.captures_iter(content) {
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
                            .map(|p| p.trim().split(':').next().unwrap_or(p.trim()).to_string())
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
        }

        functions
    }

    fn extract_classes(&self, content: &str, file_path: &str) -> Vec<ClassDef> {
        let mut classes = Vec::new();

        let class_regex = regex::Regex::new(r"(?m)^(?:export\s+)?class\s+([a-zA-Z_$][a-zA-Z0-9_$]*)\s*(?:extends\s+[a-zA-Z_$][a-zA-Z0-9_$]*)?\s*\{").unwrap();

        for cap in class_regex.captures_iter(content) {
            let name = cap.get(1).map(|m| m.as_str()).unwrap_or("");
            let line_num = content[..cap.get(0).unwrap().start()]
                .chars()
                .filter(|&c| c == '\n')
                .count()
                + 1;

            let methods = self.extract_class_methods(content, cap.get(0).unwrap().end(), name);

            classes.push(ClassDef {
                name: name.to_string(),
                file: file_path.to_string(),
                line: line_num,
                col: 0,
                docstring: None,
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

        let call_regex = regex::Regex::new(r"\b([a-zA-Z_$][a-zA-Z0-9_$]*)\s*\(").unwrap();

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

        let import_regexes = vec![
            regex::Regex::new(r#"import\s+(?:\{[^}]+\}|[\w$*]+)\s+from\s+["']([^"']+)["']"#)
                .unwrap(),
            regex::Regex::new(r#"require\s*\(\s*["']([^"']+)["']\s*\)"#).unwrap(),
        ];

        for regex in &import_regexes {
            for cap in regex.captures_iter(content) {
                let module = cap.get(1).map(|m| m.as_str()).unwrap_or("");
                imports.push(ImportEdge {
                    from: file_path.to_string(),
                    to: module.to_string(),
                    symbol: module.split('/').last().unwrap_or(module).to_string(),
                });
            }
        }

        imports
    }

    fn get_language(&self) -> &str {
        "javascript"
    }
}

impl JavaScriptExtractor {
    fn extract_class_methods(&self, content: &str, start: usize, _class_name: &str) -> Vec<String> {
        let mut methods = Vec::new();

        let after = content.get(start..).unwrap_or("");

        let method_regex =
            regex::Regex::new(r"(?m)^\s*(?:async\s+)?([a-zA-Z_$][a-zA-Z0-9_$]*)\s*\([^)]*\)\s*\{")
                .unwrap();

        for cap in method_regex.captures_iter(after) {
            if let Some(name) = cap.get(1) {
                let method_name = name.as_str();
                if !method_name.is_empty() && method_name != "constructor" {
                    methods.push(method_name.to_string());
                }
            }
        }

        methods
    }
}
