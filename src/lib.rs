pub mod code_analyzer;

use crate::code_analyzer::{AnalysisOutput, CallEdge, ClassDef, FunctionDef, ImportEdge};
use anyhow::{anyhow, Context, Result};
use clap::{Args, Parser, Subcommand, ValueEnum};
use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command as ProcessCommand;

const DEFAULT_MAX_FILES: usize = 30;
const DEFAULT_MAX_FUNCTIONS: usize = 60;
const DEFAULT_MAX_CLASSES: usize = 30;
const DEFAULT_MAX_CALLS: usize = 100;
const DEFAULT_MAX_IMPORTS: usize = 100;
const DEFAULT_QUERY_LIMIT: usize = 50;
const DEFAULT_GRAPH_NODES: usize = 200;
const DEFAULT_GRAPH_EDGES: usize = 400;
const SCHEMA_VERSION: &str = "1.0";
const ANALYSIS_CACHE_VERSION: &str = "8";

#[derive(Parser, Debug)]
#[command(name = "code-analyzer")]
#[command(about = "Code structure analyzer for AI agents")]
#[command(disable_help_subcommand = true)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Show command list, license, and author contact.
    Help,
    /// Analyze a project and return a structured overview.
    Analyze(AnalyzeArgs),
    /// List indexed symbols.
    Symbols(QueryArgs),
    /// Find definitions for a symbol.
    Definitions(SymbolArgs),
    /// Find call/import references for a symbol.
    References(SymbolArgs),
    /// Walk call graph edges around a symbol.
    CallGraph(CallGraphArgs),
    /// Generate a graph document.
    Graph(GraphArgs),
    /// Analyze what a file, symbol, diff, or git ref can affect.
    Impact(ImpactArgs),
    /// Build a compact codebase map for orientation.
    Map(MapArgs),
    /// Resolve extracted call edges to project definitions.
    Resolve(ResolveArgs),
    /// Review a diff or changed files using structure and impact analysis.
    Review(ReviewArgs),
    /// Recommend files and symbols to read for a question.
    Context(ContextArgs),
    /// Generate a Markdown report for a codebase.
    Report(ReportArgs),
}

#[derive(Args, Debug, Clone)]
struct CommonArgs {
    /// Path to analyze.
    path: PathBuf,

    /// Filter by languages, comma-separated.
    #[arg(long, value_delimiter = ',')]
    langs: Vec<String>,

    /// Additional ignore patterns. These are reserved for compatibility.
    #[arg(long, value_delimiter = ',')]
    ignore: Vec<String>,

    /// Optional config file. Defaults to <path>/code-analyzer.toml when present.
    #[arg(long)]
    config: Option<PathBuf>,

    /// Cache directory for analysis results.
    #[arg(long)]
    cache_dir: Option<PathBuf>,

    /// Disable analysis cache.
    #[arg(long)]
    no_cache: bool,

    /// Verbose progress output.
    #[arg(short, long)]
    verbose: bool,
}

#[derive(Args, Debug)]
struct AnalyzeArgs {
    #[command(flatten)]
    common: CommonArgs,

    /// Output destination.
    #[arg(short, long, default_value = "json")]
    output: OutputDestination,

    /// Output file path for --output file/both.
    #[arg(short = 'f', long)]
    output_file: Option<PathBuf>,

    /// Return the complete result without truncation.
    #[arg(long)]
    full: bool,

    #[command(flatten)]
    limits: LimitArgs,
}

#[derive(Args, Debug)]
struct QueryArgs {
    #[command(flatten)]
    common: CommonArgs,

    /// Optional symbol substring to filter by.
    query: Option<String>,

    /// Filter by kind: function or class.
    #[arg(long)]
    kind: Option<String>,

    /// Require exact name match.
    #[arg(long)]
    exact: bool,

    /// Maximum number of items returned.
    #[arg(short, long, default_value_t = DEFAULT_QUERY_LIMIT)]
    limit: usize,

    /// Number of matching items to skip before returning results.
    #[arg(long, default_value_t = 0)]
    offset: usize,
}

#[derive(Args, Debug)]
struct SymbolArgs {
    #[command(flatten)]
    common: CommonArgs,

    /// Symbol name.
    symbol: String,

    /// Require exact name match.
    #[arg(long)]
    exact: bool,

    /// Maximum number of items returned.
    #[arg(short, long, default_value_t = DEFAULT_QUERY_LIMIT)]
    limit: usize,

    /// Number of matching items to skip before returning results.
    #[arg(long, default_value_t = 0)]
    offset: usize,
}

#[derive(Args, Debug)]
struct CallGraphArgs {
    #[command(flatten)]
    common: CommonArgs,

    /// Root symbol name.
    symbol: String,

    /// Graph traversal direction.
    #[arg(long, default_value = "outgoing")]
    direction: Direction,

    /// Traversal depth.
    #[arg(long, default_value_t = 2)]
    depth: usize,

    /// Require exact root symbol match.
    #[arg(long)]
    exact: bool,

    /// Maximum number of edges returned.
    #[arg(short, long, default_value_t = DEFAULT_QUERY_LIMIT)]
    limit: usize,

    /// Number of matching edges to skip before returning results.
    #[arg(long, default_value_t = 0)]
    offset: usize,
}

#[derive(Args, Debug)]
struct GraphArgs {
    #[command(flatten)]
    common: CommonArgs,

    /// Graph format.
    #[arg(long, default_value = "mermaid")]
    format: GraphFormat,

    /// Output graph file. Writes to stdout when omitted.
    #[arg(short = 'f', long)]
    output_file: Option<PathBuf>,

    /// Include import edges in addition to call edges.
    #[arg(long)]
    include_imports: bool,

    /// Do not limit graph size.
    #[arg(long)]
    full: bool,

    /// Maximum graph nodes.
    #[arg(long, default_value_t = DEFAULT_GRAPH_NODES)]
    max_nodes: usize,

    /// Maximum graph edges.
    #[arg(long, default_value_t = DEFAULT_GRAPH_EDGES)]
    max_edges: usize,
}

#[derive(Args, Debug)]
struct ImpactArgs {
    #[command(flatten)]
    common: CommonArgs,

    /// Changed file path. Can be repeated.
    #[arg(long = "file")]
    files: Vec<PathBuf>,

    /// Changed symbol name. Can be repeated.
    #[arg(long = "symbol")]
    symbols: Vec<String>,

    /// Use git working tree diff to find changed files.
    #[arg(long)]
    diff: bool,

    /// Use changed files between <git-ref> and HEAD.
    #[arg(long)]
    git_ref: Option<String>,

    /// Require exact symbol match.
    #[arg(long)]
    exact: bool,

    /// Traversal depth for callers/callees.
    #[arg(long, default_value_t = 2)]
    depth: usize,

    /// Maximum number of symbols/edges returned in each section.
    #[arg(short, long, default_value_t = DEFAULT_QUERY_LIMIT)]
    limit: usize,

    /// Include outgoing callees in addition to incoming impact.
    #[arg(long, default_value_t = true)]
    include_callees: bool,

    /// Output format.
    #[arg(long, default_value = "json")]
    format: TextFormat,
}

#[derive(Args, Debug)]
struct MapArgs {
    #[command(flatten)]
    common: CommonArgs,

    /// Maximum number of items returned per section.
    #[arg(short, long, default_value_t = DEFAULT_QUERY_LIMIT)]
    limit: usize,

    /// Output format.
    #[arg(long, default_value = "json")]
    format: TextFormat,
}

#[derive(Args, Debug)]
struct ResolveArgs {
    #[command(flatten)]
    common: CommonArgs,

    /// Maximum number of edges returned per section.
    #[arg(short, long, default_value_t = DEFAULT_QUERY_LIMIT)]
    limit: usize,

    /// Return every edge without truncation.
    #[arg(long)]
    full: bool,
}

#[derive(Args, Debug)]
struct ReviewArgs {
    #[command(flatten)]
    common: CommonArgs,

    /// Changed file path. Can be repeated.
    #[arg(long = "file")]
    files: Vec<PathBuf>,

    /// Review git working tree diff.
    #[arg(long)]
    diff: bool,

    /// Review changed files between <git-ref> and HEAD.
    #[arg(long)]
    git_ref: Option<String>,

    /// Traversal depth for impact analysis.
    #[arg(long, default_value_t = 2)]
    depth: usize,

    /// Maximum number of items returned per section.
    #[arg(short, long, default_value_t = DEFAULT_QUERY_LIMIT)]
    limit: usize,

    /// Output format.
    #[arg(long, default_value = "json")]
    format: ReviewFormat,

    /// Exit with a non-zero status when risk is at least this level.
    #[arg(long)]
    fail_on: Option<RiskLevel>,
}

#[derive(Args, Debug)]
struct ContextArgs {
    #[command(flatten)]
    common: CommonArgs,

    /// Natural-language query or keyword list.
    query: String,

    /// Maximum number of items returned per section.
    #[arg(short, long, default_value_t = 10)]
    limit: usize,
}

#[derive(Args, Debug)]
struct ReportArgs {
    #[command(flatten)]
    common: CommonArgs,

    /// Output Markdown file. Writes to stdout when omitted.
    #[arg(short = 'f', long)]
    output_file: Option<PathBuf>,

    /// Maximum number of items shown per section.
    #[arg(short, long, default_value_t = 10)]
    limit: usize,

    /// Output format.
    #[arg(long, default_value = "markdown")]
    format: ReportFormat,
}

#[derive(Args, Debug)]
struct LimitArgs {
    #[arg(long, default_value_t = DEFAULT_MAX_FILES)]
    max_files: usize,
    #[arg(long, default_value_t = DEFAULT_MAX_FUNCTIONS)]
    max_functions: usize,
    #[arg(long, default_value_t = DEFAULT_MAX_CLASSES)]
    max_classes: usize,
    #[arg(long, default_value_t = DEFAULT_MAX_CALLS)]
    max_calls: usize,
    #[arg(long, default_value_t = DEFAULT_MAX_IMPORTS)]
    max_imports: usize,
}

#[derive(ValueEnum, Debug, Clone, Copy)]
#[value(rename_all = "lowercase")]
enum OutputDestination {
    Json,
    File,
    Both,
}

#[derive(ValueEnum, Debug, Clone, Copy)]
#[value(rename_all = "lowercase")]
enum Direction {
    Incoming,
    Outgoing,
    Both,
}

#[derive(ValueEnum, Debug, Clone, Copy)]
#[value(rename_all = "lowercase")]
enum GraphFormat {
    Json,
    Dot,
    Mermaid,
}

#[derive(ValueEnum, Debug, Clone, Copy)]
#[value(rename_all = "lowercase")]
enum TextFormat {
    Json,
    Markdown,
}

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[value(rename_all = "lowercase")]
enum RiskLevel {
    Low,
    Medium,
    High,
}

#[derive(ValueEnum, Debug, Clone, Copy)]
#[value(rename_all = "lowercase")]
enum ReviewFormat {
    Json,
    Markdown,
    Sarif,
}

#[derive(ValueEnum, Debug, Clone, Copy)]
#[value(rename_all = "lowercase")]
enum ReportFormat {
    Markdown,
    Html,
}

#[derive(Debug, Serialize)]
struct LimitedOutput {
    schema_version: String,
    output: AnalysisOutput,
    truncated: TruncationInfo,
}

#[derive(Debug, Default, Serialize)]
struct TruncationInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    files: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    functions: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    classes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    calls: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    imports: Option<String>,
}

#[allow(dead_code)]
#[derive(Debug, Default, Deserialize)]
struct AnalyzerConfig {
    languages: Option<Vec<String>>,
    ignore: Option<Vec<String>>,
    default_limit: Option<usize>,
    sensitive_paths: Option<Vec<String>>,
    test_patterns: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize)]
struct SymbolInfo {
    name: String,
    kind: String,
    file: String,
    line: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    params: Option<Vec<String>>,
}

#[derive(Debug, Serialize)]
struct QueryResult<T> {
    schema_version: String,
    total_matches: usize,
    returned: usize,
    pagination: Pagination,
    items: Vec<T>,
}

#[derive(Debug, Serialize)]
struct Pagination {
    offset: usize,
    limit: usize,
    returned: usize,
    total: usize,
    has_more: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    next_offset: Option<usize>,
}

#[derive(Debug, Serialize)]
struct ReferenceInfo {
    file: String,
    line: Option<usize>,
    kind: String,
    from: String,
    to: String,
}

#[derive(Debug, Serialize)]
struct CallGraphResult {
    schema_version: String,
    root: String,
    direction: String,
    depth: usize,
    total_edges: usize,
    returned_edges: usize,
    pagination: Pagination,
    edges: Vec<CallEdge>,
}

#[derive(Debug, Serialize)]
struct CallGraphAmbiguityResult {
    schema_version: String,
    ambiguous: bool,
    symbol: String,
    candidate_count: usize,
    candidates: Vec<String>,
    message: String,
}

#[derive(Debug, Serialize)]
struct ImpactResult {
    schema_version: String,
    roots: Vec<ImpactRoot>,
    summary: ImpactSummary,
    direct_callers: Vec<CallEdge>,
    transitive_callers: Vec<CallEdge>,
    callees: Vec<CallEdge>,
    affected_files: Vec<String>,
    suggested_tests: Vec<SymbolInfo>,
    truncated: ImpactTruncation,
}

#[derive(Debug, Serialize)]
struct CodebaseMap {
    schema_version: String,
    summary: MapSummary,
    modules: Vec<ModuleSummary>,
    entrypoints: Vec<SymbolInfo>,
    core_symbols: Vec<SymbolDegree>,
    hotspot_files: Vec<FileHotspot>,
    isolated_symbols: Vec<SymbolInfo>,
    truncated: MapTruncation,
}

#[derive(Debug, Serialize)]
struct ResolveOutput {
    schema_version: String,
    summary: ResolveSummary,
    resolved_edges: Vec<ResolvedCallEdge>,
    ambiguous_edges: Vec<AmbiguousCallEdge>,
    unresolved_edges: Vec<UnresolvedCallEdge>,
    truncated: ResolveTruncation,
}

#[derive(Debug, Serialize)]
struct ResolveSummary {
    total_calls: usize,
    resolved: usize,
    ambiguous: usize,
    unresolved: usize,
}

#[derive(Debug, Serialize, Clone)]
struct ResolvedCallEdge {
    from: String,
    original_to: String,
    resolved_to: String,
    edge_type: String,
    resolution: String,
    confidence: String,
    line: Option<usize>,
    col: Option<usize>,
}

#[derive(Debug, Serialize)]
struct AmbiguousCallEdge {
    from: String,
    original_to: String,
    candidates: Vec<String>,
    edge_type: String,
    line: Option<usize>,
    col: Option<usize>,
}

#[derive(Debug, Serialize)]
struct UnresolvedCallEdge {
    from: String,
    original_to: String,
    edge_type: String,
    line: Option<usize>,
    col: Option<usize>,
}

#[derive(Debug, Default, Serialize)]
struct ResolveTruncation {
    #[serde(skip_serializing_if = "Option::is_none")]
    resolved_edges: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ambiguous_edges: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    unresolved_edges: Option<String>,
}

#[derive(Debug, Serialize)]
struct ReviewOutput {
    schema_version: String,
    changed_files: Vec<String>,
    changed_roots: Vec<ImpactRoot>,
    impact_summary: ImpactSummary,
    affected_files: Vec<String>,
    suggested_tests: Vec<SymbolInfo>,
    resolver_summary: ResolveSummary,
    risk: ReviewRisk,
    notes: Vec<String>,
    truncated: ReviewTruncation,
}

#[derive(Debug, Serialize)]
struct ReviewRisk {
    level: String,
    score: usize,
    reasons: Vec<String>,
}

#[derive(Debug, Default, Serialize)]
struct ReviewTruncation {
    #[serde(skip_serializing_if = "Option::is_none")]
    changed_roots: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    affected_files: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    suggested_tests: Option<String>,
}

#[derive(Debug, Serialize)]
struct ContextOutput {
    schema_version: String,
    query: String,
    terms: Vec<String>,
    recommended_files: Vec<ContextFile>,
    recommended_symbols: Vec<ContextSymbol>,
    call_edges: Vec<CallEdge>,
}

#[derive(Debug, Serialize)]
struct ContextFile {
    file: String,
    score: usize,
    reasons: Vec<String>,
}

#[derive(Debug, Serialize)]
struct ContextSymbol {
    name: String,
    kind: String,
    file: String,
    line: usize,
    score: usize,
    reasons: Vec<String>,
}

#[derive(Debug, Serialize)]
struct MapSummary {
    path: String,
    languages: Vec<String>,
    total_files: usize,
    total_functions: usize,
    total_classes: usize,
    total_calls: usize,
    total_imports: usize,
    module_count: usize,
}

#[derive(Debug, Serialize)]
struct ModuleSummary {
    path: String,
    files: usize,
    functions: usize,
    classes: usize,
    calls: usize,
}

#[derive(Debug, Serialize)]
struct SymbolDegree {
    id: String,
    name: String,
    file: String,
    kind: String,
    incoming: usize,
    outgoing: usize,
    total: usize,
}

#[derive(Debug, Serialize)]
struct FileHotspot {
    file: String,
    functions: usize,
    classes: usize,
    incoming_calls: usize,
    outgoing_calls: usize,
    total: usize,
}

#[derive(Debug, Default, Serialize)]
struct MapTruncation {
    #[serde(skip_serializing_if = "Option::is_none")]
    modules: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    entrypoints: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    core_symbols: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hotspot_files: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    isolated_symbols: Option<String>,
}

#[derive(Debug, Serialize)]
struct ImpactRoot {
    id: String,
    name: String,
    kind: String,
    file: String,
    line: usize,
    source: String,
}

#[derive(Debug, Serialize)]
struct ImpactSummary {
    root_count: usize,
    direct_caller_count: usize,
    transitive_caller_count: usize,
    callee_count: usize,
    affected_file_count: usize,
    suggested_test_count: usize,
}

#[derive(Debug, Default, Serialize)]
struct ImpactTruncation {
    #[serde(skip_serializing_if = "Option::is_none")]
    roots: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    direct_callers: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    transitive_callers: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    callees: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    affected_files: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    suggested_tests: Option<String>,
}

#[derive(Debug, Serialize, Clone)]
struct GraphDocument {
    schema_version: String,
    nodes: Vec<GraphDocNode>,
    edges: Vec<GraphDocEdge>,
    truncated: bool,
}

#[derive(Debug, Serialize, Clone)]
struct GraphDocNode {
    id: String,
    label: String,
    kind: String,
    file: String,
    line: Option<usize>,
}

#[derive(Debug, Serialize, Clone)]
struct GraphDocEdge {
    from: String,
    to: String,
    kind: String,
}

pub fn run_cli() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Command::Help => run_help(),
        Command::Analyze(args) => run_analyze(args),
        Command::Symbols(args) => run_symbols(args),
        Command::Definitions(args) => run_definitions(args),
        Command::References(args) => run_references(args),
        Command::CallGraph(args) => run_call_graph(args),
        Command::Graph(args) => run_graph(args),
        Command::Impact(args) => run_impact(args),
        Command::Map(args) => run_map(args),
        Command::Resolve(args) => run_resolve(args),
        Command::Review(args) => run_review(args),
        Command::Context(args) => run_context(args),
        Command::Report(args) => run_report(args),
    }
}

pub fn execute_analyzer_action(input: serde_json::Value) -> Result<serde_json::Value> {
    let action = input["action"].as_str().unwrap_or("analyze");
    let common = common_args_from_json(&input)?;

    match action {
        "analyze" => {
            let output = analyze_project(&common)?;
            if input["full"].as_bool().unwrap_or(false) {
                Ok(serde_json::to_value(output)?)
            } else {
                let limits = limit_args_from_json(&input);
                Ok(serde_json::to_value(limit_output(output, &limits))?)
            }
        }
        "symbols" => {
            let output = analyze_project(&common)?;
            let mut symbols = collect_symbols(&output);
            if let Some(kind) = input["kind"].as_str() {
                symbols.retain(|symbol| symbol.kind.eq_ignore_ascii_case(kind));
            }
            if let Some(query) = input["query"].as_str() {
                symbols.retain(|symbol| {
                    symbol_matches(
                        &symbol.name,
                        query,
                        input["exact"].as_bool().unwrap_or(false),
                    )
                });
            }
            symbols.sort_by(|a, b| a.file.cmp(&b.file).then(a.line.cmp(&b.line)));
            Ok(serde_json::to_value(limited_query_result(
                symbols,
                json_offset(&input),
                json_limit(&input, DEFAULT_QUERY_LIMIT),
            ))?)
        }
        "definitions" => {
            let output = analyze_project(&common)?;
            let symbol = required_string(&input, "symbol")?;
            let mut symbols = collect_symbols(&output)
                .into_iter()
                .filter(|candidate| {
                    symbol_matches(
                        &candidate.name,
                        &symbol,
                        input["exact"].as_bool().unwrap_or(false),
                    )
                })
                .collect::<Vec<_>>();
            symbols.sort_by(|a, b| a.file.cmp(&b.file).then(a.line.cmp(&b.line)));
            Ok(serde_json::to_value(limited_query_result(
                symbols,
                json_offset(&input),
                json_limit(&input, DEFAULT_QUERY_LIMIT),
            ))?)
        }
        "references" => {
            let output = analyze_project(&common)?;
            let symbol = required_string(&input, "symbol")?;
            let exact = input["exact"].as_bool().unwrap_or(false);
            let mut refs = Vec::new();
            if let Some(calls) = &output.calls {
                for edge in &calls.edges {
                    if symbol_matches(&edge.from, &symbol, exact)
                        || symbol_matches(&edge.to, &symbol, exact)
                    {
                        refs.push(ReferenceInfo {
                            file: edge_file(&edge.from),
                            line: edge.line,
                            kind: "call".to_string(),
                            from: edge.from.clone(),
                            to: edge.to.clone(),
                        });
                    }
                }
            }
            if let Some(imports) = &output.imports {
                for edge in &imports.edges {
                    if symbol_matches(&edge.symbol, &symbol, exact)
                        || symbol_matches(&edge.to, &symbol, exact)
                    {
                        refs.push(ReferenceInfo {
                            file: edge.from.clone(),
                            line: None,
                            kind: "import".to_string(),
                            from: edge.from.clone(),
                            to: edge.to.clone(),
                        });
                    }
                }
            }
            refs.sort_by(|a, b| a.file.cmp(&b.file).then(a.line.cmp(&b.line)));
            Ok(serde_json::to_value(limited_query_result(
                refs,
                json_offset(&input),
                json_limit(&input, DEFAULT_QUERY_LIMIT),
            ))?)
        }
        "call_graph" => {
            let output = analyze_project(&common)?;
            let symbol = required_string(&input, "symbol")?;
            let calls = output
                .calls
                .as_ref()
                .map(|calls| calls.edges.as_slice())
                .unwrap_or(&[]);
            let exact = input["exact"].as_bool().unwrap_or(false);
            let root = match resolve_call_root(calls, &symbol, exact)? {
                CallRootResolution::Resolved(root) => root,
                CallRootResolution::Ambiguous(candidates) => {
                    return Ok(serde_json::to_value(call_graph_ambiguity_result(
                        &symbol, candidates,
                    ))?)
                }
            };
            let direction = direction_from_json(&input);
            let depth = input["depth"].as_u64().unwrap_or(2) as usize;
            let limit = json_limit(&input, DEFAULT_QUERY_LIMIT);
            let offset = json_offset(&input);
            let (total, edges) = walk_call_graph(calls, &root, direction, depth, offset, limit);
            let returned_edges = edges.len();
            Ok(serde_json::to_value(CallGraphResult {
                schema_version: SCHEMA_VERSION.to_string(),
                root,
                direction: format!("{direction:?}").to_lowercase(),
                depth,
                total_edges: total,
                returned_edges,
                pagination: pagination(offset, limit, total, returned_edges),
                edges,
            })?)
        }
        "graph" => {
            let output = analyze_project(&common)?;
            let full = input["full"].as_bool().unwrap_or(false);
            let graph = build_graph_document(
                &output,
                input["include_imports"].as_bool().unwrap_or(false),
                full,
                input["max_nodes"]
                    .as_u64()
                    .unwrap_or(DEFAULT_GRAPH_NODES as u64) as usize,
                input["max_edges"]
                    .as_u64()
                    .unwrap_or(DEFAULT_GRAPH_EDGES as u64) as usize,
            );
            match input["format"].as_str().unwrap_or("json") {
                "dot" => Ok(serde_json::json!({"format": "dot", "content": render_dot(&graph)})),
                "mermaid" => {
                    Ok(serde_json::json!({"format": "mermaid", "content": render_mermaid(&graph)}))
                }
                _ => Ok(serde_json::to_value(graph)?),
            }
        }
        "impact" => {
            let output = analyze_project(&common)?;
            let result = build_impact_from_json(&output, &common, &input)?;
            Ok(serde_json::to_value(result)?)
        }
        "map" => {
            let output = analyze_project(&common)?;
            Ok(serde_json::to_value(build_codebase_map(
                &output,
                json_limit(&input, DEFAULT_QUERY_LIMIT),
            ))?)
        }
        "resolve" => {
            let output = analyze_project(&common)?;
            Ok(serde_json::to_value(resolve_calls(
                &output,
                json_limit(&input, DEFAULT_QUERY_LIMIT),
                input["full"].as_bool().unwrap_or(false),
            ))?)
        }
        "review" => {
            let output = analyze_project(&common)?;
            let changed_files = changed_files_from_json(&common, &input)?;
            Ok(serde_json::to_value(build_review_output(
                &output,
                &changed_files,
                &common.path,
                input["depth"].as_u64().unwrap_or(2) as usize,
                json_limit(&input, DEFAULT_QUERY_LIMIT),
            ))?)
        }
        "context" => {
            let output = analyze_project(&common)?;
            let query = required_string(&input, "query")?;
            Ok(serde_json::to_value(build_context_output(
                &output,
                &query,
                json_limit(&input, 10),
            ))?)
        }
        "report" => {
            let output = analyze_project(&common)?;
            let limit = json_limit(&input, 10);
            let format = input["format"].as_str().unwrap_or("markdown");
            let content = if format.eq_ignore_ascii_case("html") {
                render_html_report(&output, limit)
            } else {
                render_report(&output, limit)
            };
            Ok(serde_json::json!({ "format": format, "content": content }))
        }
        other => Err(anyhow!("Unsupported analyzer action: {other}")),
    }
}

fn common_args_from_json(input: &serde_json::Value) -> Result<CommonArgs> {
    let path = input["path"]
        .as_str()
        .map(PathBuf::from)
        .ok_or_else(|| anyhow!("path is required"))?;
    Ok(CommonArgs {
        path,
        langs: string_array(input, "langs")
            .or_else(|| string_array(input, "languages"))
            .unwrap_or_default(),
        ignore: string_array(input, "ignore").unwrap_or_default(),
        config: input["config"].as_str().map(PathBuf::from),
        cache_dir: input["cache_dir"].as_str().map(PathBuf::from),
        no_cache: input["no_cache"].as_bool().unwrap_or(false),
        verbose: input["verbose"].as_bool().unwrap_or(false),
    })
}

fn string_array(input: &serde_json::Value, key: &str) -> Option<Vec<String>> {
    input[key].as_array().map(|items| {
        items
            .iter()
            .filter_map(|item| item.as_str().map(ToString::to_string))
            .collect()
    })
}

fn path_array(input: &serde_json::Value, key: &str) -> Vec<PathBuf> {
    input[key]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(PathBuf::from))
                .collect()
        })
        .unwrap_or_default()
}

fn required_string(input: &serde_json::Value, key: &str) -> Result<String> {
    input[key]
        .as_str()
        .map(ToString::to_string)
        .ok_or_else(|| anyhow!("{key} is required"))
}

fn json_limit(input: &serde_json::Value, default: usize) -> usize {
    input["limit"].as_u64().unwrap_or(default as u64) as usize
}

fn json_offset(input: &serde_json::Value) -> usize {
    input["offset"].as_u64().unwrap_or(0) as usize
}

fn limit_args_from_json(input: &serde_json::Value) -> LimitArgs {
    LimitArgs {
        max_files: input["max_files"]
            .as_u64()
            .unwrap_or(DEFAULT_MAX_FILES as u64) as usize,
        max_functions: input["max_functions"]
            .as_u64()
            .unwrap_or(DEFAULT_MAX_FUNCTIONS as u64) as usize,
        max_classes: input["max_classes"]
            .as_u64()
            .unwrap_or(DEFAULT_MAX_CLASSES as u64) as usize,
        max_calls: input["max_calls"]
            .as_u64()
            .unwrap_or(DEFAULT_MAX_CALLS as u64) as usize,
        max_imports: input["max_imports"]
            .as_u64()
            .unwrap_or(DEFAULT_MAX_IMPORTS as u64) as usize,
    }
}

fn limited_query_result<T: Serialize>(
    items: Vec<T>,
    offset: usize,
    limit: usize,
) -> QueryResult<T> {
    let total = items.len();
    let items = items
        .into_iter()
        .skip(offset)
        .take(limit)
        .collect::<Vec<_>>();
    let pagination = pagination(offset, limit, total, items.len());
    QueryResult {
        schema_version: SCHEMA_VERSION.to_string(),
        total_matches: total,
        returned: items.len(),
        pagination,
        items,
    }
}

fn pagination(offset: usize, limit: usize, total: usize, returned: usize) -> Pagination {
    let next = offset.saturating_add(returned);
    let has_more = next < total;
    Pagination {
        offset,
        limit,
        returned,
        total,
        has_more,
        next_offset: has_more.then_some(next),
    }
}

fn direction_from_json(input: &serde_json::Value) -> Direction {
    match input["direction"].as_str().unwrap_or("outgoing") {
        "incoming" => Direction::Incoming,
        "both" => Direction::Both,
        _ => Direction::Outgoing,
    }
}

fn changed_files_from_json(common: &CommonArgs, input: &serde_json::Value) -> Result<Vec<PathBuf>> {
    let mut changed_files = path_array(input, "files");
    if let Some(file) = input["file"].as_str() {
        changed_files.push(PathBuf::from(file));
    }
    if input["diff"].as_bool().unwrap_or(false) {
        changed_files.extend(git_changed_files(&common.path, None)?);
    }
    if let Some(git_ref) = input["git_ref"].as_str() {
        changed_files.extend(git_changed_files(&common.path, Some(&git_ref.to_string()))?);
    }
    Ok(changed_files)
}

fn build_impact_from_json(
    output: &AnalysisOutput,
    common: &CommonArgs,
    input: &serde_json::Value,
) -> Result<ImpactResult> {
    let calls = canonical_call_edges(output);
    let symbols = collect_symbols(output);
    let changed_files = changed_files_from_json(common, input)?;
    let requested_symbols = string_array(input, "symbols")
        .or_else(|| {
            input["symbol"]
                .as_str()
                .map(|symbol| vec![symbol.to_string()])
        })
        .unwrap_or_default();

    let mut roots = Vec::new();
    roots.extend(impact_roots_from_files(
        &symbols,
        &changed_files,
        &common.path,
    ));
    roots.extend(impact_roots_from_symbols(
        &symbols,
        &requested_symbols,
        input["exact"].as_bool().unwrap_or(false),
    ));
    roots.sort_by(|a, b| a.id.cmp(&b.id).then(a.source.cmp(&b.source)));
    roots.dedup_by(|a, b| a.id == b.id);
    if roots.is_empty() {
        return Err(anyhow!("No impact roots matched the requested inputs"));
    }

    let root_ids = roots
        .iter()
        .map(|root| root.id.clone())
        .collect::<HashSet<_>>();
    let direct_callers = collect_incident_edges(&calls, &root_ids, Direction::Incoming, 1);
    let (_, mut transitive_callers) = walk_many_call_graph(
        &calls,
        &root_ids,
        Direction::Incoming,
        input["depth"].as_u64().unwrap_or(2) as usize,
        usize::MAX,
    );
    let direct_keys = direct_callers.iter().map(edge_key).collect::<HashSet<_>>();
    transitive_callers.retain(|edge| !direct_keys.contains(&edge_key(edge)));
    let (_, callees) = if input["include_callees"].as_bool().unwrap_or(true) {
        walk_many_call_graph(
            &calls,
            &root_ids,
            Direction::Outgoing,
            input["depth"].as_u64().unwrap_or(2) as usize,
            usize::MAX,
        )
    } else {
        (0, Vec::new())
    };
    let affected_files =
        collect_affected_files(&roots, &direct_callers, &transitive_callers, &callees);
    let suggested_tests = collect_suggested_tests(&symbols, &affected_files);

    Ok(limit_impact_result(
        ImpactResult {
            schema_version: SCHEMA_VERSION.to_string(),
            summary: ImpactSummary {
                root_count: roots.len(),
                direct_caller_count: direct_callers.len(),
                transitive_caller_count: transitive_callers.len(),
                callee_count: callees.len(),
                affected_file_count: affected_files.len(),
                suggested_test_count: suggested_tests.len(),
            },
            roots,
            direct_callers,
            transitive_callers,
            callees,
            affected_files,
            suggested_tests,
            truncated: ImpactTruncation::default(),
        },
        json_limit(input, DEFAULT_QUERY_LIMIT),
    ))
}

fn run_help() -> Result<()> {
    println!(
        r#"code-analyzer

Code structure analyzer CLI for AI agents and human codebase navigation.

License: MIT
Author email: jianxincai@hotmail.com

Commands:
  help         Show this command list, license, and author contact.
  analyze      Analyze a project and return structured JSON.
  symbols      List indexed functions and classes.
  definitions  Find definitions for a symbol.
  references   Find call/import references for a symbol.
  call-graph   Walk call graph edges around a symbol.
  graph        Generate graph output in JSON, DOT, or Mermaid.
  impact       Estimate impact for files, symbols, diffs, or git refs.
  map          Build a compact codebase orientation map.
  resolve      Resolve call edges to project definitions.
  review       Review changed files using impact and resolver analysis.
  context      Recommend files and symbols for a question.
  report       Generate a Markdown or HTML codebase report.

Examples:
  code-analyzer analyze <path> --full
  code-analyzer map <path> --format markdown
  code-analyzer impact <path> --file src/main.rs
  code-analyzer review <path> --diff --format sarif --fail-on medium
  code-analyzer report <path> --format html -f report.html

Use "code-analyzer <command> --help" for command-specific options."#
    );
    Ok(())
}

fn run_analyze(args: AnalyzeArgs) -> Result<()> {
    let output = analyze_project(&args.common)?;
    let json = if args.full {
        serde_json::to_string_pretty(&output)?
    } else {
        let limited = limit_output(output, &args.limits);
        serde_json::to_string_pretty(&limited)?
    };

    let output_file = args
        .output_file
        .unwrap_or_else(|| args.common.path.join("code_graph.json"));
    write_output(args.output, &output_file, &json)
}

fn run_symbols(args: QueryArgs) -> Result<()> {
    let output = analyze_project(&args.common)?;
    let mut symbols = collect_symbols(&output);

    if let Some(kind) = &args.kind {
        symbols.retain(|symbol| symbol.kind.eq_ignore_ascii_case(kind));
    }
    if let Some(query) = &args.query {
        symbols.retain(|symbol| symbol_matches(&symbol.name, query, args.exact));
    }

    symbols.sort_by(|a, b| a.file.cmp(&b.file).then(a.line.cmp(&b.line)));
    print_limited_items(symbols, args.offset, args.limit)
}

fn run_definitions(args: SymbolArgs) -> Result<()> {
    let output = analyze_project(&args.common)?;
    let mut symbols = collect_symbols(&output);
    symbols.retain(|symbol| symbol_matches(&symbol.name, &args.symbol, args.exact));
    symbols.sort_by(|a, b| a.file.cmp(&b.file).then(a.line.cmp(&b.line)));
    print_limited_items(symbols, args.offset, args.limit)
}

fn run_references(args: SymbolArgs) -> Result<()> {
    let output = analyze_project(&args.common)?;
    let mut refs = Vec::new();

    if let Some(calls) = &output.calls {
        for edge in &calls.edges {
            if symbol_matches(
                edge.to.rsplit("::").next().unwrap_or(&edge.to),
                &args.symbol,
                args.exact,
            ) || symbol_matches(&edge.to, &args.symbol, args.exact)
            {
                refs.push(ReferenceInfo {
                    file: edge
                        .from
                        .split("::")
                        .next()
                        .unwrap_or(&edge.from)
                        .to_string(),
                    line: edge.line,
                    kind: edge.edge_type.clone(),
                    from: edge.from.clone(),
                    to: edge.to.clone(),
                });
            }
        }
    }

    if let Some(imports) = &output.imports {
        for edge in &imports.edges {
            if symbol_matches(&edge.symbol, &args.symbol, args.exact)
                || symbol_matches(&edge.to, &args.symbol, args.exact)
            {
                refs.push(ReferenceInfo {
                    file: edge.from.clone(),
                    line: None,
                    kind: "import".to_string(),
                    from: edge.from.clone(),
                    to: edge.to.clone(),
                });
            }
        }
    }

    refs.sort_by(|a, b| a.file.cmp(&b.file).then(a.line.cmp(&b.line)));
    print_limited_items(refs, args.offset, args.limit)
}

fn run_call_graph(args: CallGraphArgs) -> Result<()> {
    let output = analyze_project(&args.common)?;
    let calls = output.calls.map(|calls| calls.edges).unwrap_or_default();
    let root = match resolve_call_root(&calls, &args.symbol, args.exact)? {
        CallRootResolution::Resolved(root) => root,
        CallRootResolution::Ambiguous(candidates) => {
            let result = call_graph_ambiguity_result(&args.symbol, candidates);
            println!("{}", serde_json::to_string_pretty(&result)?);
            return Ok(());
        }
    };
    let edges = walk_call_graph(
        &calls,
        &root,
        args.direction,
        args.depth,
        args.offset,
        args.limit,
    );
    let returned_edges = edges.1.len();

    let result = CallGraphResult {
        schema_version: SCHEMA_VERSION.to_string(),
        root,
        direction: format!("{:?}", args.direction).to_lowercase(),
        depth: args.depth,
        total_edges: edges.0,
        returned_edges,
        pagination: pagination(args.offset, args.limit, edges.0, returned_edges),
        edges: edges.1,
    };
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}

fn run_graph(args: GraphArgs) -> Result<()> {
    let output = analyze_project(&args.common)?;
    let graph = build_graph_document(
        &output,
        args.include_imports,
        args.full,
        args.max_nodes,
        args.max_edges,
    );
    let rendered = match args.format {
        GraphFormat::Json => serde_json::to_string_pretty(&graph)?,
        GraphFormat::Dot => render_dot(&graph),
        GraphFormat::Mermaid => render_mermaid(&graph),
    };

    if let Some(path) = args.output_file {
        write_file(&path, &rendered)?;
    } else {
        println!("{rendered}");
    }
    Ok(())
}

fn run_impact(args: ImpactArgs) -> Result<()> {
    if args.files.is_empty()
        && args.symbols.is_empty()
        && !args.diff
        && args.git_ref.as_deref().is_none()
    {
        return Err(anyhow!(
            "impact requires at least one of --file, --symbol, --diff, or --git-ref"
        ));
    }

    let output = analyze_project(&args.common)?;
    let calls = canonical_call_edges(&output);
    let symbols = collect_symbols(&output);
    let mut changed_files = args.files.clone();

    if args.diff {
        changed_files.extend(git_changed_files(&args.common.path, None)?);
    }
    if let Some(git_ref) = &args.git_ref {
        changed_files.extend(git_changed_files(&args.common.path, Some(git_ref))?);
    }

    let mut roots = Vec::new();
    roots.extend(impact_roots_from_files(
        &symbols,
        &changed_files,
        &args.common.path,
    ));
    roots.extend(impact_roots_from_symbols(
        &symbols,
        &args.symbols,
        args.exact,
    ));
    roots.sort_by(|a, b| a.id.cmp(&b.id).then(a.source.cmp(&b.source)));
    roots.dedup_by(|a, b| a.id == b.id);

    if roots.is_empty() {
        return Err(anyhow!("No impact roots matched the requested inputs"));
    }

    let root_ids = roots
        .iter()
        .map(|root| root.id.clone())
        .collect::<HashSet<_>>();
    let direct_callers = collect_incident_edges(&calls, &root_ids, Direction::Incoming, 1);
    let (_, mut transitive_callers) = walk_many_call_graph(
        &calls,
        &root_ids,
        Direction::Incoming,
        args.depth,
        usize::MAX,
    );
    let direct_keys = direct_callers.iter().map(edge_key).collect::<HashSet<_>>();
    transitive_callers.retain(|edge| !direct_keys.contains(&edge_key(edge)));
    let (_, callees) = if args.include_callees {
        walk_many_call_graph(
            &calls,
            &root_ids,
            Direction::Outgoing,
            args.depth,
            usize::MAX,
        )
    } else {
        (0, Vec::new())
    };

    let affected_files =
        collect_affected_files(&roots, &direct_callers, &transitive_callers, &callees);
    let suggested_tests = collect_suggested_tests(&symbols, &affected_files);

    let result = limit_impact_result(
        ImpactResult {
            schema_version: SCHEMA_VERSION.to_string(),
            summary: ImpactSummary {
                root_count: roots.len(),
                direct_caller_count: direct_callers.len(),
                transitive_caller_count: transitive_callers.len(),
                callee_count: callees.len(),
                affected_file_count: affected_files.len(),
                suggested_test_count: suggested_tests.len(),
            },
            roots,
            direct_callers,
            transitive_callers,
            callees,
            affected_files,
            suggested_tests,
            truncated: ImpactTruncation::default(),
        },
        args.limit,
    );

    match args.format {
        TextFormat::Json => println!("{}", serde_json::to_string_pretty(&result)?),
        TextFormat::Markdown => println!("{}", render_impact_markdown(&result)),
    }
    Ok(())
}

fn run_map(args: MapArgs) -> Result<()> {
    let output = analyze_project(&args.common)?;
    let map = build_codebase_map(&output, args.limit);
    match args.format {
        TextFormat::Json => println!("{}", serde_json::to_string_pretty(&map)?),
        TextFormat::Markdown => println!("{}", render_map_markdown(&map)),
    }
    Ok(())
}

fn run_resolve(args: ResolveArgs) -> Result<()> {
    let output = analyze_project(&args.common)?;
    let resolved = resolve_calls(&output, args.limit, args.full);
    println!("{}", serde_json::to_string_pretty(&resolved)?);
    Ok(())
}

fn run_review(args: ReviewArgs) -> Result<()> {
    if args.files.is_empty() && !args.diff && args.git_ref.as_deref().is_none() {
        return Err(anyhow!(
            "review requires at least one of --file, --diff, or --git-ref"
        ));
    }

    let output = analyze_project(&args.common)?;
    let mut changed_files = args.files.clone();
    if args.diff {
        changed_files.extend(git_changed_files(&args.common.path, None)?);
    }
    if let Some(git_ref) = &args.git_ref {
        changed_files.extend(git_changed_files(&args.common.path, Some(git_ref))?);
    }

    let review = build_review_output(
        &output,
        &changed_files,
        &args.common.path,
        args.depth,
        args.limit,
    );
    match args.format {
        ReviewFormat::Json => println!("{}", serde_json::to_string_pretty(&review)?),
        ReviewFormat::Markdown => println!("{}", render_review_markdown(&review)),
        ReviewFormat::Sarif => println!("{}", render_review_sarif(&review)?),
    }

    if let Some(threshold) = args.fail_on {
        if risk_level_value(&review.risk.level) >= threshold {
            std::process::exit(2);
        }
    }
    Ok(())
}

fn run_context(args: ContextArgs) -> Result<()> {
    let output = analyze_project(&args.common)?;
    let context = build_context_output(&output, &args.query, args.limit);
    println!("{}", serde_json::to_string_pretty(&context)?);
    Ok(())
}

fn run_report(args: ReportArgs) -> Result<()> {
    let output = analyze_project(&args.common)?;
    let report = match args.format {
        ReportFormat::Markdown => render_report(&output, args.limit),
        ReportFormat::Html => render_html_report(&output, args.limit),
    };
    if let Some(path) = args.output_file {
        write_file(&path, &report)?;
    } else {
        println!("{report}");
    }
    Ok(())
}

fn analyze_project(args: &CommonArgs) -> Result<AnalysisOutput> {
    if !args.path.exists() {
        return Err(anyhow!("Path does not exist: {}", args.path.display()));
    }

    let config = load_config(args)?;
    let languages = if args.langs.is_empty() {
        config.languages.unwrap_or_default()
    } else {
        args.langs.clone()
    };
    let ignore = if args.ignore.is_empty() {
        config.ignore.unwrap_or_default()
    } else {
        args.ignore.clone()
    };

    if args.verbose {
        eprintln!("Analyzing {}", args.path.display());
    }

    let files = code_analyzer::detect::detect_files(&args.path, &languages, &ignore)
        .map_err(|error| anyhow!("{error}"))
        .with_context(|| format!("Failed to detect files under {}", args.path.display()))?;

    if args.verbose {
        eprintln!("Found {} files", files.len());
    }

    let cache_file = if args.no_cache {
        None
    } else {
        let cache_dir = args
            .cache_dir
            .clone()
            .unwrap_or_else(|| args.path.join(".code-analyzer-cache"));
        let fingerprint = analysis_fingerprint(&args.path, &languages, &ignore, &files);
        Some(cache_dir.join(format!("{fingerprint:016x}.json")))
    };

    if let Some(cache_file) = &cache_file {
        if let Ok(content) = std::fs::read_to_string(cache_file) {
            if let Ok(output) = serde_json::from_str::<AnalysisOutput>(&content) {
                if args.verbose {
                    eprintln!("Using cache {}", cache_file.display());
                }
                return Ok(output);
            }
        }
    }

    let mut analyzer = code_analyzer::output::Analyzer::new(files);
    analyzer.analyze();
    let output = analyzer.build_output(&args.path, false);

    if let Some(cache_file) = &cache_file {
        if let Some(parent) = cache_file.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(content) = serde_json::to_string_pretty(&output) {
            let _ = std::fs::write(cache_file, content);
        }
    }

    Ok(output)
}

fn load_config(args: &CommonArgs) -> Result<AnalyzerConfig> {
    let config_path = args.config.clone().or_else(|| {
        let default_path = args.path.join("code-analyzer.toml");
        default_path.exists().then_some(default_path)
    });

    let Some(config_path) = config_path else {
        return Ok(AnalyzerConfig::default());
    };

    let content = std::fs::read_to_string(&config_path)
        .with_context(|| format!("Failed to read config {}", config_path.display()))?;
    toml::from_str(&content)
        .with_context(|| format!("Failed to parse config {}", config_path.display()))
}

fn analysis_fingerprint(
    root: &Path,
    languages: &[String],
    ignore: &[String],
    files: &[code_analyzer::detect::DiscoveredFile],
) -> u64 {
    let mut hasher = DefaultHasher::new();
    ANALYSIS_CACHE_VERSION.hash(&mut hasher);
    SCHEMA_VERSION.hash(&mut hasher);
    root.to_string_lossy().hash(&mut hasher);
    languages.hash(&mut hasher);
    ignore.hash(&mut hasher);

    let mut file_facts = files
        .iter()
        .map(|file| {
            let modified = std::fs::metadata(&file.path)
                .and_then(|metadata| metadata.modified())
                .ok()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|duration| duration.as_secs())
                .unwrap_or(0);
            (
                file.relative_path.to_string_lossy().to_string(),
                file.size,
                modified,
            )
        })
        .collect::<Vec<_>>();
    file_facts.sort();
    file_facts.hash(&mut hasher);
    hasher.finish()
}

fn limit_output(mut output: AnalysisOutput, limits: &LimitArgs) -> LimitedOutput {
    let mut truncated = TruncationInfo::default();

    if let Some(structure) = &mut output.structure {
        let total = structure.files.len();
        if total > limits.max_files {
            structure.files.truncate(limits.max_files);
            truncated.files = Some(format!("returned {} of {}", limits.max_files, total));
        }
    }

    if let Some(defs) = &mut output.definitions {
        let total = defs.functions.len();
        if total > limits.max_functions {
            defs.functions.truncate(limits.max_functions);
            truncated.functions = Some(format!("returned {} of {}", limits.max_functions, total));
        }

        let total = defs.classes.len();
        if total > limits.max_classes {
            defs.classes.truncate(limits.max_classes);
            truncated.classes = Some(format!("returned {} of {}", limits.max_classes, total));
        }
    }

    if let Some(calls) = &mut output.calls {
        let total = calls.edges.len();
        if total > limits.max_calls {
            calls.edges.truncate(limits.max_calls);
            truncated.calls = Some(format!("returned {} of {}", limits.max_calls, total));
        }
    }

    if let Some(imports) = &mut output.imports {
        let total = imports.edges.len();
        if total > limits.max_imports {
            imports.edges.truncate(limits.max_imports);
            truncated.imports = Some(format!("returned {} of {}", limits.max_imports, total));
        }
    }

    LimitedOutput {
        schema_version: SCHEMA_VERSION.to_string(),
        output,
        truncated,
    }
}

fn collect_symbols(output: &AnalysisOutput) -> Vec<SymbolInfo> {
    let mut symbols = Vec::new();

    if let Some(defs) = &output.definitions {
        for function in &defs.functions {
            symbols.push(symbol_from_function(function));
        }
        for class in &defs.classes {
            if !class.name.starts_with("impl@") {
                symbols.push(symbol_from_class(class));
            }
        }
    }

    symbols
}

fn symbol_from_function(function: &FunctionDef) -> SymbolInfo {
    SymbolInfo {
        name: function.name.clone(),
        kind: "function".to_string(),
        file: function.file.clone(),
        line: function.line,
        params: function.params.clone(),
    }
}

fn symbol_from_class(class: &ClassDef) -> SymbolInfo {
    SymbolInfo {
        name: class.name.clone(),
        kind: "class".to_string(),
        file: class.file.clone(),
        line: class.line,
        params: class.params.clone(),
    }
}

fn print_limited_items<T: Serialize>(items: Vec<T>, offset: usize, limit: usize) -> Result<()> {
    let total = items.len();
    let items = items
        .into_iter()
        .skip(offset)
        .take(limit)
        .collect::<Vec<_>>();
    let pagination = pagination(offset, limit, total, items.len());
    let result = QueryResult {
        schema_version: SCHEMA_VERSION.to_string(),
        total_matches: total,
        returned: items.len(),
        pagination,
        items,
    };
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}

fn symbol_matches(candidate: &str, query: &str, exact: bool) -> bool {
    if exact {
        candidate == query || candidate.rsplit("::").next() == Some(query)
    } else {
        candidate.to_lowercase().contains(&query.to_lowercase())
    }
}

enum CallRootResolution {
    Resolved(String),
    Ambiguous(Vec<String>),
}

fn resolve_call_root(calls: &[CallEdge], symbol: &str, exact: bool) -> Result<CallRootResolution> {
    let mut candidates = calls
        .iter()
        .flat_map(|edge| [&edge.from, &edge.to])
        .filter(|candidate| symbol_matches(candidate, symbol, exact))
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    candidates.sort();

    match candidates.len() {
        0 => Err(anyhow!("No call graph root matched symbol: {symbol}")),
        1 => Ok(CallRootResolution::Resolved(candidates.remove(0))),
        _ => Ok(CallRootResolution::Ambiguous(candidates)),
    }
}

fn call_graph_ambiguity_result(symbol: &str, candidates: Vec<String>) -> CallGraphAmbiguityResult {
    CallGraphAmbiguityResult {
        schema_version: SCHEMA_VERSION.to_string(),
        ambiguous: true,
        symbol: symbol.to_string(),
        candidate_count: candidates.len(),
        message: format!(
            "Multiple call graph roots matched `{symbol}`. Specify a language, file, or fully qualified root before answering."
        ),
        candidates,
    }
}

fn walk_call_graph(
    calls: &[CallEdge],
    root: &str,
    direction: Direction,
    depth: usize,
    offset: usize,
    limit: usize,
) -> (usize, Vec<CallEdge>) {
    let mut outgoing: HashMap<&str, Vec<&CallEdge>> = HashMap::new();
    let mut incoming: HashMap<&str, Vec<&CallEdge>> = HashMap::new();

    for edge in calls {
        outgoing.entry(&edge.from).or_default().push(edge);
        incoming.entry(&edge.to).or_default().push(edge);
    }

    let mut queue = VecDeque::from([(root.to_string(), 0usize)]);
    let mut visited_nodes = HashSet::from([root.to_string()]);
    let mut seen_edges = HashSet::new();
    let mut result = Vec::new();
    let mut total = 0;

    while let Some((node, current_depth)) = queue.pop_front() {
        if current_depth >= depth {
            continue;
        }

        let mut candidates = Vec::new();
        if matches!(direction, Direction::Outgoing | Direction::Both) {
            candidates.extend(outgoing.get(node.as_str()).into_iter().flatten().copied());
        }
        if matches!(direction, Direction::Incoming | Direction::Both) {
            candidates.extend(incoming.get(node.as_str()).into_iter().flatten().copied());
        }

        for edge in candidates {
            let key = format!("{}->{}:{}", edge.from, edge.to, edge.edge_type);
            if !seen_edges.insert(key) {
                continue;
            }

            if total >= offset && result.len() < limit {
                result.push(edge.clone());
            }
            total += 1;

            let next = if edge.from == node {
                &edge.to
            } else {
                &edge.from
            };
            if visited_nodes.insert(next.clone()) {
                queue.push_back((next.clone(), current_depth + 1));
            }
        }
    }

    (total, result)
}

fn walk_many_call_graph(
    calls: &[CallEdge],
    roots: &HashSet<String>,
    direction: Direction,
    depth: usize,
    limit: usize,
) -> (usize, Vec<CallEdge>) {
    let mut outgoing: HashMap<&str, Vec<&CallEdge>> = HashMap::new();
    let mut incoming: HashMap<&str, Vec<&CallEdge>> = HashMap::new();

    for edge in calls {
        outgoing.entry(&edge.from).or_default().push(edge);
        incoming.entry(&edge.to).or_default().push(edge);
    }

    let mut queue = roots
        .iter()
        .map(|root| (root.clone(), 0usize))
        .collect::<VecDeque<_>>();
    let mut visited_nodes = roots.clone();
    let mut seen_edges = HashSet::new();
    let mut result = Vec::new();
    let mut total = 0;

    while let Some((node, current_depth)) = queue.pop_front() {
        if current_depth >= depth {
            continue;
        }

        let mut candidates = Vec::new();
        if matches!(direction, Direction::Outgoing | Direction::Both) {
            candidates.extend(outgoing.get(node.as_str()).into_iter().flatten().copied());
        }
        if matches!(direction, Direction::Incoming | Direction::Both) {
            candidates.extend(incoming.get(node.as_str()).into_iter().flatten().copied());
        }

        for edge in candidates {
            let key = format!("{}->{}:{}", edge.from, edge.to, edge.edge_type);
            if !seen_edges.insert(key) {
                continue;
            }

            total += 1;
            if result.len() < limit {
                result.push(edge.clone());
            }

            let next = if edge.from == node {
                &edge.to
            } else {
                &edge.from
            };
            if visited_nodes.insert(next.clone()) {
                queue.push_back((next.clone(), current_depth + 1));
            }
        }
    }

    (total, result)
}

fn collect_incident_edges(
    calls: &[CallEdge],
    roots: &HashSet<String>,
    direction: Direction,
    depth: usize,
) -> Vec<CallEdge> {
    walk_many_call_graph(calls, roots, direction, depth, usize::MAX).1
}

fn impact_roots_from_files(
    symbols: &[SymbolInfo],
    files: &[PathBuf],
    project_root: &Path,
) -> Vec<ImpactRoot> {
    let normalized_files = files
        .iter()
        .map(|path| normalize_requested_path(path, project_root))
        .collect::<Vec<_>>();

    symbols
        .iter()
        .filter(|symbol| {
            normalized_files
                .iter()
                .any(|file| paths_match(&symbol.file, file))
        })
        .map(|symbol| impact_root_from_symbol(symbol, "file"))
        .collect()
}

fn impact_roots_from_symbols(
    symbols: &[SymbolInfo],
    requested_symbols: &[String],
    exact: bool,
) -> Vec<ImpactRoot> {
    symbols
        .iter()
        .filter(|symbol| {
            requested_symbols
                .iter()
                .any(|query| symbol_matches(&symbol.name, query, exact))
        })
        .map(|symbol| impact_root_from_symbol(symbol, "symbol"))
        .collect()
}

fn impact_root_from_symbol(symbol: &SymbolInfo, source: &str) -> ImpactRoot {
    ImpactRoot {
        id: format!("{}::{}", symbol.file, symbol.name),
        name: symbol.name.clone(),
        kind: symbol.kind.clone(),
        file: symbol.file.clone(),
        line: symbol.line,
        source: source.to_string(),
    }
}

fn normalize_requested_path(path: &Path, project_root: &Path) -> String {
    let absolute_candidate = if path.is_absolute() {
        path.to_path_buf()
    } else {
        project_root.join(path)
    };

    absolute_candidate
        .strip_prefix(project_root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn paths_match(symbol_file: &str, requested_file: &str) -> bool {
    let symbol_file = symbol_file.replace('\\', "/");
    let requested_file = requested_file.replace('\\', "/");
    symbol_file == requested_file || symbol_file.ends_with(&requested_file)
}

fn git_changed_files(project_root: &Path, git_ref: Option<&String>) -> Result<Vec<PathBuf>> {
    let mut command = ProcessCommand::new("git");
    command.arg("-C").arg(project_root);

    if let Some(git_ref) = git_ref {
        command.args(["diff", "--name-only", &format!("{git_ref}..HEAD")]);
    } else {
        command.args(["diff", "--name-only"]);
    }

    let output = command
        .output()
        .with_context(|| format!("Failed to run git under {}", project_root.display()))?;

    if !output.status.success() {
        return Err(anyhow!(
            "git diff failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }

    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(PathBuf::from)
        .collect())
}

fn collect_affected_files(
    roots: &[ImpactRoot],
    direct_callers: &[CallEdge],
    transitive_callers: &[CallEdge],
    callees: &[CallEdge],
) -> Vec<String> {
    let mut files = BTreeSet::new();

    for root in roots {
        files.insert(root.file.replace('\\', "/"));
    }

    for edge in direct_callers
        .iter()
        .chain(transitive_callers.iter())
        .chain(callees.iter())
    {
        files.insert(edge_file(&edge.from));
        files.insert(edge_file(&edge.to));
    }

    files.into_iter().filter(|file| !file.is_empty()).collect()
}

fn edge_file(edge_id: &str) -> String {
    edge_id
        .split("::")
        .next()
        .unwrap_or(edge_id)
        .replace('\\', "/")
}

fn edge_key(edge: &CallEdge) -> String {
    format!("{}->{}:{}", edge.from, edge.to, edge.edge_type)
}

fn collect_suggested_tests(symbols: &[SymbolInfo], affected_files: &[String]) -> Vec<SymbolInfo> {
    let affected = affected_files
        .iter()
        .map(|file| file.replace('\\', "/"))
        .collect::<Vec<_>>();
    let mut tests = symbols
        .iter()
        .filter(|symbol| {
            let file = symbol.file.replace('\\', "/");
            let name = symbol.name.to_lowercase();
            let looks_like_test = file.contains("test")
                || file.contains("spec")
                || name.starts_with("test_")
                || name.ends_with("_test");
            looks_like_test
                && affected
                    .iter()
                    .any(|affected_file| same_top_level_area(&file, affected_file))
        })
        .cloned()
        .collect::<Vec<_>>();

    tests.sort_by(|a, b| a.file.cmp(&b.file).then(a.line.cmp(&b.line)));
    tests.dedup_by(|a, b| a.file == b.file && a.name == b.name && a.line == b.line);
    tests
}

fn same_top_level_area(file: &str, affected_file: &str) -> bool {
    let first = file.split('/').next().unwrap_or(file);
    let second = affected_file.split('/').next().unwrap_or(affected_file);
    first == second
        || file.contains("test")
        || file.contains("spec")
        || affected_file.contains("test")
        || affected_file.contains("spec")
}

fn limit_impact_result(mut result: ImpactResult, limit: usize) -> ImpactResult {
    truncate_vec(&mut result.roots, limit, &mut result.truncated.roots);
    truncate_vec(
        &mut result.direct_callers,
        limit,
        &mut result.truncated.direct_callers,
    );
    truncate_vec(
        &mut result.transitive_callers,
        limit,
        &mut result.truncated.transitive_callers,
    );
    truncate_vec(&mut result.callees, limit, &mut result.truncated.callees);
    truncate_vec(
        &mut result.affected_files,
        limit,
        &mut result.truncated.affected_files,
    );
    truncate_vec(
        &mut result.suggested_tests,
        limit,
        &mut result.truncated.suggested_tests,
    );
    result
}

fn build_codebase_map(output: &AnalysisOutput, limit: usize) -> CodebaseMap {
    let symbols = collect_symbols(output);
    let calls = canonical_call_edges(output);
    let imports = output
        .imports
        .as_ref()
        .map(|imports| imports.edges.len())
        .unwrap_or(0);
    let files = output
        .structure
        .as_ref()
        .map(|structure| structure.files.as_slice())
        .unwrap_or(&[]);

    let mut incoming: HashMap<String, usize> = HashMap::new();
    let mut outgoing: HashMap<String, usize> = HashMap::new();
    for call in &calls {
        *outgoing.entry(call.from.clone()).or_default() += 1;
        *incoming.entry(call.to.clone()).or_default() += 1;
    }

    let mut modules = build_module_summaries(files, &symbols, &calls);
    let mut entrypoints = symbols
        .iter()
        .filter(|symbol| {
            let id = symbol_id(symbol);
            (!incoming.contains_key(&id) && outgoing.contains_key(&id))
                || is_named_entrypoint_symbol(symbol)
        })
        .cloned()
        .collect::<Vec<_>>();
    entrypoints.sort_by(|a, b| a.file.cmp(&b.file).then(a.line.cmp(&b.line)));
    entrypoints.dedup_by(|a, b| a.file == b.file && a.name == b.name && a.line == b.line);

    let mut core_symbols = symbols
        .iter()
        .map(|symbol| {
            let id = symbol_id(symbol);
            let incoming_count = incoming.get(&id).copied().unwrap_or(0);
            let outgoing_count = outgoing.get(&id).copied().unwrap_or(0);
            SymbolDegree {
                id,
                name: symbol.name.clone(),
                file: symbol.file.clone(),
                kind: symbol.kind.clone(),
                incoming: incoming_count,
                outgoing: outgoing_count,
                total: incoming_count + outgoing_count,
            }
        })
        .filter(|symbol| symbol.total > 0)
        .collect::<Vec<_>>();
    core_symbols.sort_by(|a, b| {
        b.total
            .cmp(&a.total)
            .then(b.incoming.cmp(&a.incoming))
            .then(a.file.cmp(&b.file))
            .then(a.name.cmp(&b.name))
    });

    let mut hotspot_files = build_file_hotspots(files, &symbols, &calls);
    let mut isolated_symbols = symbols
        .iter()
        .filter(|symbol| {
            let id = symbol_id(symbol);
            !incoming.contains_key(&id) && !outgoing.contains_key(&id)
        })
        .cloned()
        .collect::<Vec<_>>();
    isolated_symbols.sort_by(|a, b| a.file.cmp(&b.file).then(a.line.cmp(&b.line)));

    let module_count = modules.len();
    let total_files = files.len();
    let total_functions = symbols
        .iter()
        .filter(|symbol| symbol.kind == "function")
        .count();
    let total_classes = symbols
        .iter()
        .filter(|symbol| symbol.kind == "class")
        .count();

    let mut truncated = MapTruncation::default();
    truncate_vec(&mut modules, limit, &mut truncated.modules);
    truncate_vec(&mut entrypoints, limit, &mut truncated.entrypoints);
    truncate_vec(&mut core_symbols, limit, &mut truncated.core_symbols);
    truncate_vec(&mut hotspot_files, limit, &mut truncated.hotspot_files);
    truncate_vec(
        &mut isolated_symbols,
        limit,
        &mut truncated.isolated_symbols,
    );

    CodebaseMap {
        schema_version: SCHEMA_VERSION.to_string(),
        summary: MapSummary {
            path: output.meta.path.clone(),
            languages: output.meta.languages.clone(),
            total_files,
            total_functions,
            total_classes,
            total_calls: calls.len(),
            total_imports: imports,
            module_count,
        },
        modules,
        entrypoints,
        core_symbols,
        hotspot_files,
        isolated_symbols,
        truncated,
    }
}

fn is_named_entrypoint_symbol(symbol: &SymbolInfo) -> bool {
    symbol.kind == "function" && matches!(symbol.name.as_str(), "main" | "Run" | "start" | "boot")
}

fn resolve_calls(output: &AnalysisOutput, limit: usize, full: bool) -> ResolveOutput {
    let symbols = collect_symbols(output);
    let calls = output
        .calls
        .as_ref()
        .map(|calls| calls.edges.as_slice())
        .unwrap_or(&[]);
    let imports = output
        .imports
        .as_ref()
        .map(|imports| imports.edges.as_slice())
        .unwrap_or(&[]);
    let index = SymbolIndex::new(&symbols, imports);

    let mut resolved_edges = Vec::new();
    let mut ambiguous_edges = Vec::new();
    let mut unresolved_edges = Vec::new();

    for call in calls {
        match index.resolve(call) {
            Resolution::Resolved {
                resolved_to,
                resolution,
                confidence,
            } => resolved_edges.push(ResolvedCallEdge {
                from: call.from.clone(),
                original_to: call.to.clone(),
                resolved_to,
                edge_type: call.edge_type.clone(),
                resolution,
                confidence,
                line: call.line,
                col: call.col,
            }),
            Resolution::Ambiguous { candidates } => ambiguous_edges.push(AmbiguousCallEdge {
                from: call.from.clone(),
                original_to: call.to.clone(),
                candidates,
                edge_type: call.edge_type.clone(),
                line: call.line,
                col: call.col,
            }),
            Resolution::Unresolved => unresolved_edges.push(UnresolvedCallEdge {
                from: call.from.clone(),
                original_to: call.to.clone(),
                edge_type: call.edge_type.clone(),
                line: call.line,
                col: call.col,
            }),
        }
    }

    resolved_edges.sort_by(|a, b| {
        a.from
            .cmp(&b.from)
            .then(a.original_to.cmp(&b.original_to))
            .then(a.resolved_to.cmp(&b.resolved_to))
    });
    ambiguous_edges.sort_by(|a, b| a.from.cmp(&b.from).then(a.original_to.cmp(&b.original_to)));
    unresolved_edges.sort_by(|a, b| a.from.cmp(&b.from).then(a.original_to.cmp(&b.original_to)));

    let mut result = ResolveOutput {
        schema_version: SCHEMA_VERSION.to_string(),
        summary: ResolveSummary {
            total_calls: calls.len(),
            resolved: resolved_edges.len(),
            ambiguous: ambiguous_edges.len(),
            unresolved: unresolved_edges.len(),
        },
        resolved_edges,
        ambiguous_edges,
        unresolved_edges,
        truncated: ResolveTruncation::default(),
    };

    if !full {
        truncate_vec(
            &mut result.resolved_edges,
            limit,
            &mut result.truncated.resolved_edges,
        );
        truncate_vec(
            &mut result.ambiguous_edges,
            limit,
            &mut result.truncated.ambiguous_edges,
        );
        truncate_vec(
            &mut result.unresolved_edges,
            limit,
            &mut result.truncated.unresolved_edges,
        );
    }

    result
}

fn canonical_call_edges(output: &AnalysisOutput) -> Vec<CallEdge> {
    let resolved = resolve_calls(output, usize::MAX, true);
    let mut edges = Vec::new();

    edges.extend(resolved.resolved_edges.into_iter().map(|edge| CallEdge {
        from: edge.from,
        to: edge.resolved_to,
        edge_type: edge.edge_type,
        line: edge.line,
        col: edge.col,
    }));
    edges.extend(resolved.ambiguous_edges.into_iter().map(|edge| CallEdge {
        from: edge.from,
        to: edge.original_to,
        edge_type: edge.edge_type,
        line: edge.line,
        col: edge.col,
    }));
    edges.extend(resolved.unresolved_edges.into_iter().map(|edge| CallEdge {
        from: edge.from,
        to: edge.original_to,
        edge_type: edge.edge_type,
        line: edge.line,
        col: edge.col,
    }));
    edges.sort_by(|a, b| {
        a.from
            .cmp(&b.from)
            .then(a.to.cmp(&b.to))
            .then(a.edge_type.cmp(&b.edge_type))
    });
    edges.dedup_by(|a, b| {
        a.from == b.from && a.to == b.to && a.edge_type == b.edge_type && a.line == b.line
    });
    edges
}

fn build_review_output(
    output: &AnalysisOutput,
    changed_files: &[PathBuf],
    project_root: &Path,
    depth: usize,
    limit: usize,
) -> ReviewOutput {
    let symbols = collect_symbols(output);
    let calls = canonical_call_edges(output);
    let mut roots = impact_roots_from_files(&symbols, changed_files, project_root);
    roots.sort_by(|a, b| a.id.cmp(&b.id));
    roots.dedup_by(|a, b| a.id == b.id);

    let root_ids = roots
        .iter()
        .map(|root| root.id.clone())
        .collect::<HashSet<_>>();
    let direct_callers = collect_incident_edges(&calls, &root_ids, Direction::Incoming, 1);
    let (_, mut transitive_callers) =
        walk_many_call_graph(&calls, &root_ids, Direction::Incoming, depth, usize::MAX);
    let direct_keys = direct_callers.iter().map(edge_key).collect::<HashSet<_>>();
    transitive_callers.retain(|edge| !direct_keys.contains(&edge_key(edge)));
    let (_, callees) =
        walk_many_call_graph(&calls, &root_ids, Direction::Outgoing, depth, usize::MAX);
    let affected_files =
        collect_affected_files(&roots, &direct_callers, &transitive_callers, &callees);
    let suggested_tests = collect_suggested_tests(&symbols, &affected_files);
    let resolver = resolve_calls(output, 0, true);
    let changed_files = normalize_changed_files(changed_files, project_root);
    let risk = assess_review_risk(
        &changed_files,
        &roots,
        &affected_files,
        &suggested_tests,
        &resolver.summary,
    );
    let mut notes = Vec::new();
    if suggested_tests.is_empty() {
        notes.push("No nearby test symbols were detected; choose tests manually.".to_string());
    }
    if resolver.summary.total_calls > 0 {
        let unresolved_pct = resolver.summary.unresolved * 100 / resolver.summary.total_calls;
        if unresolved_pct > 50 {
            notes.push(format!(
                "Resolver left {unresolved_pct}% of call edges unresolved; dynamic or external calls may be underrepresented."
            ));
        }
    }

    let mut result = ReviewOutput {
        schema_version: SCHEMA_VERSION.to_string(),
        changed_files,
        changed_roots: roots,
        impact_summary: ImpactSummary {
            root_count: root_ids.len(),
            direct_caller_count: direct_callers.len(),
            transitive_caller_count: transitive_callers.len(),
            callee_count: callees.len(),
            affected_file_count: affected_files.len(),
            suggested_test_count: suggested_tests.len(),
        },
        affected_files,
        suggested_tests,
        resolver_summary: resolver.summary,
        risk,
        notes,
        truncated: ReviewTruncation::default(),
    };
    truncate_vec(
        &mut result.changed_roots,
        limit,
        &mut result.truncated.changed_roots,
    );
    truncate_vec(
        &mut result.affected_files,
        limit,
        &mut result.truncated.affected_files,
    );
    truncate_vec(
        &mut result.suggested_tests,
        limit,
        &mut result.truncated.suggested_tests,
    );
    result
}

fn build_context_output(output: &AnalysisOutput, query: &str, limit: usize) -> ContextOutput {
    let terms = query_terms(query);
    let symbols = collect_symbols(output);
    let calls = canonical_call_edges(output);

    let mut symbol_scores = symbols
        .iter()
        .filter_map(|symbol| score_symbol(symbol, &terms))
        .collect::<Vec<_>>();
    symbol_scores.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then(a.file.cmp(&b.file))
            .then(a.line.cmp(&b.line))
    });

    let mut file_scores = score_files(output, &terms, &symbol_scores);
    let selected_symbol_ids = symbol_scores
        .iter()
        .take(limit)
        .map(|symbol| format!("{}::{}", symbol.file, symbol.name))
        .collect::<HashSet<_>>();
    let call_edges = calls
        .iter()
        .filter(|edge| {
            selected_symbol_ids.contains(&edge.from) || selected_symbol_ids.contains(&edge.to)
        })
        .take(limit)
        .cloned()
        .collect::<Vec<_>>();
    add_call_edge_files(&mut file_scores, &call_edges);
    file_scores.sort_by(|a, b| b.score.cmp(&a.score).then(a.file.cmp(&b.file)));

    symbol_scores.truncate(limit);
    file_scores.truncate(limit);

    ContextOutput {
        schema_version: SCHEMA_VERSION.to_string(),
        query: query.to_string(),
        terms,
        recommended_files: file_scores,
        recommended_symbols: symbol_scores,
        call_edges,
    }
}

fn render_report(output: &AnalysisOutput, limit: usize) -> String {
    let map = build_codebase_map(output, limit);
    let resolver = resolve_calls(output, limit, false);
    let mut out = String::new();
    out.push_str("# Codebase Report\n\n");
    out.push_str("## Summary\n\n");
    out.push_str(&format!("- Path: `{}`\n", map.summary.path));
    out.push_str(&format!(
        "- Languages: `{}`\n",
        map.summary.languages.join(", ")
    ));
    out.push_str(&format!("- Files: {}\n", map.summary.total_files));
    out.push_str(&format!("- Functions: {}\n", map.summary.total_functions));
    out.push_str(&format!("- Classes: {}\n", map.summary.total_classes));
    out.push_str(&format!("- Calls: {}\n", map.summary.total_calls));
    out.push_str(&format!(
        "- Resolver: {} resolved, {} ambiguous, {} unresolved\n\n",
        resolver.summary.resolved, resolver.summary.ambiguous, resolver.summary.unresolved
    ));

    out.push_str("## Modules\n\n");
    for module in &map.modules {
        out.push_str(&format!(
            "- `{}`: {} files, {} functions, {} classes, {} calls\n",
            module.path, module.files, module.functions, module.classes, module.calls
        ));
    }

    out.push_str("\n## Entry Points\n\n");
    for symbol in &map.entrypoints {
        out.push_str(&format!(
            "- `{}` in `{}`:{}\n",
            symbol.name, symbol.file, symbol.line
        ));
    }

    out.push_str("\n## Core Symbols\n\n");
    for symbol in &map.core_symbols {
        out.push_str(&format!(
            "- `{}` in `{}`: {} incoming, {} outgoing\n",
            symbol.name, symbol.file, symbol.incoming, symbol.outgoing
        ));
    }

    out.push_str("\n## Hotspot Files\n\n");
    for file in &map.hotspot_files {
        out.push_str(&format!(
            "- `{}`: score {}, {} functions, {} classes\n",
            file.file, file.total, file.functions, file.classes
        ));
    }

    out.push_str("\n## Notes\n\n");
    out.push_str("- This report is generated from static structure extraction and best-effort call analysis.\n");
    out.push_str("- Dynamic dispatch, generated code, and runtime imports may be incomplete.\n");
    out
}

fn render_html_report(output: &AnalysisOutput, limit: usize) -> String {
    let map = build_codebase_map(output, limit);
    let resolver = resolve_calls(output, limit, false);
    let mut html = String::from(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>Codebase Report</title>",
    );
    html.push_str(
        "<style>body{font-family:Arial,sans-serif;margin:32px;line-height:1.45;color:#222}\
         h1,h2{margin-top:24px}table{border-collapse:collapse;width:100%;margin:12px 0}\
         th,td{border:1px solid #ddd;padding:6px 8px;text-align:left}th{background:#f6f6f6}\
         code{background:#f3f3f3;padding:1px 4px}</style></head><body>",
    );
    html.push_str("<h1>Codebase Report</h1>");
    html.push_str("<h2>Summary</h2><table><tbody>");
    for (label, value) in [
        ("Path", map.summary.path.clone()),
        ("Languages", map.summary.languages.join(", ")),
        ("Files", map.summary.total_files.to_string()),
        ("Functions", map.summary.total_functions.to_string()),
        ("Classes", map.summary.total_classes.to_string()),
        ("Calls", map.summary.total_calls.to_string()),
        (
            "Resolver",
            format!(
                "{} resolved, {} ambiguous, {} unresolved",
                resolver.summary.resolved, resolver.summary.ambiguous, resolver.summary.unresolved
            ),
        ),
    ] {
        html.push_str(&format!(
            "<tr><th>{}</th><td>{}</td></tr>",
            escape_html(label),
            escape_html(&value)
        ));
    }
    html.push_str("</tbody></table>");

    html.push_str("<h2>Modules</h2><table><thead><tr><th>Module</th><th>Files</th><th>Functions</th><th>Calls</th></tr></thead><tbody>");
    for module in &map.modules {
        html.push_str(&format!(
            "<tr><td><code>{}</code></td><td>{}</td><td>{}</td><td>{}</td></tr>",
            escape_html(&module.path),
            module.files,
            module.functions,
            module.calls
        ));
    }
    html.push_str("</tbody></table>");

    html.push_str("<h2>Core Symbols</h2><table><thead><tr><th>Name</th><th>File</th><th>Total</th></tr></thead><tbody>");
    for symbol in &map.core_symbols {
        html.push_str(&format!(
            "<tr><td><code>{}</code></td><td>{}</td><td>{}</td></tr>",
            escape_html(&symbol.name),
            escape_html(&symbol.file),
            symbol.total
        ));
    }
    html.push_str("</tbody></table>");

    html.push_str(
        "<h2>Hotspot Files</h2><table><thead><tr><th>File</th><th>Score</th></tr></thead><tbody>",
    );
    for file in &map.hotspot_files {
        html.push_str(&format!(
            "<tr><td><code>{}</code></td><td>{}</td></tr>",
            escape_html(&file.file),
            file.total
        ));
    }
    html.push_str("</tbody></table>");
    html.push_str("<p>This report is generated from static structure extraction and best-effort call analysis.</p>");
    html.push_str("</body></html>");
    html
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn render_impact_markdown(result: &ImpactResult) -> String {
    let mut out = String::from("# Impact Analysis\n\n");
    out.push_str("## Summary\n\n");
    out.push_str(&format!("- Roots: {}\n", result.summary.root_count));
    out.push_str(&format!(
        "- Direct callers: {}\n",
        result.summary.direct_caller_count
    ));
    out.push_str(&format!(
        "- Transitive callers: {}\n",
        result.summary.transitive_caller_count
    ));
    out.push_str(&format!("- Callees: {}\n", result.summary.callee_count));
    out.push_str(&format!(
        "- Affected files: {}\n\n",
        result.summary.affected_file_count
    ));

    out.push_str("## Roots\n\n");
    for root in &result.roots {
        out.push_str(&format!(
            "- `{}` in `{}`:{}\n",
            root.name, root.file, root.line
        ));
    }

    out.push_str("\n## Affected Files\n\n");
    for file in &result.affected_files {
        out.push_str(&format!("- `{file}`\n"));
    }

    out.push_str("\n## Suggested Tests\n\n");
    for test in &result.suggested_tests {
        out.push_str(&format!(
            "- `{}` in `{}`:{}\n",
            test.name, test.file, test.line
        ));
    }
    out
}

fn render_map_markdown(map: &CodebaseMap) -> String {
    let mut out = String::from("# Codebase Map\n\n");
    out.push_str("## Summary\n\n");
    out.push_str(&format!("- Files: {}\n", map.summary.total_files));
    out.push_str(&format!("- Functions: {}\n", map.summary.total_functions));
    out.push_str(&format!("- Classes: {}\n", map.summary.total_classes));
    out.push_str(&format!("- Calls: {}\n\n", map.summary.total_calls));

    out.push_str("## Modules\n\n");
    for module in &map.modules {
        out.push_str(&format!(
            "- `{}`: {} files, {} functions, {} calls\n",
            module.path, module.files, module.functions, module.calls
        ));
    }

    out.push_str("\n## Core Symbols\n\n");
    for symbol in &map.core_symbols {
        out.push_str(&format!(
            "- `{}` in `{}`: total degree {}\n",
            symbol.name, symbol.file, symbol.total
        ));
    }
    out
}

fn render_review_markdown(review: &ReviewOutput) -> String {
    let mut out = String::from("# Review Analysis\n\n");
    out.push_str("## Risk\n\n");
    out.push_str(&format!(
        "- Level: `{}`\n- Score: {}\n",
        review.risk.level, review.risk.score
    ));
    for reason in &review.risk.reasons {
        out.push_str(&format!("- Reason: {reason}\n"));
    }

    out.push_str("\n## Changed Files\n\n");
    for file in &review.changed_files {
        out.push_str(&format!("- `{file}`\n"));
    }

    out.push_str("\n## Affected Files\n\n");
    for file in &review.affected_files {
        out.push_str(&format!("- `{file}`\n"));
    }

    out.push_str("\n## Notes\n\n");
    for note in &review.notes {
        out.push_str(&format!("- {note}\n"));
    }
    out
}

fn render_review_sarif(review: &ReviewOutput) -> Result<String> {
    let level = match review.risk.level.as_str() {
        "high" => "error",
        "medium" => "warning",
        _ => "note",
    };
    let message = if review.risk.reasons.is_empty() {
        format!("Code analyzer review risk: {}", review.risk.level)
    } else {
        format!(
            "Code analyzer review risk: {} ({})",
            review.risk.level,
            review.risk.reasons.join("; ")
        )
    };
    let locations = review
        .changed_files
        .iter()
        .map(|file| {
            serde_json::json!({
                "physicalLocation": {
                    "artifactLocation": {
                        "uri": file
                    }
                }
            })
        })
        .collect::<Vec<_>>();
    let sarif = serde_json::json!({
        "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
        "version": "2.1.0",
        "runs": [{
            "tool": {
                "driver": {
                    "name": "code-analyzer",
                    "informationUri": "https://github.com/",
                    "rules": [{
                        "id": "code-analyzer.review-risk",
                        "name": "Review risk",
                        "shortDescription": {
                            "text": "Structural review risk from code-analyzer"
                        }
                    }]
                }
            },
            "results": [{
                "ruleId": "code-analyzer.review-risk",
                "level": level,
                "message": {
                    "text": message
                },
                "locations": locations
            }]
        }]
    });
    Ok(serde_json::to_string_pretty(&sarif)?)
}

fn risk_level_value(level: &str) -> RiskLevel {
    match level {
        "high" => RiskLevel::High,
        "medium" => RiskLevel::Medium,
        _ => RiskLevel::Low,
    }
}

struct SymbolIndex {
    by_id: HashMap<String, SymbolInfo>,
    by_name: HashMap<String, Vec<SymbolInfo>>,
    by_file_and_name: HashMap<(String, String), SymbolInfo>,
    imports_by_file_and_symbol: HashMap<(String, String), Vec<String>>,
    imports_by_file: HashMap<String, Vec<String>>,
}

enum Resolution {
    Resolved {
        resolved_to: String,
        resolution: String,
        confidence: String,
    },
    Ambiguous {
        candidates: Vec<String>,
    },
    Unresolved,
}

impl SymbolIndex {
    fn new(symbols: &[SymbolInfo], imports: &[ImportEdge]) -> Self {
        let mut by_id = HashMap::new();
        let mut by_name = HashMap::<String, Vec<SymbolInfo>>::new();
        let mut by_file_and_name = HashMap::new();
        let mut imports_by_file_and_symbol = HashMap::<(String, String), Vec<String>>::new();
        let mut imports_by_file = HashMap::<String, Vec<String>>::new();

        for symbol in symbols {
            let id = symbol_id(symbol);
            let normalized_id = id.replace('\\', "/");
            let name = symbol.name.clone();
            let file = symbol.file.replace('\\', "/");
            by_id.insert(id.clone(), symbol.clone());
            by_id.insert(normalized_id, symbol.clone());
            by_name
                .entry(name.clone())
                .or_default()
                .push(symbol.clone());
            by_file_and_name.insert((file, name), symbol.clone());
        }

        for import in imports {
            let file = import.from.replace('\\', "/");
            let symbol = call_target_name(&import.symbol);
            imports_by_file_and_symbol
                .entry((file, symbol))
                .or_default()
                .push(import.to.clone());
            imports_by_file
                .entry(import.from.replace('\\', "/"))
                .or_default()
                .push(import.to.clone());
        }

        Self {
            by_id,
            by_name,
            by_file_and_name,
            imports_by_file_and_symbol,
            imports_by_file,
        }
    }

    fn resolve(&self, call: &CallEdge) -> Resolution {
        let normalized_to = call.to.replace('\\', "/");
        if self.by_id.contains_key(&normalized_to) || self.by_id.contains_key(&call.to) {
            return Resolution::Resolved {
                resolved_to: call.to.clone(),
                resolution: "exact_id".to_string(),
                confidence: "high".to_string(),
            };
        }

        let caller_file = edge_file(&call.from);
        let target = CallTarget::new(&call.to, &caller_file);
        let target_name = target.name.clone();

        if target.allows_name_resolution() {
            if let Some(symbol) = self
                .by_file_and_name
                .get(&(caller_file.clone(), target_name.clone()))
            {
                return Resolution::Resolved {
                    resolved_to: symbol_id(symbol),
                    resolution: "same_file_name".to_string(),
                    confidence: "high".to_string(),
                };
            }

            if let Some(resolution) = self.resolve_imported_symbol(&caller_file, &target_name) {
                return resolution;
            }
        }

        if let Some(resolution) = self.resolve_qualified_imported_symbol(&caller_file, &target) {
            return resolution;
        }

        if let Some(symbol) = self.resolve_by_path_suffix(&target) {
            return Resolution::Resolved {
                resolved_to: symbol_id(symbol),
                resolution: "path_suffix".to_string(),
                confidence: "medium".to_string(),
            };
        }

        if !target.allows_name_resolution() {
            return Resolution::Unresolved;
        }

        match self.by_name.get(&target_name).map(Vec::as_slice) {
            Some([symbol]) => Resolution::Resolved {
                resolved_to: symbol_id(symbol),
                resolution: "unique_name".to_string(),
                confidence: "medium".to_string(),
            },
            Some(symbols) if !symbols.is_empty() => Resolution::Ambiguous {
                candidates: symbols.iter().map(symbol_id).collect(),
            },
            _ => Resolution::Unresolved,
        }
    }

    fn resolve_by_path_suffix(&self, target: &CallTarget) -> Option<&SymbolInfo> {
        if target.qualifier_parts.is_empty() || target.allows_name_resolution() {
            return None;
        }

        self.resolve_by_qualifier_parts(&target.qualifier_parts, &target.name)
    }

    fn resolve_imported_symbol(&self, caller_file: &str, target_name: &str) -> Option<Resolution> {
        let mut imports = self
            .imports_by_file_and_symbol
            .get(&(caller_file.to_string(), target_name.to_string()))
            .cloned()
            .unwrap_or_default();
        let glob_imports = self
            .imports_by_file_and_symbol
            .get(&(caller_file.to_string(), "*".to_string()))
            .cloned()
            .unwrap_or_default();
        imports.extend(glob_imports);
        let all_imports = self
            .imports_by_file
            .get(caller_file)
            .cloned()
            .unwrap_or_default();
        imports.extend(all_imports);
        if imports.is_empty() {
            return None;
        }
        imports.sort();
        imports.dedup();
        let mut candidates = Vec::new();

        for import in &imports {
            if let Some(symbol) = self.resolve_relative_import(caller_file, import, target_name) {
                candidates.push(symbol_id(symbol));
                continue;
            }
            if let Some(symbol) = self.resolve_python_import(caller_file, import, target_name) {
                candidates.push(symbol_id(symbol));
                continue;
            }
            if let Some(symbol) = self.resolve_rust_import(caller_file, import, target_name) {
                candidates.push(symbol_id(symbol));
                continue;
            }
            if let Some(symbol) = self.resolve_rust_module_symbol(caller_file, import, target_name)
            {
                candidates.push(symbol_id(symbol));
                continue;
            }

            let import_target = CallTarget::new(import, "");
            if let Some(symbol) =
                self.resolve_by_qualifier_parts(&import_target.qualifier_parts, &import_target.name)
            {
                candidates.push(symbol_id(symbol));
            }
        }

        candidates.sort();
        candidates.dedup();

        match candidates.as_slice() {
            [resolved_to] => Some(Resolution::Resolved {
                resolved_to: resolved_to.clone(),
                resolution: "imported_symbol".to_string(),
                confidence: "high".to_string(),
            }),
            [] => None,
            _ => Some(Resolution::Ambiguous { candidates }),
        }
    }

    fn resolve_qualified_imported_symbol(
        &self,
        caller_file: &str,
        target: &CallTarget,
    ) -> Option<Resolution> {
        let [qualifier] = target.qualifier_parts.as_slice() else {
            return None;
        };
        let imports = self
            .imports_by_file_and_symbol
            .get(&(caller_file.to_string(), qualifier.to_string()))?;
        let mut candidates = Vec::new();

        for import in imports {
            if let Some(symbol) = self.resolve_imported_module_member(import, &target.name) {
                candidates.push(symbol_id(symbol));
            }
        }

        candidates.sort();
        candidates.dedup();
        match candidates.as_slice() {
            [resolved_to] => Some(Resolution::Resolved {
                resolved_to: resolved_to.clone(),
                resolution: "imported_symbol".to_string(),
                confidence: "high".to_string(),
            }),
            [] => None,
            _ => Some(Resolution::Ambiguous { candidates }),
        }
    }

    fn resolve_imported_module_member(
        &self,
        import: &str,
        target_name: &str,
    ) -> Option<&SymbolInfo> {
        let module_tail = import
            .replace('\\', "/")
            .split('/')
            .filter(|part| !part.is_empty())
            .last()?
            .to_string();
        let matches = self
            .by_name
            .get(target_name)?
            .iter()
            .filter(|symbol| {
                let file = symbol.file.replace('\\', "/");
                file.ends_with(&format!("{module_tail}.go"))
                    || file.ends_with(&format!("{module_tail}/mod.go"))
                    || file.starts_with(&format!("{module_tail}/"))
                    || file.contains(&format!("/{module_tail}/"))
            })
            .collect::<Vec<_>>();

        match matches.as_slice() {
            [symbol] => Some(*symbol),
            _ => None,
        }
    }

    fn resolve_rust_module_symbol(
        &self,
        caller_file: &str,
        import: &str,
        target_name: &str,
    ) -> Option<&SymbolInfo> {
        let parts = rust_path_parts(import);
        let candidates = rust_module_file_candidates(caller_file, &parts);
        let matches = candidates
            .iter()
            .filter_map(|file| {
                self.by_file_and_name
                    .get(&(file.clone(), target_name.to_string()))
            })
            .collect::<Vec<_>>();

        match matches.as_slice() {
            [symbol] => Some(*symbol),
            _ => None,
        }
    }

    fn resolve_rust_import(
        &self,
        caller_file: &str,
        import: &str,
        target_name: &str,
    ) -> Option<&SymbolInfo> {
        let target = CallTarget::new(import, "");
        if target.name != target_name {
            return None;
        }

        let candidates = rust_module_file_candidates(caller_file, &target.qualifier_parts);
        let matches = candidates
            .iter()
            .filter_map(|file| {
                self.by_file_and_name
                    .get(&(file.clone(), target_name.to_string()))
            })
            .collect::<Vec<_>>();

        match matches.as_slice() {
            [symbol] => Some(*symbol),
            _ => None,
        }
    }

    fn resolve_relative_import(
        &self,
        caller_file: &str,
        import: &str,
        target_name: &str,
    ) -> Option<&SymbolInfo> {
        if !import.starts_with('.') {
            return None;
        }

        let caller_dir = caller_file
            .replace('\\', "/")
            .rsplit_once('/')
            .map(|(dir, _)| dir.to_string())
            .unwrap_or_default();
        let normalized = normalize_relative_module_path(&caller_dir, import);
        let candidates = js_module_file_candidates(&normalized);

        let matches = candidates
            .iter()
            .filter_map(|file| {
                self.by_file_and_name
                    .get(&(file.clone(), target_name.to_string()))
            })
            .collect::<Vec<_>>();

        match matches.as_slice() {
            [symbol] => Some(*symbol),
            _ => None,
        }
    }

    fn resolve_python_import(
        &self,
        caller_file: &str,
        import: &str,
        target_name: &str,
    ) -> Option<&SymbolInfo> {
        let caller_dir = caller_file
            .replace('\\', "/")
            .rsplit_once('/')
            .map(|(dir, _)| dir.to_string())
            .unwrap_or_default();
        let module = import.replace('.', "/");
        let candidates = python_module_file_candidates(&caller_dir, &module);

        let matches = candidates
            .iter()
            .filter_map(|file| {
                self.by_file_and_name
                    .get(&(file.clone(), target_name.to_string()))
            })
            .collect::<Vec<_>>();

        match matches.as_slice() {
            [symbol] => Some(*symbol),
            _ => None,
        }
    }

    fn resolve_by_qualifier_parts(
        &self,
        qualifier_parts: &[String],
        target_name: &str,
    ) -> Option<&SymbolInfo> {
        let qualifier_parts = normalize_rust_qualifier(qualifier_parts);
        if qualifier_parts.is_empty() {
            return None;
        }

        let qualifier = qualifier_parts.join("/");
        let matches = self
            .by_name
            .get(target_name)?
            .iter()
            .filter(|symbol| {
                let file = symbol.file.replace('\\', "/");
                file.ends_with(&format!("{qualifier}.rs"))
                    || file.ends_with(&format!("{qualifier}.go"))
                    || file.ends_with(&format!("{qualifier}.java"))
                    || file.ends_with(&format!("{qualifier}/mod.rs"))
                    || file.starts_with(&format!("{qualifier}/"))
                    || file.contains(&format!("/{qualifier}/"))
            })
            .collect::<Vec<_>>();

        match matches.as_slice() {
            [symbol] => Some(*symbol),
            _ => None,
        }
    }
}

struct CallTarget {
    name: String,
    qualifier_parts: Vec<String>,
}

impl CallTarget {
    fn new(target: &str, caller_file: &str) -> Self {
        let normalized = target.replace('\\', "/");
        let normalized_caller_file = caller_file.replace('\\', "/");
        let without_file = normalized
            .strip_prefix(&format!("{normalized_caller_file}::"))
            .unwrap_or(&normalized);
        let parts = without_file
            .split("::")
            .filter(|part| !part.is_empty())
            .map(ToString::to_string)
            .collect::<Vec<_>>();

        if parts.is_empty() {
            return Self {
                name: call_target_name(without_file),
                qualifier_parts: Vec::new(),
            };
        }

        let last_part = parts.last().map(String::as_str).unwrap_or(without_file);
        let mut qualifier_parts = parts[..parts.len().saturating_sub(1)].to_vec();
        let dot_parts = last_part
            .split('.')
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>();
        let name = if dot_parts.len() > 1 {
            qualifier_parts.extend(
                dot_parts[..dot_parts.len().saturating_sub(1)]
                    .iter()
                    .map(|part| (*part).to_string()),
            );
            call_target_name(dot_parts.last().copied().unwrap_or(last_part))
        } else {
            call_target_name(last_part)
        };
        Self {
            name,
            qualifier_parts,
        }
    }

    fn allows_name_resolution(&self) -> bool {
        self.qualifier_parts.is_empty()
            || matches!(
                self.qualifier_parts.as_slice(),
                [part] if part == "self" || part == "Self" || part == "super"
            )
    }
}

fn call_target_name(target: &str) -> String {
    target
        .rsplit('.')
        .next()
        .unwrap_or(target)
        .split('(')
        .next()
        .unwrap_or(target)
        .trim()
        .to_string()
}

fn normalize_rust_qualifier(parts: &[String]) -> Vec<String> {
    parts
        .iter()
        .filter(|part| {
            !matches!(
                part.as_str(),
                "crate" | "self" | "Self" | "super" | "extern"
            )
        })
        .cloned()
        .collect()
}

fn rust_path_parts(path: &str) -> Vec<String> {
    path.replace('\\', "/")
        .split("::")
        .map(str::trim)
        .filter(|part| !part.is_empty() && *part != "*")
        .map(ToString::to_string)
        .collect()
}

fn rust_module_file_candidates(caller_file: &str, qualifier_parts: &[String]) -> Vec<String> {
    if qualifier_parts.is_empty() {
        return Vec::new();
    }

    let caller_file = caller_file.replace('\\', "/");
    let caller_dir = caller_file
        .rsplit_once('/')
        .map(|(dir, _)| dir)
        .unwrap_or("");
    let mut roots = Vec::new();
    let mut parts = qualifier_parts;

    match qualifier_parts.first().map(String::as_str) {
        Some("crate") => {
            roots.push("src".to_string());
            parts = &qualifier_parts[1..];
        }
        Some("self") | Some("Self") => {
            roots.push(caller_dir.to_string());
            parts = &qualifier_parts[1..];
        }
        Some("super") => {
            let parent = caller_dir
                .rsplit_once('/')
                .map(|(dir, _)| dir.to_string())
                .unwrap_or_default();
            roots.push(parent);
            parts = &qualifier_parts[1..];
        }
        _ => {
            roots.push("src".to_string());
            roots.push(caller_dir.to_string());
            roots.push(String::new());
        }
    }

    let module_path = parts.join("/");
    let mut candidates = Vec::new();
    for root in roots {
        let path = join_relative_path(&root, &module_path);
        if path.is_empty() {
            continue;
        }
        candidates.push(format!("{path}.rs"));
        candidates.push(format!("{path}/mod.rs"));
    }
    candidates.sort();
    candidates.dedup();
    candidates
}

fn join_relative_path(root: &str, path: &str) -> String {
    match (root.trim_matches('/'), path.trim_matches('/')) {
        ("", "") => String::new(),
        ("", path) => path.to_string(),
        (root, "") => root.to_string(),
        (root, path) => format!("{root}/{path}"),
    }
}

fn normalize_relative_module_path(caller_dir: &str, import: &str) -> String {
    let mut parts = caller_dir
        .split('/')
        .filter(|part| !part.is_empty())
        .map(ToString::to_string)
        .collect::<Vec<_>>();

    for part in import.replace('\\', "/").split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            value => parts.push(value.to_string()),
        }
    }

    parts.join("/")
}

fn js_module_file_candidates(module_path: &str) -> Vec<String> {
    let known_extensions = [".ts", ".tsx", ".js", ".jsx"];
    if known_extensions
        .iter()
        .any(|extension| module_path.ends_with(extension))
    {
        return vec![module_path.to_string()];
    }

    let mut candidates = Vec::new();
    for extension in known_extensions {
        candidates.push(format!("{module_path}{extension}"));
    }
    for extension in known_extensions {
        candidates.push(format!("{module_path}/index{extension}"));
    }
    candidates
}

fn python_module_file_candidates(caller_dir: &str, module: &str) -> Vec<String> {
    let mut candidates = Vec::new();
    if module.starts_with('/') {
        let module = module.trim_start_matches('/');
        candidates.push(format!("{module}.py"));
        candidates.push(format!("{module}/__init__.py"));
        return candidates;
    }

    if !caller_dir.is_empty() {
        candidates.push(format!("{caller_dir}/{module}.py"));
        candidates.push(format!("{caller_dir}/{module}/__init__.py"));
    }
    candidates.push(format!("{module}.py"));
    candidates.push(format!("{module}/__init__.py"));
    candidates
}

fn build_module_summaries(
    files: &[code_analyzer::FileInfo],
    symbols: &[SymbolInfo],
    calls: &[CallEdge],
) -> Vec<ModuleSummary> {
    let mut modules = HashMap::<String, ModuleSummary>::new();

    for file in files {
        let module = module_path(&file.path);
        modules
            .entry(module.clone())
            .or_insert(ModuleSummary {
                path: module,
                files: 0,
                functions: 0,
                classes: 0,
                calls: 0,
            })
            .files += 1;
    }

    for symbol in symbols {
        let module = module_path(&symbol.file);
        let entry = modules.entry(module.clone()).or_insert(ModuleSummary {
            path: module,
            files: 0,
            functions: 0,
            classes: 0,
            calls: 0,
        });
        match symbol.kind.as_str() {
            "function" => entry.functions += 1,
            "class" => entry.classes += 1,
            _ => {}
        }
    }

    for call in calls {
        let module = module_path(&edge_file(&call.from));
        modules
            .entry(module.clone())
            .or_insert(ModuleSummary {
                path: module,
                files: 0,
                functions: 0,
                classes: 0,
                calls: 0,
            })
            .calls += 1;
    }

    let mut summaries = modules.into_values().collect::<Vec<_>>();
    summaries.sort_by(|a, b| {
        let a_total = a.files + a.functions + a.classes + a.calls;
        let b_total = b.files + b.functions + b.classes + b.calls;
        b_total.cmp(&a_total).then(a.path.cmp(&b.path))
    });
    summaries
}

fn build_file_hotspots(
    files: &[code_analyzer::FileInfo],
    symbols: &[SymbolInfo],
    calls: &[CallEdge],
) -> Vec<FileHotspot> {
    let mut hotspots = HashMap::<String, FileHotspot>::new();

    for file in files {
        let path = file.path.replace('\\', "/");
        hotspots.insert(
            path.clone(),
            FileHotspot {
                file: path,
                functions: 0,
                classes: 0,
                incoming_calls: 0,
                outgoing_calls: 0,
                total: 0,
            },
        );
    }

    for symbol in symbols {
        let path = symbol.file.replace('\\', "/");
        let entry = hotspots.entry(path.clone()).or_insert(FileHotspot {
            file: path,
            functions: 0,
            classes: 0,
            incoming_calls: 0,
            outgoing_calls: 0,
            total: 0,
        });
        match symbol.kind.as_str() {
            "function" => entry.functions += 1,
            "class" => entry.classes += 1,
            _ => {}
        }
    }

    for call in calls {
        let from_file = edge_file(&call.from);
        let to_file = edge_file(&call.to);
        hotspots
            .entry(from_file.clone())
            .or_insert(FileHotspot {
                file: from_file.clone(),
                functions: 0,
                classes: 0,
                incoming_calls: 0,
                outgoing_calls: 0,
                total: 0,
            })
            .outgoing_calls += 1;
        hotspots
            .entry(to_file.clone())
            .or_insert(FileHotspot {
                file: to_file.clone(),
                functions: 0,
                classes: 0,
                incoming_calls: 0,
                outgoing_calls: 0,
                total: 0,
            })
            .incoming_calls += 1;
    }

    for hotspot in hotspots.values_mut() {
        hotspot.total =
            hotspot.functions + hotspot.classes + hotspot.incoming_calls + hotspot.outgoing_calls;
    }

    let mut hotspots = hotspots.into_values().collect::<Vec<_>>();
    hotspots.sort_by(|a, b| b.total.cmp(&a.total).then(a.file.cmp(&b.file)));
    hotspots
}

fn symbol_id(symbol: &SymbolInfo) -> String {
    format!("{}::{}", symbol.file, symbol.name)
}

fn module_path(file: &str) -> String {
    let file = file.replace('\\', "/");
    file.rsplit_once('/')
        .map(|(module, _)| {
            if module.is_empty() {
                ".".to_string()
            } else {
                module.to_string()
            }
        })
        .unwrap_or_else(|| ".".to_string())
}

fn normalize_changed_files(files: &[PathBuf], project_root: &Path) -> Vec<String> {
    let mut normalized = files
        .iter()
        .map(|path| normalize_requested_path(path, project_root))
        .collect::<Vec<_>>();
    normalized.sort();
    normalized.dedup();
    normalized
}

fn assess_review_risk(
    changed_files: &[String],
    roots: &[ImpactRoot],
    affected_files: &[String],
    suggested_tests: &[SymbolInfo],
    resolver: &ResolveSummary,
) -> ReviewRisk {
    let mut score = 0usize;
    let mut reasons = Vec::new();

    if changed_files.len() >= 5 {
        score += 2;
        reasons.push("many files changed".to_string());
    } else if changed_files.len() >= 2 {
        score += 1;
        reasons.push("multiple files changed".to_string());
    }

    if affected_files.len() >= 10 {
        score += 3;
        reasons.push("large affected file set".to_string());
    } else if affected_files.len() >= 3 {
        score += 1;
        reasons.push("several files affected".to_string());
    }

    if roots
        .iter()
        .any(|root| matches!(root.name.as_str(), "main" | "run" | "execute" | "handler"))
    {
        score += 2;
        reasons.push("change touches likely entrypoint or orchestration symbol".to_string());
    }

    if changed_files.iter().any(|file| is_sensitive_path(file)) {
        score += 2;
        reasons.push(
            "change touches sensitive path such as tools, auth, db, api, or config".to_string(),
        );
    }

    if suggested_tests.is_empty() {
        score += 1;
        reasons.push("no nearby tests detected".to_string());
    }

    if resolver.total_calls > 0 && resolver.unresolved * 100 / resolver.total_calls > 60 {
        score += 1;
        reasons.push("many call edges are unresolved".to_string());
    }

    let level = if score >= 5 {
        "high"
    } else if score >= 2 {
        "medium"
    } else {
        "low"
    }
    .to_string();

    ReviewRisk {
        level,
        score,
        reasons,
    }
}

fn is_sensitive_path(file: &str) -> bool {
    let file = file.to_lowercase();
    [
        "tool", "auth", "db", "database", "api", "config", "command", "route",
    ]
    .iter()
    .any(|needle| file.contains(needle))
}

fn query_terms(query: &str) -> Vec<String> {
    query
        .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
        .map(str::trim)
        .filter(|term| term.len() >= 2)
        .map(|term| term.to_lowercase())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

fn score_symbol(symbol: &SymbolInfo, terms: &[String]) -> Option<ContextSymbol> {
    let mut score = 0usize;
    let mut reasons = Vec::new();
    let name = symbol.name.to_lowercase();
    let file = symbol.file.to_lowercase();

    for term in terms {
        if name == *term {
            score += 8;
            reasons.push(format!("symbol name exactly matches `{term}`"));
        } else if name.contains(term) {
            score += 5;
            reasons.push(format!("symbol name contains `{term}`"));
        }

        if file.contains(term) {
            score += 3;
            reasons.push(format!("file path contains `{term}`"));
        }
    }

    if score == 0 {
        return None;
    }

    Some(ContextSymbol {
        name: symbol.name.clone(),
        kind: symbol.kind.clone(),
        file: symbol.file.clone(),
        line: symbol.line,
        score,
        reasons,
    })
}

fn score_files(
    output: &AnalysisOutput,
    terms: &[String],
    symbol_scores: &[ContextSymbol],
) -> Vec<ContextFile> {
    let mut scores = HashMap::<String, ContextFile>::new();

    if let Some(structure) = &output.structure {
        for file in &structure.files {
            let path = file.path.replace('\\', "/");
            let lower = path.to_lowercase();
            let mut score = 0usize;
            let mut reasons = Vec::new();
            for term in terms {
                if lower.contains(term) {
                    score += 4;
                    reasons.push(format!("file path contains `{term}`"));
                }
            }
            if score > 0 {
                scores.insert(
                    path.clone(),
                    ContextFile {
                        file: path,
                        score,
                        reasons,
                    },
                );
            }
        }
    }

    for symbol in symbol_scores {
        let path = symbol.file.replace('\\', "/");
        let entry = scores.entry(path.clone()).or_insert(ContextFile {
            file: path,
            score: 0,
            reasons: Vec::new(),
        });
        entry.score += symbol.score;
        entry
            .reasons
            .push(format!("contains matching symbol `{}`", symbol.name));
    }

    scores.into_values().collect()
}

fn add_call_edge_files(file_scores: &mut Vec<ContextFile>, call_edges: &[CallEdge]) {
    for edge in call_edges {
        if let Some(file) = symbol_file_from_id(&edge.from) {
            add_context_file_score(
                file_scores,
                file,
                3,
                format!("contains related caller `{}`", edge.from),
            );
        }
        if let Some(file) = symbol_file_from_id(&edge.to) {
            add_context_file_score(
                file_scores,
                file,
                3,
                format!("contains related callee `{}`", edge.to),
            );
        }
    }
}

fn add_context_file_score(
    file_scores: &mut Vec<ContextFile>,
    file: String,
    score: usize,
    reason: String,
) {
    let entry = if let Some(entry) = file_scores.iter_mut().find(|entry| entry.file == file) {
        entry
    } else {
        file_scores.push(ContextFile {
            file,
            score: 0,
            reasons: Vec::new(),
        });
        file_scores
            .last_mut()
            .expect("just inserted context file score")
    };
    entry.score += score;
    if !entry.reasons.iter().any(|existing| existing == &reason) {
        entry.reasons.push(reason);
    }
}

fn symbol_file_from_id(symbol_id: &str) -> Option<String> {
    let (file, _) = symbol_id.split_once("::")?;
    if file.is_empty() {
        None
    } else {
        Some(file.replace('\\', "/"))
    }
}

fn truncate_vec<T>(items: &mut Vec<T>, limit: usize, truncation: &mut Option<String>) {
    let total = items.len();
    if total > limit {
        items.truncate(limit);
        *truncation = Some(format!("returned {} of {}", limit, total));
    }
}

fn build_graph_document(
    output: &AnalysisOutput,
    include_imports: bool,
    full: bool,
    max_nodes: usize,
    max_edges: usize,
) -> GraphDocument {
    let mut nodes_by_id = HashMap::<String, GraphDocNode>::new();

    if let Some(defs) = &output.definitions {
        for function in &defs.functions {
            let id = format!("{}::{}", function.file, function.name);
            nodes_by_id.insert(
                id.clone(),
                GraphDocNode {
                    id,
                    label: function.name.clone(),
                    kind: "function".to_string(),
                    file: function.file.clone(),
                    line: Some(function.line),
                },
            );
        }
        for class in &defs.classes {
            if class.name.starts_with("impl@") {
                continue;
            }
            let id = format!("{}::{}", class.file, class.name);
            nodes_by_id.insert(
                id.clone(),
                GraphDocNode {
                    id,
                    label: class.name.clone(),
                    kind: "class".to_string(),
                    file: class.file.clone(),
                    line: Some(class.line),
                },
            );
        }
    }

    let mut edges = Vec::new();
    if let Some(calls) = &output.calls {
        for edge in &calls.edges {
            add_edge_nodes(&mut nodes_by_id, &edge.from, &edge.to);
            edges.push(GraphDocEdge {
                from: edge.from.clone(),
                to: edge.to.clone(),
                kind: edge.edge_type.clone(),
            });
        }
    }

    if include_imports {
        if let Some(imports) = &output.imports {
            for edge in &imports.edges {
                add_edge_nodes(&mut nodes_by_id, &edge.from, &edge.to);
                edges.push(GraphDocEdge {
                    from: edge.from.clone(),
                    to: edge.to.clone(),
                    kind: "import".to_string(),
                });
            }
        }
    }

    let mut nodes = nodes_by_id.into_values().collect::<Vec<_>>();
    nodes.sort_by(|a, b| a.file.cmp(&b.file).then(a.label.cmp(&b.label)));

    let mut allowed_nodes = nodes
        .iter()
        .map(|node| node.id.clone())
        .collect::<HashSet<_>>();
    let mut truncated = false;

    if !full && nodes.len() > max_nodes {
        nodes.truncate(max_nodes);
        allowed_nodes = nodes.iter().map(|node| node.id.clone()).collect();
        truncated = true;
    }

    let original_edges = edges.len();
    edges.retain(|edge| allowed_nodes.contains(&edge.from) && allowed_nodes.contains(&edge.to));
    if !full && edges.len() > max_edges {
        edges.truncate(max_edges);
        truncated = true;
    }
    if edges.len() < original_edges {
        truncated = true;
    }

    GraphDocument {
        schema_version: SCHEMA_VERSION.to_string(),
        nodes,
        edges,
        truncated,
    }
}

fn add_edge_nodes(nodes: &mut HashMap<String, GraphDocNode>, from: &str, to: &str) {
    for id in [from, to] {
        nodes.entry(id.to_string()).or_insert_with(|| {
            let (file, label) = split_graph_id(id);
            GraphDocNode {
                id: id.to_string(),
                label,
                kind: "unknown".to_string(),
                file,
                line: None,
            }
        });
    }
}

fn split_graph_id(id: &str) -> (String, String) {
    if let Some((file, label)) = id.rsplit_once("::") {
        (file.to_string(), label.to_string())
    } else if let Some((file, label)) = id.rsplit_once(':') {
        (file.to_string(), label.to_string())
    } else {
        (String::new(), id.to_string())
    }
}

fn render_dot(graph: &GraphDocument) -> String {
    let mut out = String::from("digraph code_graph {\n  rankdir=LR;\n  node [shape=box];\n");
    for node in &graph.nodes {
        out.push_str(&format!(
            "  \"{}\" [label=\"{}\", tooltip=\"{}\"];\n",
            escape_dot(&node.id),
            escape_dot(&node.label),
            escape_dot(&node.file)
        ));
    }
    for edge in &graph.edges {
        out.push_str(&format!(
            "  \"{}\" -> \"{}\" [label=\"{}\"];\n",
            escape_dot(&edge.from),
            escape_dot(&edge.to),
            escape_dot(&edge.kind)
        ));
    }
    out.push_str("}\n");
    out
}

fn render_mermaid(graph: &GraphDocument) -> String {
    let mut out = String::from("flowchart LR\n");
    let ids = graph
        .nodes
        .iter()
        .map(|node| (node.id.clone(), mermaid_id(&node.id)))
        .collect::<HashMap<_, _>>();

    for node in &graph.nodes {
        out.push_str(&format!(
            "  {}[\"{}\"]\n",
            ids.get(&node.id).unwrap(),
            escape_mermaid(&node.label)
        ));
    }

    for edge in &graph.edges {
        if let (Some(from), Some(to)) = (ids.get(&edge.from), ids.get(&edge.to)) {
            out.push_str(&format!(
                "  {} -->|{}| {}\n",
                from,
                escape_mermaid(&edge.kind),
                to
            ));
        }
    }

    out
}

fn mermaid_id(value: &str) -> String {
    let mut result = String::from("n");
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() {
            result.push(byte as char);
        } else {
            result.push('_');
        }
    }
    result
}

fn escape_dot(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

fn escape_mermaid(value: &str) -> String {
    value.replace('"', "&quot;").replace('|', " ")
}

fn write_output(destination: OutputDestination, output_file: &Path, json: &str) -> Result<()> {
    match destination {
        OutputDestination::Json => {
            println!("{json}");
            Ok(())
        }
        OutputDestination::File => write_file(output_file, json),
        OutputDestination::Both => {
            write_file(output_file, json)?;
            println!("{json}");
            Ok(())
        }
    }
}

fn write_file(path: &Path, content: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create {}", parent.display()))?;
    }
    std::fs::write(path, content).with_context(|| format!("Failed to write {}", path.display()))
}
