use super::TreeSitterExtractor;
use crate::code_analyzer::{CallEdge, ClassDef, FunctionDef, ImportEdge};
use tree_sitter::{Node, Parser, Tree};
use tree_sitter_java::LANGUAGE;

pub struct JavaExtractor;

impl TreeSitterExtractor for JavaExtractor {
    fn language_name(&self) -> &'static str {
        "java"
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

impl JavaExtractor {
    fn walk_and_extract_functions(
        &self,
        node: Node,
        content: &str,
        file_path: &str,
        functions: &mut Vec<FunctionDef>,
    ) {
        if node.kind() == "method_declaration" {
            let name = self.get_node_text(node.child_by_field_name("name"), content);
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
        match node.kind() {
            "class_declaration" | "interface_declaration" | "enum_declaration" => {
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
            _ => {}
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
        if node.kind() == "method_invocation" {
            let name_node = node
                .child_by_field_name("name")
                .or_else(|| node.named_child(node.named_child_count().saturating_sub(1)));
            if let Some(name) = self.get_node_text(name_node, content) {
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
        if node.kind() == "import_declaration" {
            if let Some(scoped_identifier) = node.child_by_field_name("scoped_identifier") {
                let module = self.get_node_text(Some(scoped_identifier), content);
                if let Some(name) = module {
                    let symbol = name.split('.').last().unwrap_or(&name).to_string();
                    imports.push(ImportEdge {
                        from: file_path.to_string(),
                        to: name,
                        symbol,
                    });
                }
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

    fn get_parameters(&self, node: Node, content: &str) -> Vec<String> {
        let mut params = Vec::new();

        if let Some(params_node) = node.child_by_field_name("parameters") {
            for i in 0..params_node.child_count() {
                if let Some(param) = params_node.child(i) {
                    if param.kind() == "formal_parameter" {
                        if let Some(name_node) = param.child_by_field_name("name") {
                            if let Some(name) = self.get_node_text(Some(name_node), content) {
                                params.push(name);
                            }
                        }
                    }
                }
            }
        }

        params
    }

    fn find_parent_function(&self, node: Node, content: &str) -> Option<String> {
        let mut current = node;
        loop {
            if let Some(parent) = current.parent() {
                if parent.kind() == "method_declaration" {
                    return self.get_node_text(parent.child_by_field_name("name"), content);
                }
                current = parent;
            } else {
                return None;
            }
        }
    }
}
