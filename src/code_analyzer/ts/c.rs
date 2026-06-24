use super::TreeSitterExtractor;
use crate::code_analyzer::{CallEdge, ClassDef, FunctionDef, ImportEdge};
use tree_sitter::{Node, Parser, Tree};
use tree_sitter_c::LANGUAGE;

pub struct CExtractor;

impl TreeSitterExtractor for CExtractor {
    fn language_name(&self) -> &'static str {
        "c"
    }

    fn parse(&self, content: &str) -> Tree {
        let mut parser = Parser::new();
        parser.set_language(&LANGUAGE.into()).unwrap();
        parser.parse(content, None).unwrap()
    }

    fn extract_functions(&self, tree: &Tree, content: &str, file_path: &str) -> Vec<FunctionDef> {
        let mut functions = Vec::new();
        self.walk_and_extract_functions(tree.root_node(), content, file_path, &mut functions);
        functions
    }

    fn extract_classes(&self, tree: &Tree, content: &str, file_path: &str) -> Vec<ClassDef> {
        let mut classes = Vec::new();
        self.walk_and_extract_classes(tree.root_node(), content, file_path, &mut classes);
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

        self.walk_and_extract_calls(
            tree.root_node(),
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
        self.walk_and_extract_imports(tree.root_node(), content, file_path, &mut imports);
        imports
    }
}

impl CExtractor {
    fn walk_and_extract_functions(
        &self,
        node: Node,
        content: &str,
        file_path: &str,
        functions: &mut Vec<FunctionDef>,
    ) {
        if node.kind() == "function_definition" {
            let declaration = node.child_by_field_name("declarator");
            let name = self.get_function_name(declaration, content);
            let parameters = self.get_parameters(node, content);
            let line = node.start_position().row + 1;

            if let Some(name) = name {
                functions.push(FunctionDef {
                    name,
                    file: file_path.to_string(),
                    line,
                    col: node.start_position().column,
                    docstring: None,
                    params: if parameters.is_empty() {
                        None
                    } else {
                        Some(parameters)
                    },
                });
            }
            return;
        }

        for i in 0..node.child_count() {
            if let Some(child) = node.child(i) {
                self.walk_and_extract_functions(child, content, file_path, functions);
            }
        }
    }

    fn walk_and_extract_classes(
        &self,
        node: Node,
        content: &str,
        file_path: &str,
        classes: &mut Vec<ClassDef>,
    ) {
        if node.kind() == "struct_specifier" {
            if let Some(declaration) = node.parent() {
                if declaration.kind() == "type_declaration" {
                    let name = self.get_node_text(node.child_by_field_name("name"), content);
                    let line = node.start_position().row + 1;

                    if let Some(name) = name {
                        classes.push(ClassDef {
                            name,
                            file: file_path.to_string(),
                            line,
                            col: node.start_position().column,
                            docstring: None,
                            methods: None,
                            params: None,
                        });
                    }
                }
            }
            return;
        }

        for i in 0..node.child_count() {
            if let Some(child) = node.child(i) {
                self.walk_and_extract_classes(child, content, file_path, classes);
            }
        }
    }

    fn walk_and_extract_calls(
        &self,
        node: Node,
        content: &str,
        file_path: &str,
        function_names: &std::collections::HashSet<String>,
        calls: &mut Vec<CallEdge>,
        seen: &mut std::collections::HashSet<String>,
    ) {
        if node.kind() == "call_expression" {
            if let Some(func_node) = node.child_by_field_name("function") {
                let func_name = self.get_call_target(func_node, content);

                if let Some(name) = func_name {
                    if function_names.contains(&name) {
                        let caller_func = self.find_parent_function(node, content);

                        let from = caller_func
                            .map(|f| format!("{}:{}", file_path, f))
                            .unwrap_or_else(|| format!("{}:<top>", file_path));
                        let to = format!("{}:{}", file_path, name);
                        let key = format!("{}->{}", from, to);

                        if !seen.contains(&key) {
                            seen.insert(key);
                            calls.push(CallEdge {
                                from,
                                to,
                                edge_type: "direct".to_string(),
                                line: None,
                                col: None,
                            });
                        }
                    }
                }
            }
        }

        for i in 0..node.child_count() {
            if let Some(child) = node.child(i) {
                self.walk_and_extract_calls(child, content, file_path, function_names, calls, seen);
            }
        }
    }

    fn walk_and_extract_imports(
        &self,
        node: Node,
        content: &str,
        file_path: &str,
        imports: &mut Vec<ImportEdge>,
    ) {
        if node.kind() == "preproc_include" {
            let path = self.get_node_text(node.child_by_field_name("path"), content);
            if let Some(path) = path {
                let clean_path = path.trim_matches('"').trim_matches('<').to_string();
                imports.push(ImportEdge {
                    from: file_path.to_string(),
                    to: clean_path.clone(),
                    symbol: clean_path,
                });
            }
            return;
        }

        for i in 0..node.child_count() {
            if let Some(child) = node.child(i) {
                self.walk_and_extract_imports(child, content, file_path, imports);
            }
        }
    }

    fn get_node_text(&self, node: Option<Node>, content: &str) -> Option<String> {
        node.and_then(|n| {
            let bytes = n.byte_range();
            content.get(bytes.start..bytes.end).map(|s| s.to_string())
        })
    }

    fn get_function_name(&self, declarator: Option<Node>, content: &str) -> Option<String> {
        if let Some(node) = declarator {
            if let Some(identifier) = node.child_by_field_name("declarator") {
                return self.get_node_text(Some(identifier), content);
            }
            return self.get_node_text(declarator, content);
        }
        None
    }

    fn get_parameters(&self, node: Node, content: &str) -> Vec<String> {
        let mut params = Vec::new();

        if let Some(params_node) = node.child_by_field_name("parameters") {
            for i in 0..params_node.child_count() {
                if let Some(param) = params_node.child(i) {
                    match param.kind() {
                        "parameter_declaration" => {
                            let type_node = param.child_by_field_name("type");
                            let name_node = param.child(param.child_count().saturating_sub(1));

                            if let Some(name) = self.get_node_text(name_node, content) {
                                params.push(name);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }

        params
    }

    fn get_call_target(&self, node: Node, content: &str) -> Option<String> {
        match node.kind() {
            "identifier" => self.get_node_text(Some(node), content),
            "field_expression" => {
                if let Some(field) = node.child_by_field_name("field") {
                    if let Some(expr) = node.child_by_field_name("expression") {
                        if let Some(obj) = self.get_call_target(expr, content) {
                            if let Some(field_name) = self.get_node_text(Some(field), content) {
                                return Some(format!("{}.{}", obj, field_name));
                            }
                        }
                    }
                }
                None
            }
            _ => None,
        }
    }

    fn find_parent_function(&self, node: Node, content: &str) -> Option<String> {
        let mut current = node;
        loop {
            if let Some(parent) = current.parent() {
                if parent.kind() == "function_definition" {
                    return self
                        .get_function_name(parent.child_by_field_name("declarator"), content);
                }
                current = parent;
            } else {
                return None;
            }
        }
    }
}
