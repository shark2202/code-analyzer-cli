# code-analyzer

Standalone CLI for extracting code structure, call relationships, impact, and review context from a project.

The tool is designed for two workflows:

- Human navigation of unfamiliar codebases.
- AI agent context gathering with bounded, queryable output.

License: GPL v3

Author email: jianxincai@hotmail.com

## Quick Start

Build the CLI:

```powershell
cargo build --release
```

Run the binary:

```powershell
target\release\code-analyzer.exe help
```

Analyze a project:

```powershell
code-analyzer analyze E:\path\to\project
```

Get the full JSON result:

```powershell
code-analyzer analyze E:\path\to\project --full
```

Start with a codebase map when opening an unfamiliar project:

```powershell
code-analyzer map E:\path\to\project --format markdown
```

Review current git changes:

```powershell
code-analyzer review E:\path\to\project --diff --format markdown
```

Generate an HTML report:

```powershell
code-analyzer report E:\path\to\project --format html -f codebase-report.html
```

Most commands accept these shared options:

```text
--langs rust,python,typescript  Filter languages.
--ignore target,node_modules    Add ignore patterns.
--config code-analyzer.toml     Use a config file.
--cache-dir .code-analyzer      Cache analysis results.
--no-cache                      Disable cache.
--verbose                       Print progress details.
```

## Code Analysis Concepts

This section explains the main ideas behind the tool. It is useful if you are new to code analysis or want to interpret the output correctly.

### Static Analysis

`code-analyzer` performs static analysis. It reads source files and extracts structure without running the program.

Static analysis is good at answering questions such as:

- Which files and modules exist?
- Which functions and classes are defined?
- Which function appears to call another function?
- Which files may be affected by a change?

Static analysis cannot see everything. Runtime behavior, reflection, dynamic imports, generated code, dependency injection, macros, and trait or interface dispatch can hide relationships that only appear when the program runs or compiles.

### Syntax Tree

Most language support is based on tree-sitter. Tree-sitter parses source code into a syntax tree, often called an AST-like tree.

Instead of searching raw text only, the analyzer can look for language structures such as:

- Function declarations.
- Class or type declarations.
- Import statements.
- Call expressions.
- Method invocations.

This is more reliable than simple text matching because it understands basic code structure.

### Symbol

A symbol is a named code element. In this tool, the most important symbols are:

- Functions.
- Methods.
- Classes, structs, interfaces, and similar type declarations.

The `symbols` command lists these items. The `definitions` command finds where a symbol is declared.

Example:

```text
src/main.rs::run
```

This means symbol `run` is defined in `src/main.rs`.

### Definition And Reference

A definition is where a symbol is declared or implemented.

A reference is where code points to, imports, or calls a symbol.

For example:

```rust
fn helper() {}

fn run() {
    helper();
}
```

`helper` has one definition. The call inside `run` is a reference to `helper`.

Use:

```powershell
code-analyzer definitions . helper
code-analyzer references . helper
```

### Call Graph

A call graph is a directed graph of function relationships.

If `run()` calls `helper()`, the graph has an edge:

```text
run -> helper
```

Direction matters:

- Outgoing calls show what a symbol depends on.
- Incoming calls show who depends on a symbol.
- Both directions show local neighborhood around a symbol.

Use:

```powershell
code-analyzer call-graph . run --direction outgoing
code-analyzer call-graph . helper --direction incoming
```

### Import Graph

An import graph shows file or module dependency relationships.

For example, this TypeScript code:

```typescript
import { helper } from "./util";
```

creates an import relationship from the current file to `./util`.

The `graph` command includes call edges by default. Add `--include-imports` when import relationships are also useful.

### Resolver

Extraction finds raw calls such as `helper()` or `util.Helper()`. The resolver tries to map those calls to concrete project definitions.

Resolver output has three categories:

- `resolved_edges`: a concrete target was found.
- `ambiguous_edges`: multiple possible targets were found.
- `unresolved_edges`: no safe target was found.

This split is intentional. A conservative unresolved result is better than pretending a guess is certain.

Use:

```powershell
code-analyzer resolve . --full
```

### Impact Analysis

Impact analysis estimates what may be affected by a change.

If you change `helper()`, then callers of `helper()` may be affected. Callers of those callers may also be affected. This is why impact analysis walks the graph through multiple depths.

Use:

```powershell
code-analyzer impact . --file src/main.rs
code-analyzer impact . --symbol helper --depth 3
code-analyzer impact . --diff
```

Impact output is not a proof. It is a practical guide for code review, testing, and navigation.

### Codebase Map

A codebase map is a compact orientation view.

It answers questions such as:

- What languages are present?
- Which modules contain most code?
- Which symbols look like entrypoints?
- Which symbols are highly connected?
- Which files look like hotspots?

Use it before deep investigation:

```powershell
code-analyzer map . --format markdown
```

### Hotspots And Core Symbols

A hotspot file has many definitions or relationships. It may be central, complex, or simply large.

A core symbol has many incoming or outgoing call edges. It may represent orchestration logic, shared utility behavior, or an important workflow.

These are not automatically bad. They are signals for where to inspect first.

### Suggested Tests

When `impact` or `review` reports suggested tests, it is looking for test-like symbols or files near affected code.

Suggested tests are hints, not guarantees. A missing suggestion does not mean no test is needed. It means the analyzer did not find a nearby test with its current rules.

### Review Risk

The `review` command assigns a simple risk score using structural signals.

Risk can increase when:

- The change touches many symbols.
- The affected file count is high.
- The change touches entrypoint or orchestration code.
- The path looks sensitive, such as auth, security, payment, or crypto.
- No nearby tests are detected.
- Resolver coverage is weak.

Risk scoring is designed to focus reviewer attention. It does not replace human judgment.

### Schema Version

Machine-readable JSON outputs include:

```json
{
  "schema_version": "1.0"
}
```

Use this field if another program consumes the CLI output.

### How To Read Results Well

Start broad, then narrow:

```powershell
code-analyzer map .
code-analyzer context . "the feature I care about"
code-analyzer definitions . SomeSymbol
code-analyzer call-graph . SomeSymbol --direction both
code-analyzer impact . --symbol SomeSymbol
```

When a result looks surprising, run `resolve` to inspect confidence:

```powershell
code-analyzer resolve . --full
```

Pay attention to unresolved and ambiguous edges. They show where static analysis confidence is lower.

## Supported Languages

The analyzer supports:

- Rust
- Python
- JavaScript
- TypeScript
- Java
- C/C++
- Go

Tree-sitter extractors are preferred for structure extraction. Regex extractors remain as fallback support where available.

## Configuration

Create `code-analyzer.toml` in the project root:

```toml
languages = ["rust", "typescript"]
ignore = ["target", "node_modules", "dist"]
default_limit = 50
sensitive_paths = ["auth", "security", "payment", "crypto"]
test_patterns = ["test", "tests", "spec"]
```

CLI arguments override or extend config values where applicable.

## Output Limits

The CLI is intentionally limit-aware because large repositories can produce huge graphs. Commands use bounded defaults suitable for agents and terminals.

Use command-specific `--limit`, `--max-*`, or `--full` options when you need complete output.

List-style commands support a shared pagination protocol:

- Request page size with `--limit`.
- Request the starting position with `--offset`.
- Read `pagination.next_offset` from the JSON output to request the next page.
- Stop when `pagination.has_more` is `false`.

Examples:

```powershell
code-analyzer analyze . --full
code-analyzer resolve . --full
code-analyzer graph . --full --format json
code-analyzer symbols . --limit 200
code-analyzer symbols . --limit 50 --offset 50
```

## Command Reference

### help

Lists all commands and prints the license and author contact.

```powershell
code-analyzer help
```

### analyze

Analyzes a project and returns structured JSON containing files, directories, definitions, calls, imports, clusters, and stats.

```powershell
code-analyzer analyze . --langs rust --full
code-analyzer analyze . --output file -f code_graph.json
code-analyzer analyze . --max-files 50 --max-functions 100
```

Default output is truncated for readability. `--full` returns the complete analysis.

### symbols

Lists indexed functions and classes.

```powershell
code-analyzer symbols . session
code-analyzer symbols . --kind function --limit 100
code-analyzer symbols . --limit 50 --offset 50
code-analyzer symbols . run --exact
```

Use this when you know part of a name and want to find candidate symbols.

### definitions

Finds definitions for a symbol.

```powershell
code-analyzer definitions . run
code-analyzer definitions . session_new --exact
code-analyzer definitions . run --limit 20 --offset 20
```

This is a direct way to locate where a symbol is declared.

### references

Finds call and import references for a symbol.

```powershell
code-analyzer references . run
code-analyzer references . helper --exact --limit 100
code-analyzer references . helper --limit 50 --offset 50
```

The command reports matching edges and file locations where the symbol appears in extracted relationships.

### call-graph

Walks call graph edges around a symbol.

```powershell
code-analyzer call-graph . run --direction outgoing --depth 2
code-analyzer call-graph . run --direction incoming --depth 3
code-analyzer call-graph . run --direction both --exact
code-analyzer call-graph . run --direction both --limit 50 --offset 50
```

Use outgoing traversal to see what a function calls. Use incoming traversal to see who depends on it.

### graph

Generates a graph document.

```powershell
code-analyzer graph . --format mermaid -f code_graph.mmd
code-analyzer graph . --format dot -f code_graph.dot
code-analyzer graph . --format json -f code_graph.json
code-analyzer graph . --include-imports
```

Supported formats:

- `json`: machine-readable graph.
- `dot`: Graphviz directed graph.
- `mermaid`: Markdown-friendly flowchart.

### impact

Estimates the blast radius of a file, symbol, working tree diff, or git ref.

```powershell
code-analyzer impact . --file src/main.rs
code-analyzer impact . --symbol run --depth 2
code-analyzer impact . --diff
code-analyzer impact . --git-ref HEAD~1
code-analyzer impact . --file src/main.rs --format markdown
```

The result includes:

- Changed root symbols.
- Direct callers.
- Transitive callers.
- Optional callees.
- Affected files.
- Suggested tests.

Impact analysis is graph-based and conservative. Dynamic dispatch and runtime-only calls may be incomplete.

### map

Builds a compact orientation map for a codebase.

```powershell
code-analyzer map . --limit 20
code-analyzer map . --format markdown
```

The map includes:

- Summary stats.
- Module summaries.
- Likely entrypoints.
- High-degree core symbols.
- Hotspot files.
- Isolated symbols.

This is usually the best first command for a new repository.

### resolve

Resolves extracted call edges to concrete project definitions when possible.

```powershell
code-analyzer resolve . --langs rust --limit 50
code-analyzer resolve . --full
```

Resolver output is split into:

- `resolved_edges`: a safe project definition was found.
- `ambiguous_edges`: multiple candidate definitions were found.
- `unresolved_edges`: no safe project definition was found.

The resolver supports conservative matching for same-file calls, imports, relative JavaScript/TypeScript imports, Python imports, Rust-style paths, and Go package selectors.

### review

Reviews changed files using impact analysis and resolver coverage.

```powershell
code-analyzer review . --file src/main.rs
code-analyzer review . --diff --format markdown
code-analyzer review . --git-ref HEAD~1
code-analyzer review . --diff --format sarif --fail-on medium
```

The review includes:

- Changed roots.
- Affected files.
- Suggested tests.
- Resolver summary.
- Risk score and reasons.
- Notes about limitations.

`--fail-on low|medium|high` exits with a non-zero status when the risk threshold is reached. This is useful in CI.

### context

Recommends files and symbols to inspect for a natural-language query or keyword list.

```powershell
code-analyzer context . "tool execution"
code-analyzer context . "authentication session" --limit 15
```

The command scores file paths and symbol names, then includes nearby call edges.

### report

Generates a codebase report in Markdown or HTML.

```powershell
code-analyzer report . -f codebase-report.md
code-analyzer report . --format html -f codebase-report.html
```

The report contains:

- Summary stats.
- Module overview.
- Entrypoints.
- Core symbols.
- Hotspot files.
- Resolver status.

## JSON Schemas

Schema documentation is available in:

```text
docs/schema.md
schemas/impact.schema.json
schemas/review.schema.json
schemas/resolve.schema.json
```

Major JSON outputs include:

```json
{
  "schema_version": "1.0"
}
```

## Common Scenarios

### Open an unfamiliar project

```powershell
code-analyzer map . --format markdown
code-analyzer report . --format html -f report.html
```

Read the module summary first, then inspect entrypoints and hotspot files.

### Find where a feature lives

```powershell
code-analyzer context . "user session login"
code-analyzer symbols . session
code-analyzer definitions . session_new --exact
```

Start broad with `context`, then narrow down with `symbols` and `definitions`.

### Understand what a function affects

```powershell
code-analyzer call-graph . run --direction outgoing --depth 2
code-analyzer impact . --symbol run --depth 3 --format markdown
```

Use `call-graph` for local relationship detail and `impact` for broader blast radius.

### Review a pull request locally

```powershell
code-analyzer review . --diff --format markdown
code-analyzer impact . --diff --format markdown
```

Use the review output to identify risky files and suggested tests.

### Gate risky changes in CI

```powershell
code-analyzer review . --git-ref origin/main --format sarif --fail-on medium
```

This produces SARIF output and fails the command when the risk level is at least medium.

### Generate a graph for documentation

```powershell
code-analyzer graph . --format mermaid -f architecture.mmd
code-analyzer graph . --format dot -f architecture.dot
```

Use Mermaid for Markdown documentation and DOT for Graphviz-based rendering.

### Feed bounded context to an AI agent

```powershell
code-analyzer map . --limit 20
code-analyzer context . "payment retry workflow" --limit 10
code-analyzer impact . --file src/payment/retry.rs --limit 20
```

Prefer bounded output for agent workflows. Use `--full` only when the downstream consumer can handle large JSON.

## Limitations

The analyzer is structural rather than a complete compiler or type checker.

Known limits:

- Dynamic dispatch may be incomplete.
- Runtime-generated calls are not visible.
- TypeScript type inference is not fully modeled.
- Python dynamic calls are best-effort.
- Rust trait dispatch is conservative.
- Resolver output may contain unresolved or ambiguous edges by design.

Use `resolve` and `review` together to understand both relationships and confidence.
