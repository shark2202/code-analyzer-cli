use super::TreeSitterExtractor;
use crate::code_analyzer::{CallEdge, ClassDef, FunctionDef, ImportEdge};
use tree_sitter::{Node, Parser, Tree};
use tree_sitter_python::LANGUAGE;

pub struct PythonExtractor;

impl TreeSitterExtractor for PythonExtractor {
    fn language_name(&self) -> &'static str {
        "python"
    }

    fn parse(&self, content: &str) -> Tree {
        let mut parser = Parser::new();
        parser.set_language(&LANGUAGE.into()).unwrap();
        parser.parse(content, None).unwrap()
    }

    fn extract_functions(&self, tree: &Tree, content: &str, file_path: &str) -> Vec<FunctionDef> {
        let mut functions = Vec::new();
        let mut cursor = tree.walk();

        self.walk_and_extract_functions(
            tree.root_node(),
            &mut cursor,
            content,
            file_path,
            &mut functions,
        );
        functions
    }

    fn extract_classes(&self, tree: &Tree, content: &str, file_path: &str) -> Vec<ClassDef> {
        let mut classes = Vec::new();
        let mut cursor = tree.walk();

        self.walk_and_extract_classes(
            tree.root_node(),
            &mut cursor,
            content,
            file_path,
            &mut classes,
        );
        classes
    }

    fn extract_calls(
        &self,
        tree: &Tree,
        content: &str,
        file_path: &str,
        functions: &[FunctionDef],
    ) -> Vec<CallEdge> {
        let mut calls = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let function_names: std::collections::HashSet<_> =
            functions.iter().map(|f| f.name.clone()).collect();

        let mut cursor = tree.walk();
        self.walk_and_extract_calls(
            tree.root_node(),
            &mut cursor,
            content,
            file_path,
            &function_names,
            &mut calls,
            &mut seen,
        );
        calls
    }

    fn extract_imports(&self, tree: &Tree, content: &str, file_path: &str) -> Vec<ImportEdge> {
        let mut imports = Vec::new();
        let mut cursor = tree.walk();

        self.walk_and_extract_imports(
            tree.root_node(),
            &mut cursor,
            content,
            file_path,
            &mut imports,
        );
        imports
    }
}

impl PythonExtractor {
    fn walk_and_extract_functions(
        &self,
        node: Node,
        cursor: &mut tree_sitter::TreeCursor,
        content: &str,
        file_path: &str,
        functions: &mut Vec<FunctionDef>,
    ) {
        if node.kind() == "function_definition" {
            let name = self.get_node_text(node.child_by_field_name("name"), content);
            let parameters = node.child_by_field_name("parameters");
            let line = node.start_position().row + 1;

            let params = self.extract_parameters(parameters, content);

            if let Some(name) = name {
                functions.push(FunctionDef {
                    name,
                    file: file_path.to_string(),
                    line,
                    col: node.start_position().column,
                    docstring: None,
                    params: if params.is_empty() {
                        None
                    } else {
                        Some(params)
                    },
                });
            }
            return;
        }

        for i in 0..node.child_count() {
            if let Some(child) = node.child(i) {
                self.walk_and_extract_functions(child, cursor, content, file_path, functions);
            }
        }
    }

    fn walk_and_extract_classes(
        &self,
        node: Node,
        cursor: &mut tree_sitter::TreeCursor,
        content: &str,
        file_path: &str,
        classes: &mut Vec<ClassDef>,
    ) {
        if node.kind() == "class_definition" {
            let name = self.get_node_text(node.child_by_field_name("name"), content);
            let line = node.start_position().row + 1;

            let methods = self.extract_class_methods(node, content);

            if let Some(name) = name {
                classes.push(ClassDef {
                    name,
                    file: file_path.to_string(),
                    line,
                    col: node.start_position().column,
                    docstring: None,
                    methods: if methods.is_empty() {
                        None
                    } else {
                        Some(methods)
                    },
                    params: None,
                });
            }
            return;
        }

        for i in 0..node.child_count() {
            if let Some(child) = node.child(i) {
                self.walk_and_extract_classes(child, cursor, content, file_path, classes);
            }
        }
    }

    fn walk_and_extract_calls(
        &self,
        node: Node,
        cursor: &mut tree_sitter::TreeCursor,
        content: &str,
        file_path: &str,
        function_names: &std::collections::HashSet<String>,
        calls: &mut Vec<CallEdge>,
        seen: &mut std::collections::HashSet<String>,
    ) {
        if node.kind() == "call" {
            if let Some(func_name_node) = node.child_by_field_name("function") {
                let func_name = self.get_node_text(Some(func_name_node), content);

                if let Some(name) = func_name {
                    let caller_func = self.find_parent_function(node, content);

                    let from = caller_func
                        .map(|f| format!("{}::{}", file_path, f))
                        .unwrap_or_else(|| format!("{}::<top>", file_path));
                    let to = format!("{}::{}", file_path, name);
                    let key = format!("{}->{}", from, to);

                    if !seen.contains(&key) {
                        seen.insert(key);
                        calls.push(CallEdge {
                            from,
                            to,
                            edge_type: "direct".to_string(),
                            line: Some(node.start_position().row + 1),
                            col: Some(node.start_position().column),
                        });
                    }
                }
            }
        }

        for i in 0..node.child_count() {
            if let Some(child) = node.child(i) {
                self.walk_and_extract_calls(
                    child,
                    cursor,
                    content,
                    file_path,
                    function_names,
                    calls,
                    seen,
                );
            }
        }
    }

    fn walk_and_extract_imports(
        &self,
        node: Node,
        cursor: &mut tree_sitter::TreeCursor,
        content: &str,
        file_path: &str,
        imports: &mut Vec<ImportEdge>,
    ) {
        if matches!(node.kind(), "import_statement" | "import_from_statement") {
            if let Some(text) = self.get_node_text(Some(node), content) {
                imports.extend(parse_python_import_statement(file_path, &text));
            }
        }

        for i in 0..node.child_count() {
            if let Some(child) = node.child(i) {
                self.walk_and_extract_imports(child, cursor, content, file_path, imports);
            }
        }
    }

    fn get_node_text(&self, node: Option<Node>, content: &str) -> Option<String> {
        node.and_then(|n| {
            let bytes = n.byte_range();
            content.get(bytes.start..bytes.end).map(|s| s.to_string())
        })
    }

    fn extract_parameters(&self, params_node: Option<Node>, content: &str) -> Vec<String> {
        let mut result = Vec::new();

        let params_text = match params_node {
            Some(node) => {
                let bytes = node.byte_range();
                match content.get(bytes.start..bytes.end) {
                    Some(s) => s.to_string(),
                    None => return result,
                }
            }
            None => return result,
        };

        let mut current = String::new();
        let mut paren_depth = 0;

        for ch in params_text.chars() {
            match ch {
                '(' | '[' | '{' => {
                    paren_depth += 1;
                    current.push(ch);
                }
                ')' | ']' | '}' => {
                    paren_depth -= 1;
                    current.push(ch);
                }
                ',' if paren_depth == 0 => {
                    let param = current.trim().to_string();
                    if !param.is_empty() {
                        let name = param.split(':').next().unwrap_or(&param).trim().to_string();
                        if !name.is_empty() {
                            result.push(name);
                        }
                    }
                    current.clear();
                }
                _ => current.push(ch),
            }
        }

        let param = current.trim().to_string();
        if !param.is_empty() {
            let name = param.split(':').next().unwrap_or(&param).trim().to_string();
            if !name.is_empty() {
                result.push(name);
            }
        }

        result
    }

    fn extract_class_methods(&self, class_node: Node, content: &str) -> Vec<String> {
        let mut methods = Vec::new();

        for i in 0..class_node.child_count() {
            if let Some(child) = class_node.child(i) {
                if child.kind() == "block" {
                    for j in 0..child.child_count() {
                        if let Some(stmt) = child.child(j) {
                            if stmt.kind() == "function_definition" {
                                if let Some(name_node) = stmt.child_by_field_name("name") {
                                    if let Some(name) = self.get_node_text(Some(name_node), content)
                                    {
                                        methods.push(name);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        methods
    }

    fn find_parent_function(&self, node: Node, content: &str) -> Option<String> {
        let mut current = node;
        loop {
            if let Some(parent) = current.parent() {
                if parent.kind() == "function_definition" {
                    return self.get_node_text(parent.child_by_field_name("name"), content);
                }
                current = parent;
            } else {
                return None;
            }
        }
    }
}

fn parse_python_import_statement(file_path: &str, text: &str) -> Vec<ImportEdge> {
    let text = text.trim();
    if let Some(rest) = text.strip_prefix("from ") {
        let Some((module, items)) = rest.split_once(" import ") else {
            return Vec::new();
        };
        return items
            .split(',')
            .filter_map(|item| {
                let symbol = item.trim().split(" as ").next().unwrap_or("").trim();
                if symbol.is_empty() || symbol == "*" {
                    None
                } else {
                    Some(ImportEdge {
                        from: file_path.to_string(),
                        to: module.trim().to_string(),
                        symbol: symbol.to_string(),
                    })
                }
            })
            .collect();
    }

    let Some(rest) = text.strip_prefix("import ") else {
        return Vec::new();
    };
    rest.split(',')
        .filter_map(|item| {
            let module = item.trim().split(" as ").next().unwrap_or("").trim();
            if module.is_empty() {
                None
            } else {
                Some(ImportEdge {
                    from: file_path.to_string(),
                    to: module.to_string(),
                    symbol: module.split('.').last().unwrap_or(module).to_string(),
                })
            }
        })
        .collect()
}
