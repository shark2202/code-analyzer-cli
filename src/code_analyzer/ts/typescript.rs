use super::TreeSitterExtractor;
use crate::code_analyzer::{CallEdge, ClassDef, FunctionDef, ImportEdge};
use tree_sitter::{Node, Parser, Tree};
use tree_sitter_typescript::LANGUAGE_TYPESCRIPT;

pub struct TypeScriptExtractor;

impl TreeSitterExtractor for TypeScriptExtractor {
    fn language_name(&self) -> &'static str {
        "typescript"
    }

    fn parse(&self, content: &str) -> Tree {
        let mut parser = Parser::new();
        parser.set_language(&LANGUAGE_TYPESCRIPT.into()).unwrap();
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

impl TypeScriptExtractor {
    fn walk_and_extract_functions(
        &self,
        node: Node,
        content: &str,
        file_path: &str,
        functions: &mut Vec<FunctionDef>,
    ) {
        match node.kind() {
            "function_declaration" => {
                let name = self.get_node_text(node.child_by_field_name("name"), content);
                let params = self.get_params(node, content);
                let line = node.start_position().row + 1;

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
            }
            "method_definition" | "public_field_definition" => {
                let name = self.get_node_text(node.child_by_field_name("name"), content);
                let params = self.get_params(node, content);
                let line = node.start_position().row + 1;

                if let Some(name) = name {
                    // Check if this is a method (has parameters) or just a field
                    if node.kind() == "method_definition" || !params.is_empty() {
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
                }
            }
            "arrow_function" => {
                // Anonymous arrow functions - try to find variable declarator
                if let Some(parent) = node.parent() {
                    if parent.kind() == "variable_declarator" {
                        if let Some(name_node) = parent.child_by_field_name("name") {
                            let name = self.get_node_text(Some(name_node), content);
                            let params = self.get_params(node, content);
                            let line = node.start_position().row + 1;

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
                        }
                    }
                }
            }
            "function_signature" => {
                // TypeScript function signature in interface
                let name = self.get_node_text(node.child_by_field_name("name"), content);
                let params = self.get_params(node, content);
                let line = node.start_position().row + 1;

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
            }
            _ => {}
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
            "class_declaration" => {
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
            }
            "interface_declaration" => {
                let name = self.get_node_text(node.child_by_field_name("name"), content);
                let line = node.start_position().row + 1;

                let methods = self.extract_interface_methods(node, content);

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
            }
            "enum_declaration" => {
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
            "type_alias_declaration" => {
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
        if node.kind() == "call_expression" {
            if let Some(func_node) = node.child_by_field_name("function") {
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
        if node.kind() == "import_statement" {
            if let Some(text) = self.get_node_text(Some(node), content) {
                imports.extend(parse_js_import_statement(file_path, &text));
            }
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

    fn get_params(&self, node: Node, content: &str) -> Vec<String> {
        let mut params = Vec::new();

        if let Some(params_node) = node.child_by_field_name("parameters") {
            for i in 0..params_node.child_count() {
                if let Some(param) = params_node.child(i) {
                    match param.kind() {
                        "identifier" | "type_identifier" => {
                            if let Some(name) = self.get_node_text(Some(param), content) {
                                params.push(name);
                            }
                        }
                        "required_parameter" | "optional_parameter" => {
                            // TypeScript parameter with type annotation
                            if let Some(pattern) = param.child_by_field_name("pattern") {
                                if let Some(name) = self.get_node_text(Some(pattern), content) {
                                    params.push(name);
                                }
                            } else if let Some(name) = param
                                .child_by_field_name("name")
                                .and_then(|n| self.get_node_text(Some(n), content))
                            {
                                params.push(name);
                            }
                        }
                        "rest_parameter" => {
                            if let Some(name_node) = param.child_by_field_name("name") {
                                if let Some(name) = self.get_node_text(Some(name_node), content) {
                                    params.push(format!("...{}", name));
                                }
                            }
                        }
                        "spread_element" => {
                            if let Some(inner) = param.child(1) {
                                if let Some(name) = self.get_node_text(Some(inner), content) {
                                    params.push(format!("...{}", name));
                                }
                            }
                        }
                        "assignment_pattern" => {
                            if let Some(left) = param.child(0) {
                                if let Some(name) = self.get_node_text(Some(left), content) {
                                    params.push(name);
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
            "identifier" | "type_identifier" => self.get_node_text(Some(node), content),
            "member_expression" => {
                let property = self.get_node_text(node.child_by_field_name("property"), content);
                if let Some(obj_node) = node.child_by_field_name("object") {
                    if let Some(obj) = self.get_call_target(obj_node, content) {
                        if let Some(prop) = property {
                            return Some(format!("{}.{}", obj, prop));
                        }
                    }
                }
                None
            }
            _ => None,
        }
    }

    fn extract_class_methods(&self, class_node: Node, content: &str) -> Vec<String> {
        let mut methods = Vec::new();

        for i in 0..class_node.child_count() {
            if let Some(child) = class_node.child(i) {
                if child.kind() == "class_body" {
                    for j in 0..child.child_count() {
                        if let Some(method) = child.child(j) {
                            match method.kind() {
                                "method_definition" | "public_field_definition" => {
                                    if let Some(name) = self
                                        .get_node_text(method.child_by_field_name("name"), content)
                                    {
                                        methods.push(name);
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
        }

        methods
    }

    fn extract_interface_methods(&self, interface_node: Node, content: &str) -> Vec<String> {
        let mut methods = Vec::new();

        for i in 0..interface_node.child_count() {
            if let Some(child) = interface_node.child(i) {
                if child.kind() == "interface_body" {
                    for j in 0..child.child_count() {
                        if let Some(method) = child.child(j) {
                            if method.kind() == "function_signature"
                                || method.kind() == "property_signature"
                            {
                                if let Some(name) =
                                    self.get_node_text(method.child_by_field_name("name"), content)
                                {
                                    methods.push(name);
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
                match parent.kind() {
                    "function_declaration"
                    | "method_definition"
                    | "arrow_function"
                    | "function_signature" => {
                        return self.get_node_text(parent.child_by_field_name("name"), content);
                    }
                    "variable_declarator" => {
                        // Arrow function assigned to variable
                        if let Some(name_node) = parent.child_by_field_name("name") {
                            return self.get_node_text(Some(name_node), content);
                        }
                    }
                    _ => current = parent,
                }
            } else {
                return None;
            }
        }
    }
}

fn parse_js_import_statement(file_path: &str, text: &str) -> Vec<ImportEdge> {
    let Some(module) = extract_import_source(text) else {
        return Vec::new();
    };

    let mut symbols = Vec::new();
    if let (Some(start), Some(end)) = (text.find('{'), text.find('}')) {
        if start < end {
            symbols.extend(text[start + 1..end].split(',').filter_map(|part| {
                let name = part.trim().split_whitespace().last().unwrap_or("").trim();
                (!name.is_empty()).then(|| name.to_string())
            }));
        }
    }

    if symbols.is_empty() {
        let before_from = text.split(" from ").next().unwrap_or(text);
        let default_name = before_from.trim_start_matches("import").trim();
        if !default_name.is_empty() && !default_name.starts_with('{') {
            symbols.push(
                default_name
                    .split(',')
                    .next()
                    .unwrap_or(default_name)
                    .trim()
                    .to_string(),
            );
        }
    }

    symbols
        .into_iter()
        .filter(|symbol| !symbol.is_empty())
        .map(|symbol| ImportEdge {
            from: file_path.to_string(),
            to: module.clone(),
            symbol,
        })
        .collect()
}

fn extract_import_source(text: &str) -> Option<String> {
    let source_part = text
        .split(" from ")
        .nth(1)
        .or_else(|| text.trim().strip_prefix("import "))?;
    let source_part = source_part.trim().trim_end_matches(';').trim();
    let quote = source_part.chars().find(|ch| *ch == '"' || *ch == '\'')?;
    let start = source_part.find(quote)? + 1;
    let end = source_part[start..].find(quote)? + start;
    Some(source_part[start..end].to_string())
}
