# Code Analyzer Guide

A fast, LLM-free code structure analysis tool for AI coding agents.

## Overview

Code Analyzer extracts structural information from codebases:
- File tree and statistics
- Function and class definitions
- Function call relationships
- Import/dependency relationships
- Community clustering (grouping related files)

It uses regex-based parsing (inspired by Graphify's AST approach) to quickly extract code structure without requiring an LLM. The output is structured JSON that can be consumed by AI agents for further analysis.

## Installation

Code Analyzer is built into `zeta-ai-core`:

```bash
cd zeta-ai-core
cargo build --bin code-analyzer
```

The binary will be at `target/debug/code-analyzer.exe` (or `target/release/code-analyzer.exe` for release builds).

## Quick Start

```bash
# Full analysis
code-analyzer ./myproject

# JSON output to stdout
code-analyzer ./myproject -o json

# Write to file
code-analyzer ./myproject -o file

# Both stdout and file
code-analyzer ./myproject -o both
```

## Command Line Options

```
Usage: code-analyzer [OPTIONS] <PATH>

Arguments:
  <PATH>  Path to analyze

Options:
  -o, --output <OUTPUT>        Output type: json, file, both [default: both]
  -f, --format <FORMAT>        Output file path [default: code_graph.json]
  -t, --types <TYPES>          Output types: structure, definitions, calls, imports, clusters, stats, all [default: all]
  -u, --update                 Incremental update mode
      --cache-dir <CACHE_DIR>  Cache directory [default: .code_cache]
      --langs <LANGS>          Filter by languages (python, javascript, java, c, cpp, go, rust)
      --ignore <IGNORE>        Additional ignore patterns
  -v, --verbose                Verbose output
  -h, --help                   Print help
```

## Output Types

### structure
Project file tree with metadata:
```json
"structure": {
  "files": [
    {"path": "src/main.py", "size": 1234, "lines": 100, "language": "python"}
  ],
  "directories": ["src", "tests", "lib"]
}
```

### definitions
Function and class definitions with locations:
```json
"definitions": {
  "functions": [
    {"name": "main", "file": "src/main.py", "line": 10, "params": ["arg1", "arg2"]}
  ],
  "classes": [
    {"name": "Config", "file": "src/config.py", "line": 5, "methods": ["load", "save"]}
  ]
}
```

### calls
Function call relationships:
```json
"calls": {
  "edges": [
    {"from": "src/main.py:main", "to": "src/utils.py:helper", "type": "direct"}
  ]
}
```

### imports
Import/dependency relationships:
```json
"imports": {
  "edges": [
    {"from": "src/main.py", "to": "src/config.py", "symbol": "Config"}
  ]
}
```

### clusters
Community detection groups (files that tend to change together or are highly related):
```json
"clusters": [
  {"id": 0, "members": ["src/main.py", "src/utils.py"], "cohesion": 0.85}
]
```

### stats
Overall statistics:
```json
"stats": {
  "total_files": 50,
  "total_functions": 120,
  "total_classes": 30,
  "lines_of_code": 5000
}
```

## Examples

### Example 1: Understanding a New Codebase

```bash
# Full analysis with verbose output
code-analyzer ./unknown-project -v
```

Look at the `clusters` to understand how the project is organized, and `stats` to get a sense of its size.

### Example 2: Finding Function Calls

```bash
# Only output call relationships
code-analyzer ./myproject -t calls -o json
```

This shows which functions call which other functions, useful for understanding control flow.

### Example 3: Incremental Analysis

After making changes to a project:

```bash
code-analyzer ./myproject -u
```

The `-u` flag enables incremental mode, which only re-analyzes files that have changed since the last run (using hash-based caching).

### Example 4: Language Filter

Analyze only Python files:

```bash
code-analyzer ./myproject --langs python
```

Analyze Python and JavaScript:

```bash
code-analyzer ./myproject --langs python,javascript
```

### Example 5: Custom Output Location

```bash
code-analyzer ./myproject -f ./output/graph.json
```

## Integration with AI Agents

Code Analyzer is designed for AI coding agents like zeta-agent-2. The typical workflow:

1. **Agent receives task** to understand a codebase
2. **Agent calls code-analyzer** via bash tool
3. **code-analyzer returns JSON** with structural data
4. **Agent uses the data** to:
   - Understand file organization
   - Trace function call chains
   - Identify key classes and modules
   - Build a mental model of the codebase

### Example: AI Agent Usage

```
User: Explain how the authentication flow works in this project.

Agent: Let me analyze the codebase structure first.

$ code-analyzer ./project -t definitions -o json

Agent: I found 5 authentication-related functions. Let me trace the call relationships.

$ code-analyzer ./project -t calls -o json

Agent: Now I can see the full authentication flow...
```

## Supported Languages

| Language | Extensions | Status |
|----------|------------|--------|
| Python | .py | ✅ Full |
| JavaScript | .js, .jsx | ✅ Full |
| TypeScript | .ts, .tsx | ✅ Full |
| Java | .java | ✅ Full |
| C | .c, .h | ✅ Full |
| C++ | .cpp, .cc, .cxx, .hpp | ✅ Full |
| Go | .go | ✅ Full |
| Rust | .rs | ✅ Full |

## How It Works

### File Detection
1. Walk the directory tree using `ignore` (respects `.gitignore`)
2. Filter by supported file extensions
3. Apply language filters if specified

### Code Extraction (Tree-sitter)
1. Read file content
2. Parse using tree-sitter (accurate AST-based parsing)
3. Extract function/class definitions, calls, imports using AST queries
4. Generate unique IDs (format: `filename:name`)

Tree-sitter provides accurate parsing using official language grammars:
- Python: `tree-sitter-python`
- JavaScript/TypeScript: `tree-sitter-javascript`
- Rust: `tree-sitter-rust`
- Java: `tree-sitter-java`
- C/C++: `tree-sitter-c`
- Go: `tree-sitter-go`

### Graph Construction
1. Create nodes for each function/class
2. Create edges for calls and imports
3. Build a petgraph DiGraph

### Community Detection
1. Convert to undirected graph
2. Apply Louvain-like algorithm
3. Group files that are highly interconnected

### Caching
- Cache directory: `.code_cache/`
- Manifest file: `manifest.json`
- Files are cached by content hash
- Incremental mode checks mtime + hash

## Performance

Code Analyzer is designed to be fast:
- Tree-sitter based extraction (accurate AST parsing)
- Parallel file processing support
- Incremental updates minimize work

Typical analysis time:
- Small project (< 50 files): < 1 second
- Medium project (50-500 files): 1-5 seconds
- Large project (500+ files): 5-30 seconds

## Differences from Graphify

| Feature | Graphify | Code Analyzer |
|---------|----------|--------------|
| LLM-based semantic extraction | ✅ | ❌ |
| Tree-sitter AST parsing | ❌ | ✅ |
| Supports docs/papers/videos | ✅ | ❌ |
| Community detection | ✅ | ✅ |
| Output HTML visualization | ✅ | ❌ |
| JSON output | ✅ | ✅ |
| Token compression | 71x | N/A |

Graphify is a full knowledge graph builder that uses LLMs to extract semantic relationships from any file type.

Code Analyzer is a fast code structure extractor for AI agents using tree-sitter for accurate parsing, providing just the structural layer without semantic understanding.

## Future Enhancements

Potential improvements:
- [ ] More supported languages (Ruby, PHP, Kotlin, Swift, etc.)
- [ ] Cross-file call resolution (method calls on objects)
- [ ] Circular dependency detection
- [ ] Export to GraphML for Gephi
- [ ] API mode for embedding in other tools
- [ ] Web visualization

## Troubleshooting

### "No files found"
- Check if the path exists
- Verify file extensions are supported
- Try with `-v` for verbose output

### "Incremental mode not working"
- Delete `.code_cache/` and re-run
- Cache might be corrupted

### Missing functions or classes
- Regex patterns may not match unusual code styles
- Contributions welcome for better patterns

## Contributing

To add support for a new language:

1. Create `extract/<language>.rs` implementing the `Extractor` trait
2. Register in `extract/mod.rs`'s `get_extractor()` function
3. Add tests with representative code samples

See `extract/python.rs` for a reference implementation.

## License

Part of zeta-ai-core project.
