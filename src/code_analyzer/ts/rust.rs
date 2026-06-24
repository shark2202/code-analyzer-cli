use super::TreeSitterExtractor;
use crate::code_analyzer::{CallEdge, ClassDef, FunctionDef, ImportEdge};
use tree_sitter::{Node, Parser, Tree};
use tree_sitter_rust::LANGUAGE;

pub struct RustExtractor;

impl TreeSitterExtractor for RustExtractor {
    fn language_name(&self) -> &'static str {
        "rust"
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
        _functions: &[FunctionDef],
    ) -> Vec<CallEdge> {
        let mut calls = Vec::new();
        let mut seen = std::collections::HashSet::new();
        self.walk_and_extract_calls(tree.root_node(), content, file_path, &mut calls, &mut seen);
        calls
    }

    fn extract_imports(&self, tree: &Tree, content: &str, file_path: &str) -> Vec<ImportEdge> {
        let mut imports = Vec::new();
        self.walk_and_extract_imports(tree.root_node(), content, file_path, &mut imports);
        imports
    }
}

impl RustExtractor {
    fn walk_and_extract_functions(
        &self,
        node: Node,
        content: &str,
        file_path: &str,
        functions: &mut Vec<FunctionDef>,
    ) {
        if node.kind() == "function_item" {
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
            "struct_item" | "enum_item" | "trait_item" | "impl_item" => {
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
        calls: &mut Vec<CallEdge>,
        seen: &mut std::collections::HashSet<String>,
    ) {
        if let Some((name, edge_type)) = self.extract_call_name(node, content) {
            let caller_func = self.find_parent_function(node, content);

            let from = caller_func
                .map(|f| format!("{}::{}", file_path, f))
                .unwrap_or_else(|| format!("{}::<top>", file_path));
            let to = format!("{}::{}", file_path, name);
            let key = format!("{}->{}:{}", from, to, edge_type);

            if !seen.contains(&key) {
                seen.insert(key);
                calls.push(CallEdge {
                    from,
                    to,
                    edge_type,
                    line: Some(node.start_position().row + 1),
                    col: Some(node.start_position().column),
                });
            }
        }

        for i in 0..node.child_count() {
            if let Some(child) = node.child(i) {
                self.walk_and_extract_calls(child, content, file_path, calls, seen);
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
        if node.kind() == "use_declaration" {
            let path = self.get_use_path(node, content);

            if let Some(module) = path {
                let source = self.get_node_text(Some(node), content).unwrap_or_default();
                let is_glob = source.contains("::*") || source.contains(":: *");
                let symbol = if is_glob {
                    "*".to_string()
                } else {
                    module.split("::").last().unwrap_or(&module).to_string()
                };

                imports.push(ImportEdge {
                    from: file_path.to_string(),
                    to: module,
                    symbol,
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

    fn get_parameters(&self, node: Node, content: &str) -> Vec<String> {
        let mut params = Vec::new();

        if let Some(params_node) = node.child_by_field_name("parameters") {
            for i in 0..params_node.child_count() {
                if let Some(param) = params_node.child(i) {
                    match param.kind() {
                        "self_parameter" => {
                            params.push("self".to_string());
                        }
                        "parameter" => {
                            if let Some(pat) = param.child_by_field_name("pat") {
                                if let Some(name) = self.get_node_text(Some(pat), content) {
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
            "identifier" => self.get_node_text(Some(node), content),
            "path_expression" => self
                .get_node_text(Some(node), content)
                .map(|s| s.trim().to_string()),
            "scoped_identifier" => self
                .get_node_text(Some(node), content)
                .map(|s| s.trim().to_string()),
            "field_expression" => self.get_field_call_target(node, content),
            _ => None,
        }
    }

    fn extract_call_name(&self, node: Node, content: &str) -> Option<(String, String)> {
        match node.kind() {
            "call_expression" => {
                let func_node = node.child_by_field_name("function")?;
                let edge_type = if func_node.kind() == "field_expression" {
                    "method"
                } else {
                    "direct"
                };
                self.get_call_target(func_node, content)
                    .map(|name| (name, edge_type.to_string()))
            }
            "method_call_expression" => self
                .get_method_call_target(node, content)
                .map(|name| (name, "method".to_string())),
            "macro_invocation" => self
                .get_node_text(node.child_by_field_name("macro"), content)
                .map(|name| (name, "macro".to_string())),
            _ => None,
        }
    }

    fn get_use_path(&self, node: Node, content: &str) -> Option<String> {
        let mut parts = Vec::new();

        fn collect_path(node: Node, content: &str, parts: &mut Vec<String>) {
            match node.kind() {
                "identifier" | "crate" | "self" | "super" => {
                    if let Some(text) = node.utf8_text(content.as_bytes()).ok() {
                        let text = text.trim();
                        if !text.is_empty() && text != "use" {
                            parts.push(text.to_string());
                        }
                    }
                }
                _ => {
                    for i in 0..node.child_count() {
                        if let Some(child) = node.child(i) {
                            collect_path(child, content, parts);
                        }
                    }
                }
            }
        }

        collect_path(node, content, &mut parts);

        if parts.is_empty() {
            None
        } else {
            Some(parts.join("::"))
        }
    }

    fn find_parent_function(&self, node: Node, content: &str) -> Option<String> {
        let mut current = node;
        loop {
            if let Some(parent) = current.parent() {
                if parent.kind() == "function_item" {
                    return self.get_node_text(parent.child_by_field_name("name"), content);
                }
                current = parent;
            } else {
                return None;
            }
        }
    }

    fn get_field_call_target(&self, node: Node, content: &str) -> Option<String> {
        let field = self.get_node_text(node.child_by_field_name("field"), content)?;
        let receiver = self.get_node_text(node.child_by_field_name("value"), content);
        Some(self.format_method_target(node, content, receiver.as_deref(), &field))
    }

    fn get_method_call_target(&self, node: Node, content: &str) -> Option<String> {
        let name = self.get_node_text(node.child_by_field_name("name"), content)?;
        let receiver = self.get_node_text(node.child_by_field_name("receiver"), content);
        Some(self.format_method_target(node, content, receiver.as_deref(), &name))
    }

    fn format_method_target(
        &self,
        node: Node,
        content: &str,
        receiver: Option<&str>,
        method: &str,
    ) -> String {
        let Some(receiver) = receiver.map(str::trim).filter(|value| !value.is_empty()) else {
            return method.to_string();
        };

        let receiver_head = receiver.split('.').next().unwrap_or(receiver);
        if is_identifier(receiver_head) {
            if let Some(receiver_type) = self.find_variable_type(node, content, receiver_head) {
                return format!("{receiver_type}::{method}");
            }
        }

        format!("{receiver}::{method}")
    }

    fn find_variable_type(&self, node: Node, content: &str, variable: &str) -> Option<String> {
        let function = self.find_parent_function_node(node)?;
        self.find_parameter_type(function, content, variable)
            .or_else(|| self.find_let_binding_type(function, content, variable))
    }

    fn find_parent_function_node<'a>(&self, node: Node<'a>) -> Option<Node<'a>> {
        let mut current = node;
        loop {
            let parent = current.parent()?;
            if parent.kind() == "function_item" {
                return Some(parent);
            }
            current = parent;
        }
    }

    fn find_parameter_type(&self, function: Node, content: &str, variable: &str) -> Option<String> {
        let params_node = function.child_by_field_name("parameters")?;
        for i in 0..params_node.child_count() {
            let Some(param) = params_node.child(i) else {
                continue;
            };
            if param.kind() != "parameter" {
                continue;
            }
            if let Some((name, type_name)) = self.parse_parameter_text(param, content) {
                if name == variable {
                    return Some(type_name);
                }
            }
        }
        None
    }

    fn parse_parameter_text(&self, param: Node, content: &str) -> Option<(String, String)> {
        let text = self.get_node_text(Some(param), content)?;
        let (pattern, type_name) = text.split_once(':')?;
        let name = pattern
            .trim()
            .trim_start_matches("mut ")
            .trim_start_matches('&')
            .trim_start_matches("mut ")
            .trim()
            .to_string();
        let type_name = type_name.trim().to_string();
        if name.is_empty() || type_name.is_empty() {
            None
        } else {
            Some((name, type_name))
        }
    }

    fn find_let_binding_type(
        &self,
        function: Node,
        content: &str,
        variable: &str,
    ) -> Option<String> {
        let mut stack = vec![function];
        while let Some(node) = stack.pop() {
            if node.kind() == "let_declaration" {
                let pattern = self.get_node_text(node.child_by_field_name("pattern"), content);
                if pattern.as_deref().map(str::trim) == Some(variable) {
                    if let Some(type_node) = node.child_by_field_name("type") {
                        return self
                            .get_node_text(Some(type_node), content)
                            .map(|value| value.trim().to_string());
                    }
                }
            }

            for i in 0..node.child_count() {
                if let Some(child) = node.child(i) {
                    stack.push(child);
                }
            }
        }
        None
    }
}

fn is_identifier(value: &str) -> bool {
    let mut chars = value.chars();
    match chars.next() {
        Some(first) if first == '_' || first.is_ascii_alphabetic() => {}
        _ => return false,
    }
    chars.all(|ch| ch == '_' || ch.is_ascii_alphanumeric())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::code_analyzer::ts::TreeSitterExtractor;

    #[test]
    fn extracts_external_method_macro_and_associated_calls() {
        let content = r#"
pub async fn session_new(app: tauri::AppHandle) -> Result<String, String> {
    tracing::info!("new");
    let state = get_state();
    let tree = state.session_manager.lock().await.get_tree().await;
    let navigator = zeta_ai_core::session::tree::TreeNavigator::new(&tree);
    let prompt = mode_system_prompt("build", true);
    app.emit("done", prompt).ok();
    Ok(navigator.current().to_string())
}
"#;
        let extractor = RustExtractor;
        let tree = extractor.parse(content);
        let functions = extractor.extract_functions(&tree, content, "session.rs");
        let calls = extractor.extract_calls(&tree, content, "session.rs", &functions);
        let edges = calls
            .iter()
            .map(|edge| {
                (
                    edge.from.as_str(),
                    edge.to.as_str(),
                    edge.edge_type.as_str(),
                )
            })
            .collect::<Vec<_>>();

        assert!(
            edges
                .iter()
                .any(|(_, to, kind)| *to == "session.rs::get_state" && *kind == "direct"),
            "{edges:?}"
        );
        assert!(
            edges
                .iter()
                .any(|(_, to, kind)| *to == "session.rs::mode_system_prompt" && *kind == "direct"),
            "{edges:?}"
        );
        assert!(
            edges
                .iter()
                .any(|(_, to, kind)| to.ends_with("TreeNavigator::new") && *kind == "direct"),
            "{edges:?}"
        );
        assert!(
            edges
                .iter()
                .any(|(_, to, kind)| *to == "session.rs::tauri::AppHandle::emit"
                    && *kind == "method"),
            "{edges:?}"
        );
        assert!(
            edges
                .iter()
                .any(|(_, to, kind)| to.ends_with("tracing::info") && *kind == "macro"),
            "{edges:?}"
        );
        assert!(edges
            .iter()
            .all(|(from, _, _)| *from == "session.rs::session_new"));
    }

    #[test]
    fn qualifies_method_calls_with_local_types_when_available() {
        let content = r#"
fn render(mut message: ChatMessageForGui, app: tauri::AppHandle) {
    let info: SessionInfo = load();
    message.content.push_str("done");
    info.name.to_string();
    app.emit("changed", ());
}
"#;
        let extractor = RustExtractor;
        let tree = extractor.parse(content);
        let functions = extractor.extract_functions(&tree, content, "session.rs");
        let calls = extractor.extract_calls(&tree, content, "session.rs", &functions);
        let targets = calls
            .iter()
            .map(|edge| edge.to.as_str())
            .collect::<Vec<_>>();

        assert!(
            targets.contains(&"session.rs::ChatMessageForGui::push_str"),
            "{targets:?}"
        );
        assert!(
            targets.contains(&"session.rs::SessionInfo::to_string"),
            "{targets:?}"
        );
        assert!(
            targets.contains(&"session.rs::tauri::AppHandle::emit"),
            "{targets:?}"
        );
    }
}
