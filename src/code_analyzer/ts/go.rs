use super::TreeSitterExtractor;
use crate::code_analyzer::{CallEdge, ClassDef, FunctionDef, ImportEdge};
use tree_sitter::{Node, Parser, Tree};
use tree_sitter_go::LANGUAGE;

pub struct GoExtractor;

impl TreeSitterExtractor for GoExtractor {
    fn language_name(&self) -> &'static str {
        "go"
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
        self.extract_imports_from_text(content, file_path, &mut imports);
        imports.sort_by(|a, b| {
            a.from
                .cmp(&b.from)
                .then(a.to.cmp(&b.to))
                .then(a.symbol.cmp(&b.symbol))
        });
        imports.dedup_by(|a, b| a.from == b.from && a.to == b.to && a.symbol == b.symbol);
        imports
    }
}

impl GoExtractor {
    fn walk_and_extract_functions(
        &self,
        node: Node,
        content: &str,
        file_path: &str,
        functions: &mut Vec<FunctionDef>,
    ) {
        if node.kind() == "function_declaration" || node.kind() == "method_declaration" {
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
        if node.kind() == "type_declaration" {
            for i in 0..node.child_count() {
                if let Some(spec) = node.child(i) {
                    if spec.kind() == "struct_type" {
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
                    } else if spec.kind() == "interface_type" {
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
            if let Some(func_node) = node
                .child_by_field_name("function")
                .or_else(|| node.named_child(0))
            {
                let func_name = self.get_call_target(func_node, content);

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
            if let Some(import_spec) = node.child_by_field_name("specs") {
                if let Some(import_spec_inner) = import_spec.child(0) {
                    if let Some(module) = self.get_node_text(Some(import_spec_inner), content) {
                        let clean_module = module.trim_matches('"').trim_matches('\'');
                        let symbol = clean_module
                            .split('/')
                            .last()
                            .unwrap_or(clean_module)
                            .to_string();

                        imports.push(ImportEdge {
                            from: file_path.to_string(),
                            to: clean_module.to_string(),
                            symbol,
                        });
                    }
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

    fn extract_imports_from_text(
        &self,
        content: &str,
        file_path: &str,
        imports: &mut Vec<ImportEdge>,
    ) {
        let single_import = regex::Regex::new(
            r#"(?m)^\s*import\s+(?:(?P<alias>[._A-Za-z]\w*)\s+)?"(?P<module>[^"]+)""#,
        )
        .unwrap();
        for cap in single_import.captures_iter(content) {
            let module = cap.name("module").map(|m| m.as_str()).unwrap_or("");
            let alias = cap.name("alias").map(|m| m.as_str());
            push_go_import(imports, file_path, module, alias);
        }

        let block_import = regex::Regex::new(r#"(?s)import\s*\((?P<body>.*?)\)"#).unwrap();
        let block_item =
            regex::Regex::new(r#"(?m)^\s*(?:(?P<alias>[._A-Za-z]\w*)\s+)?"(?P<module>[^"]+)""#)
                .unwrap();
        for block in block_import.captures_iter(content) {
            let body = block.name("body").map(|m| m.as_str()).unwrap_or("");
            for cap in block_item.captures_iter(body) {
                let module = cap.name("module").map(|m| m.as_str()).unwrap_or("");
                let alias = cap.name("alias").map(|m| m.as_str());
                push_go_import(imports, file_path, module, alias);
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
                    match param.kind() {
                        "parameter_declaration" => {
                            let names = param.child_by_field_name("names");
                            if let Some(names_node) = names {
                                for j in 0..names_node.child_count() {
                                    if let Some(name_node) = names_node.child(j) {
                                        if let Some(name) =
                                            self.get_node_text(Some(name_node), content)
                                        {
                                            params.push(name);
                                        }
                                    }
                                }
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
            "selector_expression" => {
                let field = self.get_node_text(
                    node.child_by_field_name("field")
                        .or_else(|| node.named_child(node.named_child_count().saturating_sub(1))),
                    content,
                );
                if let Some(expr) = node
                    .child_by_field_name("expression")
                    .or_else(|| node.child_by_field_name("operand"))
                    .or_else(|| node.named_child(0))
                {
                    if let Some(obj) = self.get_call_target(expr, content) {
                        if let Some(field_name) = field {
                            return Some(format!("{}.{}", obj, field_name));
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
                if parent.kind() == "function_declaration" || parent.kind() == "method_declaration"
                {
                    return self.get_node_text(parent.child_by_field_name("name"), content);
                }
                current = parent;
            } else {
                return None;
            }
        }
    }
}

fn push_go_import(
    imports: &mut Vec<ImportEdge>,
    file_path: &str,
    module: &str,
    alias: Option<&str>,
) {
    if module.is_empty() {
        return;
    }
    let symbol = alias
        .filter(|alias| *alias != "_" && *alias != ".")
        .map(ToString::to_string)
        .unwrap_or_else(|| module.split('/').last().unwrap_or(module).to_string());
    imports.push(ImportEdge {
        from: file_path.to_string(),
        to: module.to_string(),
        symbol,
    });
}
