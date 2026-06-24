use assert_cmd::Command;
use serde_json::Value;
use std::fs;
use std::path::Path;
use tempfile::TempDir;

fn fixture_project() -> TempDir {
    let dir = tempfile::tempdir().expect("create temp dir");
    fs::create_dir_all(dir.path().join("src")).expect("create src dir");
    fs::write(
        dir.path().join("src").join("main.rs"),
        r#"
fn main() {
    a();
    util::helper();
    services::worker::start();
    start();
}

use crate::services::worker::start;
mod util;
mod services;
mod other;

fn a() {
    b();
}

fn b() {}

#[cfg(test)]
mod tests {
    #[test]
    fn test_b() {
        super::b();
    }
}
"#,
    )
    .expect("write main fixture");
    fs::write(
        dir.path().join("src").join("util.rs"),
        r#"
pub fn helper() {}
"#,
    )
    .expect("write util fixture");
    fs::write(
        dir.path().join("src").join("other.rs"),
        r#"
pub fn start() {}
"#,
    )
    .expect("write other fixture");
    fs::create_dir_all(dir.path().join("src").join("services")).expect("create services dir");
    fs::write(
        dir.path().join("src").join("services").join("mod.rs"),
        r#"
pub mod worker;
"#,
    )
    .expect("write services mod fixture");
    fs::write(
        dir.path().join("src").join("services").join("worker.rs"),
        r#"
pub fn start() {}
"#,
    )
    .expect("write worker fixture");
    dir
}

fn run_json(args: &[&str]) -> Value {
    let assert = Command::cargo_bin("code-analyzer")
        .expect("binary exists")
        .args(args)
        .assert()
        .success();
    let stdout = assert.get_output().stdout.clone();
    serde_json::from_slice(&stdout).expect("stdout is JSON")
}

fn run_text(args: &[&str]) -> String {
    let assert = Command::cargo_bin("code-analyzer")
        .expect("binary exists")
        .args(args)
        .assert()
        .success();
    String::from_utf8(assert.get_output().stdout.clone()).expect("stdout is utf8")
}

fn path_arg(path: &Path) -> String {
    path.to_string_lossy().to_string()
}

fn item_names(value: &Value) -> Vec<String> {
    value["items"]
        .as_array()
        .expect("items is array")
        .iter()
        .filter_map(|item| item["name"].as_str())
        .map(ToString::to_string)
        .collect()
}

#[test]
fn analyze_limits_output_and_reports_truncation() {
    let fixture = fixture_project();
    let root = path_arg(fixture.path());

    let output = run_json(&[
        "analyze",
        &root,
        "--langs",
        "rust",
        "--max-files",
        "1",
        "--max-functions",
        "2",
        "--max-classes",
        "1",
        "--max-calls",
        "1",
    ]);

    let functions = output["output"]["definitions"]["functions"]
        .as_array()
        .expect("functions is array");
    let calls = output["output"]["calls"]["edges"]
        .as_array()
        .expect("calls is array");

    assert_eq!(functions.len(), 2);
    assert_eq!(calls.len(), 1);
    assert_eq!(
        output["truncated"]["functions"].as_str(),
        Some("returned 2 of 7")
    );
    assert_eq!(
        output["truncated"]["calls"].as_str(),
        Some("returned 1 of 6")
    );
}

#[test]
fn library_action_api_resolves_without_cli_process() {
    let fixture = fixture_project();
    let output = code_analyzer::execute_analyzer_action(serde_json::json!({
        "action": "resolve",
        "path": path_arg(fixture.path()),
        "langs": ["rust"],
        "full": true,
        "no_cache": true
    }))
    .expect("library action succeeds");

    let resolved = output["resolved_edges"]
        .as_array()
        .expect("resolved edges is array");
    assert!(resolved.iter().any(|edge| {
        edge["resolved_to"]
            .as_str()
            .unwrap_or_default()
            .replace('\\', "/")
            .ends_with("src/util.rs::helper")
    }));
}

#[test]
fn call_graph_reports_ambiguous_unqualified_roots() {
    let fixture = tempfile::tempdir().expect("create temp dir");
    fs::create_dir_all(fixture.path().join("src")).expect("create src dir");
    fs::write(
        fixture.path().join("src").join("main.rs"),
        r#"
mod util;

fn run() {
    util::helper();
}
"#,
    )
    .expect("write rust main");
    fs::write(
        fixture.path().join("src").join("util.rs"),
        r#"
pub fn helper() {}
"#,
    )
    .expect("write rust util");
    fs::create_dir_all(fixture.path().join("py")).expect("create py dir");
    fs::write(
        fixture.path().join("py").join("app.py"),
        r#"
from util import helper

def run_app():
    helper()
"#,
    )
    .expect("write py app");
    fs::write(
        fixture.path().join("py").join("util.py"),
        r#"
def helper():
    pass
"#,
    )
    .expect("write py util");

    let output = code_analyzer::execute_analyzer_action(serde_json::json!({
        "action": "call_graph",
        "path": path_arg(fixture.path()),
        "symbol": "helper",
        "exact": true,
        "langs": ["rust", "python"],
        "no_cache": true
    }))
    .expect("call graph action succeeds");

    assert_eq!(output["ambiguous"].as_bool(), Some(true));
    assert_eq!(output["symbol"].as_str(), Some("helper"));
    let candidates = output["candidates"]
        .as_array()
        .expect("candidates is array")
        .iter()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>();
    assert!(candidates
        .iter()
        .any(|candidate| candidate.ends_with("src\\main.rs::util::helper")));
    assert!(candidates
        .iter()
        .any(|candidate| candidate.ends_with("py\\app.py::helper")));

    let rust_output = code_analyzer::execute_analyzer_action(serde_json::json!({
        "action": "call_graph",
        "path": path_arg(fixture.path()),
        "symbol": "helper",
        "exact": true,
        "langs": ["rust"],
        "direction": "incoming",
        "no_cache": true
    }))
    .expect("rust call graph action succeeds");
    assert_eq!(rust_output["ambiguous"].as_bool(), None);
    assert!(rust_output["root"]
        .as_str()
        .unwrap_or_default()
        .ends_with("src\\main.rs::util::helper"));
    assert_eq!(rust_output["total_edges"].as_u64(), Some(1));
}

#[test]
fn symbols_finds_rust_functions() {
    let fixture = fixture_project();
    let root = path_arg(fixture.path());

    let output = run_json(&["symbols", &root, "b", "--langs", "rust", "--exact"]);
    let names = item_names(&output);

    assert_eq!(output["total_matches"].as_u64(), Some(1));
    assert_eq!(names, vec!["b"]);
}

#[test]
fn symbols_support_unified_pagination() {
    let fixture = fixture_project();
    let root = path_arg(fixture.path());

    let output = run_json(&[
        "symbols", &root, "--langs", "rust", "--offset", "2", "--limit", "2",
    ]);

    assert_eq!(output["total_matches"].as_u64(), Some(7));
    assert_eq!(output["returned"].as_u64(), Some(2));
    assert_eq!(output["pagination"]["offset"].as_u64(), Some(2));
    assert_eq!(output["pagination"]["limit"].as_u64(), Some(2));
    assert_eq!(output["pagination"]["returned"].as_u64(), Some(2));
    assert_eq!(output["pagination"]["total"].as_u64(), Some(7));
    assert_eq!(output["pagination"]["has_more"].as_bool(), Some(true));
    assert_eq!(output["pagination"]["next_offset"].as_u64(), Some(4));
    assert_eq!(output["items"].as_array().expect("items is array").len(), 2);
}

#[test]
fn library_action_api_supports_pagination() {
    let fixture = fixture_project();
    let output = code_analyzer::execute_analyzer_action(serde_json::json!({
        "action": "symbols",
        "path": path_arg(fixture.path()),
        "langs": ["rust"],
        "offset": 6,
        "limit": 2,
        "no_cache": true
    }))
    .expect("library action succeeds");

    assert_eq!(output["total_matches"].as_u64(), Some(7));
    assert_eq!(output["returned"].as_u64(), Some(1));
    assert_eq!(output["pagination"]["offset"].as_u64(), Some(6));
    assert_eq!(output["pagination"]["limit"].as_u64(), Some(2));
    assert_eq!(output["pagination"]["returned"].as_u64(), Some(1));
    assert_eq!(output["pagination"]["total"].as_u64(), Some(7));
    assert_eq!(output["pagination"]["has_more"].as_bool(), Some(false));
    assert!(output["pagination"].get("next_offset").is_none());
}

#[test]
fn graph_mermaid_contains_expected_call_edge() {
    let fixture = fixture_project();
    let root = path_arg(fixture.path());

    let assert = Command::cargo_bin("code-analyzer")
        .expect("binary exists")
        .args([
            "graph", &root, "--langs", "rust", "--format", "mermaid", "--full",
        ])
        .assert()
        .success();
    let stdout = String::from_utf8(assert.get_output().stdout.clone()).expect("utf8 stdout");

    assert!(stdout.contains("flowchart LR"));
    assert!(stdout.contains("-->|direct|"));
    assert!(stdout.contains("main"));
    assert!(stdout.contains("a"));
}

#[test]
fn graph_json_includes_import_edges_when_requested() {
    let fixture = fixture_project();
    let root = path_arg(fixture.path());

    let output = run_json(&[
        "graph",
        &root,
        "--langs",
        "rust",
        "--format",
        "json",
        "--include-imports",
        "--full",
    ]);

    assert_eq!(output["schema_version"].as_str(), Some("1.0"));
    assert!(output["nodes"].as_array().expect("nodes is array").len() >= 7);
    assert!(output["edges"]
        .as_array()
        .expect("edges is array")
        .iter()
        .any(|edge| edge["kind"].as_str() == Some("import")));
}

#[test]
fn graph_dot_can_be_written_to_file() {
    let fixture = fixture_project();
    let root = path_arg(fixture.path());
    let out = fixture.path().join("graph.dot");
    let out_arg = path_arg(&out);

    let assert = Command::cargo_bin("code-analyzer")
        .expect("binary exists")
        .args([
            "graph", &root, "--langs", "rust", "--format", "dot", "--full", "-f", &out_arg,
        ])
        .assert()
        .success();

    assert!(assert.get_output().stdout.is_empty());
    let dot = fs::read_to_string(out).expect("read dot output");
    assert!(dot.starts_with("digraph code"));
    assert!(dot.contains("->"));
}

#[test]
fn analyze_output_file_writes_json_without_stdout() {
    let fixture = fixture_project();
    let root = path_arg(fixture.path());
    let out = fixture.path().join("analysis").join("code_graph.json");
    let out_arg = path_arg(&out);

    let assert = Command::cargo_bin("code-analyzer")
        .expect("binary exists")
        .args([
            "analyze", &root, "--langs", "rust", "--output", "file", "-f", &out_arg,
        ])
        .assert()
        .success();

    assert!(assert.get_output().stdout.is_empty());
    let json: Value = serde_json::from_str(&fs::read_to_string(out).expect("read analysis output"))
        .expect("analysis output is json");
    assert_eq!(json["schema_version"].as_str(), Some("1.0"));
}

#[test]
fn impact_reports_direct_and_transitive_callers() {
    let fixture = fixture_project();
    let root = path_arg(fixture.path());

    let output = run_json(&[
        "impact", &root, "--symbol", "b", "--langs", "rust", "--exact", "--depth", "2", "--limit",
        "10",
    ]);

    let direct_callers = edges(&output, "direct_callers");
    let transitive_callers = edges(&output, "transitive_callers");
    let affected_files = output["affected_files"]
        .as_array()
        .expect("affected files is array")
        .iter()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>();

    assert!(direct_callers.iter().any(|edge| edge.ends_with("a->b")));
    assert!(transitive_callers
        .iter()
        .any(|edge| edge.ends_with("main->a")));
    assert!(affected_files
        .iter()
        .any(|file| file.ends_with("src/main.rs")));
}

#[test]
fn impact_uses_resolved_edges_for_qualified_symbol_callers() {
    let fixture = fixture_project();
    let root = path_arg(fixture.path());

    let output = run_json(&[
        "impact",
        &root,
        "--symbol",
        "helper",
        "--langs",
        "rust",
        "--exact",
        "--depth",
        "2",
        "--limit",
        "10",
        "--no-cache",
    ]);

    let direct_callers = edges(&output, "direct_callers");
    let affected_files = output["affected_files"]
        .as_array()
        .expect("affected files is array")
        .iter()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>();

    assert!(direct_callers
        .iter()
        .any(|edge| edge.ends_with("main->helper")));
    assert!(affected_files
        .iter()
        .any(|file| file.ends_with("src/main.rs")));
    assert!(affected_files
        .iter()
        .any(|file| file.ends_with("src/util.rs")));
}

#[test]
fn map_reports_orientation_sections() {
    let fixture = fixture_project();
    let root = path_arg(fixture.path());

    let output = run_json(&["map", &root, "--langs", "rust", "--limit", "10"]);

    assert_eq!(output["summary"]["total_files"].as_u64(), Some(5));
    assert_eq!(output["summary"]["total_functions"].as_u64(), Some(7));
    assert!(output["modules"]
        .as_array()
        .expect("modules is array")
        .iter()
        .any(|module| module["path"].as_str() == Some("src")));
    let entrypoints = output["entrypoints"]
        .as_array()
        .expect("entrypoints is array");
    assert!(entrypoints
        .iter()
        .any(|symbol| symbol["name"].as_str() == Some("main")));
    assert!(entrypoints.iter().any(|symbol| {
        symbol["name"].as_str() == Some("start")
            && symbol["file"]
                .as_str()
                .unwrap_or_default()
                .replace('\\', "/")
                .ends_with("src/services/worker.rs")
    }));
    assert!(output["core_symbols"]
        .as_array()
        .expect("core symbols is array")
        .iter()
        .any(|symbol| symbol["name"].as_str() == Some("a")));
    assert!(output["hotspot_files"]
        .as_array()
        .expect("hotspot files is array")
        .iter()
        .any(|file| file["file"].as_str() == Some("src/main.rs")));
}

#[test]
fn resolve_maps_cross_file_call_to_definition() {
    let fixture = fixture_project();
    let root = path_arg(fixture.path());

    let output = run_json(&["resolve", &root, "--langs", "rust", "--full"]);
    let resolved = output["resolved_edges"]
        .as_array()
        .expect("resolved edges is array");

    assert!(resolved.iter().any(|edge| {
        edge["original_to"]
            .as_str()
            .unwrap_or_default()
            .ends_with("util::helper")
            && edge["resolved_to"]
                .as_str()
                .unwrap_or_default()
                .replace('\\', "/")
                .ends_with("src/util.rs::helper")
            && edge["resolution"].as_str() == Some("path_suffix")
    }));
    assert!(resolved.iter().any(|edge| {
        edge["original_to"]
            .as_str()
            .unwrap_or_default()
            .ends_with("super::b")
            && edge["resolved_to"]
                .as_str()
                .unwrap_or_default()
                .replace('\\', "/")
                .ends_with("src/main.rs::b")
            && edge["confidence"].as_str() == Some("high")
    }));
    assert!(resolved.iter().any(|edge| {
        edge["original_to"]
            .as_str()
            .unwrap_or_default()
            .ends_with("services::worker::start")
            && edge["resolved_to"]
                .as_str()
                .unwrap_or_default()
                .replace('\\', "/")
                .ends_with("src/services/worker.rs::start")
    }));
    assert!(resolved.iter().any(|edge| {
        edge["original_to"]
            .as_str()
            .unwrap_or_default()
            .ends_with("src\\main.rs::start")
            && edge["resolved_to"]
                .as_str()
                .unwrap_or_default()
                .replace('\\', "/")
                .ends_with("src/services/worker.rs::start")
            && edge["resolution"].as_str() == Some("imported_symbol")
    }));
}

#[test]
fn resolver_maps_rust_glob_import_to_definition() {
    let fixture = tempfile::tempdir().expect("create temp dir");
    fs::create_dir_all(fixture.path().join("src").join("services")).expect("create services dir");
    fs::write(
        fixture.path().join("src").join("main.rs"),
        r#"
mod services;

use crate::services::works::*;

fn run() {
    start();
}
"#,
    )
    .expect("write main fixture");
    fs::write(
        fixture.path().join("src").join("services").join("mod.rs"),
        r#"
pub mod works;
"#,
    )
    .expect("write services mod fixture");
    fs::write(
        fixture.path().join("src").join("services").join("works.rs"),
        r#"
pub fn start() {}
"#,
    )
    .expect("write works fixture");

    let root = path_arg(fixture.path());
    let output = run_json(&["resolve", &root, "--langs", "rust", "--full", "--no-cache"]);
    let resolved = output["resolved_edges"]
        .as_array()
        .expect("resolved edges is array");

    assert!(resolved.iter().any(|edge| {
        edge["original_to"]
            .as_str()
            .unwrap_or_default()
            .ends_with("src\\main.rs::start")
            && edge["resolved_to"]
                .as_str()
                .unwrap_or_default()
                .replace('\\', "/")
                .ends_with("src/services/works.rs::start")
            && edge["resolution"].as_str() == Some("imported_symbol")
            && edge["confidence"].as_str() == Some("high")
    }));
}

#[test]
fn resolver_uses_rust_imported_module_before_unique_name() {
    let fixture = tempfile::tempdir().expect("create temp dir");
    fs::create_dir_all(fixture.path().join("src").join("services")).expect("create services dir");
    fs::write(
        fixture.path().join("src").join("main.rs"),
        r#"
mod services;

use crate::services::works;

fn run() {
    start();
}
"#,
    )
    .expect("write main fixture");
    fs::write(
        fixture.path().join("src").join("services").join("mod.rs"),
        r#"
pub mod works;
"#,
    )
    .expect("write services mod fixture");
    fs::write(
        fixture.path().join("src").join("services").join("works.rs"),
        r#"
pub fn start() {}
"#,
    )
    .expect("write works fixture");

    let root = path_arg(fixture.path());
    let output = run_json(&["resolve", &root, "--langs", "rust", "--full", "--no-cache"]);
    let resolved = output["resolved_edges"]
        .as_array()
        .expect("resolved edges is array");

    assert!(resolved.iter().any(|edge| {
        edge["original_to"]
            .as_str()
            .unwrap_or_default()
            .ends_with("src\\main.rs::start")
            && edge["resolved_to"]
                .as_str()
                .unwrap_or_default()
                .replace('\\', "/")
                .ends_with("src/services/works.rs::start")
            && edge["resolution"].as_str() == Some("imported_symbol")
            && edge["confidence"].as_str() == Some("high")
    }));
}

#[test]
fn context_recommends_matching_symbols_and_files() {
    let fixture = fixture_project();
    let root = path_arg(fixture.path());

    let output = run_json(&[
        "context", &root, "helper", "--langs", "rust", "--limit", "5",
    ]);

    assert_eq!(output["query"].as_str(), Some("helper"));
    assert!(output["recommended_symbols"]
        .as_array()
        .expect("recommended symbols is array")
        .iter()
        .any(|symbol| symbol["name"].as_str() == Some("helper")));
    assert!(output["recommended_files"]
        .as_array()
        .expect("recommended files is array")
        .iter()
        .any(|file| file["file"].as_str() == Some("src/util.rs")));
}

#[test]
fn context_recommends_files_from_related_call_edges() {
    let fixture = fixture_project();
    let root = path_arg(fixture.path());

    let output = run_json(&[
        "context", &root, "helper", "--langs", "rust", "--limit", "5",
    ]);

    let recommended_files = output["recommended_files"]
        .as_array()
        .expect("recommended files is array");
    assert!(recommended_files
        .iter()
        .any(|file| file["file"].as_str() == Some("src/util.rs")));
    assert!(
        recommended_files.iter().any(|file| {
            file["file"].as_str() == Some("src/main.rs")
                && file["reasons"]
                    .as_array()
                    .expect("reasons is array")
                    .iter()
                    .any(|reason| {
                        reason
                            .as_str()
                            .unwrap_or_default()
                            .contains("related caller")
                    })
        }),
        "context should recommend caller files from matching call edges"
    );
}

#[test]
fn review_reports_risk_for_changed_file() {
    let fixture = fixture_project();
    let root = path_arg(fixture.path());

    let output = run_json(&[
        "review",
        &root,
        "--file",
        "src/main.rs",
        "--langs",
        "rust",
        "--limit",
        "5",
    ]);

    assert!(output["changed_files"]
        .as_array()
        .expect("changed files is array")
        .iter()
        .any(|file| file.as_str() == Some("src/main.rs")));
    assert!(output["changed_roots"]
        .as_array()
        .expect("changed roots is array")
        .iter()
        .any(|root| root["name"].as_str() == Some("main")));
    assert!(output["risk"]["level"].as_str().is_some());
    assert!(
        output["resolver_summary"]["total_calls"]
            .as_u64()
            .unwrap_or_default()
            > 0
    );
}

#[test]
fn review_supports_sarif_and_fail_on_threshold() {
    let fixture = fixture_project();
    let root = path_arg(fixture.path());

    let sarif = run_json(&[
        "review",
        &root,
        "--file",
        "src/main.rs",
        "--langs",
        "rust",
        "--format",
        "sarif",
    ]);
    assert_eq!(sarif["version"].as_str(), Some("2.1.0"));
    assert_eq!(
        sarif["runs"][0]["results"][0]["ruleId"].as_str(),
        Some("code-analyzer.review-risk")
    );

    Command::cargo_bin("code-analyzer")
        .expect("binary exists")
        .args([
            "review",
            &root,
            "--file",
            "src/main.rs",
            "--langs",
            "rust",
            "--fail-on",
            "low",
        ])
        .assert()
        .failure();

    Command::cargo_bin("code-analyzer")
        .expect("binary exists")
        .args([
            "review",
            &root,
            "--file",
            "src/main.rs",
            "--langs",
            "rust",
            "--fail-on",
            "high",
        ])
        .assert()
        .success();
}

#[test]
fn report_outputs_markdown_sections() {
    let fixture = fixture_project();
    let root = path_arg(fixture.path());

    let assert = Command::cargo_bin("code-analyzer")
        .expect("binary exists")
        .args(["report", &root, "--langs", "rust", "--limit", "5"])
        .assert()
        .success();
    let stdout = String::from_utf8(assert.get_output().stdout.clone()).expect("utf8 stdout");

    assert!(stdout.contains("# Codebase Report"));
    assert!(stdout.contains("## Summary"));
    assert!(stdout.contains("## Modules"));
    assert!(stdout.contains("## Core Symbols"));
}

#[test]
fn report_supports_html_output() {
    let fixture = fixture_project();
    let root = path_arg(fixture.path());

    let stdout = run_text(&["report", &root, "--langs", "rust", "--format", "html"]);

    assert!(stdout.contains("<!doctype html>"));
    assert!(stdout.contains("<h1>Codebase Report</h1>"));
    assert!(stdout.contains("<h2>Modules</h2>"));
}

#[test]
fn impact_map_and_review_support_markdown_output() {
    let fixture = fixture_project();
    let root = path_arg(fixture.path());

    let impact = run_text(&[
        "impact", &root, "--symbol", "b", "--langs", "rust", "--format", "markdown",
    ]);
    assert!(impact.contains("# Impact Analysis"));

    let map = run_text(&["map", &root, "--langs", "rust", "--format", "markdown"]);
    assert!(map.contains("# Codebase Map"));

    let review = run_text(&[
        "review",
        &root,
        "--file",
        "src/main.rs",
        "--langs",
        "rust",
        "--format",
        "markdown",
    ]);
    assert!(review.contains("# Review Analysis"));
}

#[test]
fn json_commands_include_schema_version() {
    let fixture = fixture_project();
    let root = path_arg(fixture.path());

    let commands = [
        vec!["analyze", &root, "--langs", "rust"],
        vec!["analyze", &root, "--langs", "rust", "--full"],
        vec!["symbols", &root, "helper", "--langs", "rust"],
        vec!["map", &root, "--langs", "rust"],
        vec!["resolve", &root, "--langs", "rust"],
        vec!["context", &root, "helper", "--langs", "rust"],
        vec!["review", &root, "--file", "src/main.rs", "--langs", "rust"],
    ];

    for args in commands {
        let output = run_json(&args);
        assert_eq!(
            output["schema_version"].as_str(),
            Some("1.0"),
            "missing schema_version for {args:?}"
        );
    }
}

#[test]
fn resolver_keeps_ambiguous_and_external_calls_separate() {
    let fixture = tempfile::tempdir().expect("create temp dir");
    fs::create_dir_all(fixture.path().join("src")).expect("create src dir");
    fs::write(
        fixture.path().join("src").join("main.rs"),
        r#"
mod one;
mod two;

fn main() {
    duplicate();
    one::external_call();
}
"#,
    )
    .expect("write main fixture");
    fs::write(
        fixture.path().join("src").join("one.rs"),
        r#"
pub fn duplicate() {}

pub fn external_call() {
    super::missing();
}
"#,
    )
    .expect("write one fixture");
    fs::write(
        fixture.path().join("src").join("two.rs"),
        r#"
pub fn duplicate() {}
"#,
    )
    .expect("write two fixture");
    let root = path_arg(fixture.path());

    let output = run_json(&["resolve", &root, "--langs", "rust", "--full"]);
    let ambiguous = output["ambiguous_edges"]
        .as_array()
        .expect("ambiguous edges is array");
    let unresolved = output["unresolved_edges"]
        .as_array()
        .expect("unresolved edges is array");

    assert!(ambiguous.iter().any(|edge| {
        edge["original_to"]
            .as_str()
            .unwrap_or_default()
            .ends_with("src\\main.rs::duplicate")
            && edge["candidates"]
                .as_array()
                .map(|candidates| candidates.len() >= 2)
                .unwrap_or(false)
    }));
    assert!(unresolved.iter().any(|edge| {
        edge["original_to"]
            .as_str()
            .unwrap_or_default()
            .contains("super::missing")
    }));
}

#[test]
fn resolver_maps_typescript_relative_import_to_definition() {
    let fixture = tempfile::tempdir().expect("create temp dir");
    fs::create_dir_all(fixture.path().join("src")).expect("create src dir");
    fs::write(
        fixture.path().join("src").join("main.ts"),
        r#"
import { helper } from "./util";

export function run() {
    helper();
}
"#,
    )
    .expect("write main ts fixture");
    fs::write(
        fixture.path().join("src").join("util.ts"),
        r#"
export function helper() {}
"#,
    )
    .expect("write util ts fixture");
    fs::write(
        fixture.path().join("src").join("other.ts"),
        r#"
export function helper() {}
"#,
    )
    .expect("write other ts fixture");

    let root = path_arg(fixture.path());
    let output = run_json(&["resolve", &root, "--langs", "typescript", "--full"]);
    let resolved = output["resolved_edges"]
        .as_array()
        .expect("resolved edges is array");

    assert!(resolved.iter().any(|edge| {
        edge["original_to"]
            .as_str()
            .unwrap_or_default()
            .ends_with("src\\main.ts::helper")
            && edge["resolved_to"]
                .as_str()
                .unwrap_or_default()
                .replace('\\', "/")
                .ends_with("src/util.ts::helper")
            && edge["resolution"].as_str() == Some("imported_symbol")
    }));
}

#[test]
fn resolver_maps_javascript_relative_import_to_definition() {
    let fixture = tempfile::tempdir().expect("create temp dir");
    fs::create_dir_all(fixture.path().join("src")).expect("create src dir");
    fs::write(
        fixture.path().join("src").join("main.js"),
        r#"
import { helper } from "./util";

export function run() {
    helper();
}
"#,
    )
    .expect("write main js fixture");
    fs::write(
        fixture.path().join("src").join("util.js"),
        r#"
export function helper() {}
"#,
    )
    .expect("write util js fixture");

    let root = path_arg(fixture.path());
    let output = run_json(&["resolve", &root, "--langs", "javascript", "--full"]);
    let resolved = output["resolved_edges"]
        .as_array()
        .expect("resolved edges is array");

    assert!(resolved.iter().any(|edge| {
        edge["resolved_to"]
            .as_str()
            .unwrap_or_default()
            .replace('\\', "/")
            .ends_with("src/util.js::helper")
    }));
}

#[test]
fn resolver_maps_go_selector_to_package_file() {
    let fixture = tempfile::tempdir().expect("create temp dir");
    fs::create_dir_all(fixture.path().join("util")).expect("create util dir");
    fs::write(
        fixture.path().join("main.go"),
        r#"
package main

import "example/util"

func Run() {
    util.Helper()
}
"#,
    )
    .expect("write main go fixture");
    fs::write(
        fixture.path().join("util").join("helper.go"),
        r#"
package util

func Helper() {}
"#,
    )
    .expect("write helper go fixture");

    let root = path_arg(fixture.path());
    let output = run_json(&["resolve", &root, "--langs", "go", "--full"]);
    let resolved = output["resolved_edges"]
        .as_array()
        .expect("resolved edges is array");

    assert!(resolved.iter().any(|edge| {
        edge["resolved_to"]
            .as_str()
            .unwrap_or_default()
            .replace('\\', "/")
            .ends_with("util/helper.go::Helper")
            && edge["resolution"].as_str() == Some("imported_symbol")
            && edge["confidence"].as_str() == Some("high")
    }));
}

#[test]
fn resolver_maps_python_from_import_to_definition() {
    let fixture = tempfile::tempdir().expect("create temp dir");
    fs::create_dir_all(fixture.path().join("src").join("other")).expect("create other dir");
    fs::write(
        fixture.path().join("src").join("main.py"),
        r#"
from util import helper

def run():
    helper()
"#,
    )
    .expect("write main py fixture");
    fs::write(
        fixture.path().join("src").join("util.py"),
        r#"
def helper():
    pass
"#,
    )
    .expect("write util py fixture");
    fs::write(
        fixture.path().join("src").join("other").join("util.py"),
        r#"
def helper():
    pass
"#,
    )
    .expect("write other util py fixture");

    let root = path_arg(fixture.path());
    let output = run_json(&["resolve", &root, "--langs", "python", "--full"]);
    let resolved = output["resolved_edges"]
        .as_array()
        .expect("resolved edges is array");

    assert!(resolved.iter().any(|edge| {
        edge["original_to"]
            .as_str()
            .unwrap_or_default()
            .ends_with("src\\main.py::helper")
            && edge["resolved_to"]
                .as_str()
                .unwrap_or_default()
                .replace('\\', "/")
                .ends_with("src/util.py::helper")
            && edge["resolution"].as_str() == Some("imported_symbol")
    }));
}

#[test]
fn config_file_supplies_languages_and_ignore_patterns() {
    let fixture = tempfile::tempdir().expect("create temp dir");
    fs::create_dir_all(fixture.path().join("src")).expect("create src dir");
    fs::create_dir_all(fixture.path().join("ignored")).expect("create ignored dir");
    fs::write(
        fixture.path().join("code-analyzer.toml"),
        r#"
languages = ["python"]
ignore = ["ignored/**"]
"#,
    )
    .expect("write config");
    fs::write(
        fixture.path().join("src").join("app.py"),
        r#"
def run():
    pass
"#,
    )
    .expect("write python file");
    fs::write(
        fixture.path().join("src").join("app.ts"),
        r#"
export function ignoredByLanguage() {}
"#,
    )
    .expect("write ts file");
    fs::write(
        fixture.path().join("ignored").join("skip.py"),
        r#"
def skipped():
    pass
"#,
    )
    .expect("write ignored python file");

    let root = path_arg(fixture.path());
    let output = run_json(&["analyze", &root, "--full"]);
    let files = output["structure"]["files"]
        .as_array()
        .expect("files is array");

    assert_eq!(files.len(), 1);
    assert_eq!(files[0]["path"].as_str(), Some("src\\app.py"));
    assert_eq!(output["stats"]["total_functions"].as_u64(), Some(1));
}

#[test]
fn schema_files_are_valid_json() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    for relative in [
        "schemas/impact.schema.json",
        "schemas/review.schema.json",
        "schemas/resolve.schema.json",
    ] {
        let content = fs::read_to_string(manifest_dir.join(relative)).expect("read schema");
        let value: Value = serde_json::from_str(&content).expect("schema is JSON");
        assert_eq!(
            value["$schema"].as_str(),
            Some("https://json-schema.org/draft/2020-12/schema")
        );
    }
    assert!(manifest_dir.join("docs/schema.md").exists());
}

#[test]
fn analyze_writes_cache_files_when_cache_dir_is_set() {
    let fixture = fixture_project();
    let cache = tempfile::tempdir().expect("create cache dir");
    let root = path_arg(fixture.path());
    let cache_path = path_arg(cache.path());

    let first = run_json(&[
        "analyze",
        &root,
        "--langs",
        "rust",
        "--full",
        "--cache-dir",
        &cache_path,
    ]);
    let second = run_json(&[
        "analyze",
        &root,
        "--langs",
        "rust",
        "--full",
        "--cache-dir",
        &cache_path,
    ]);
    let cache_entries = fs::read_dir(cache.path())
        .expect("read cache dir")
        .filter_map(Result::ok)
        .collect::<Vec<_>>();

    assert!(!cache_entries.is_empty());
    assert_eq!(
        first["stats"]["total_functions"],
        second["stats"]["total_functions"]
    );
}

#[test]
fn review_marks_sensitive_paths_as_higher_risk() {
    let fixture = tempfile::tempdir().expect("create temp dir");
    fs::create_dir_all(fixture.path().join("src").join("tools")).expect("create tools dir");
    fs::write(
        fixture.path().join("src").join("tools").join("auth.rs"),
        r#"
pub fn execute() {}
"#,
    )
    .expect("write sensitive fixture");

    let root = path_arg(fixture.path());
    let output = run_json(&[
        "review",
        &root,
        "--file",
        "src/tools/auth.rs",
        "--langs",
        "rust",
    ]);

    assert!(matches!(
        output["risk"]["level"].as_str(),
        Some("medium") | Some("high")
    ));
    assert!(output["risk"]["reasons"]
        .as_array()
        .expect("reasons is array")
        .iter()
        .any(|reason| reason
            .as_str()
            .unwrap_or_default()
            .contains("sensitive path")));
}

#[test]
fn analyze_full_has_no_truncation_wrapper() {
    let fixture = fixture_project();
    let root = path_arg(fixture.path());

    let output = run_json(&["analyze", &root, "--langs", "rust", "--full"]);

    assert!(output.get("output").is_none());
    assert!(output.get("truncated").is_none());
    assert_eq!(output["stats"]["total_functions"].as_u64(), Some(7));
}

#[test]
fn help_lists_commands_license_and_author_email() {
    let assert = Command::cargo_bin("code-analyzer")
        .expect("binary exists")
        .arg("help")
        .assert()
        .success();
    let stdout = String::from_utf8(assert.get_output().stdout.clone()).expect("stdout is utf8");

    assert!(stdout.contains("Commands:"));
    assert!(stdout.contains("analyze"));
    assert!(stdout.contains("review"));
    assert!(stdout.contains("License: MIT"));
    assert!(stdout.contains("jianxincai@hotmail.com"));
}

#[test]
fn analyze_fails_for_missing_path() {
    let fixture = tempfile::tempdir().expect("create temp dir");
    let missing = fixture.path().join("missing-project");
    let missing_arg = path_arg(&missing);

    Command::cargo_bin("code-analyzer")
        .expect("binary exists")
        .args(["analyze", &missing_arg])
        .assert()
        .failure();
}

fn edges(output: &Value, section: &str) -> Vec<String> {
    output[section]
        .as_array()
        .expect("section is array")
        .iter()
        .map(|edge| {
            format!(
                "{}->{}",
                symbol_name(edge["from"].as_str().unwrap_or_default()),
                symbol_name(edge["to"].as_str().unwrap_or_default())
            )
        })
        .collect()
}

fn symbol_name(id: &str) -> String {
    id.rsplit("::").next().unwrap_or(id).to_string()
}
