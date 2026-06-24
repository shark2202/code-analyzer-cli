# code-analyzer CLI 人工测试指南

本文档用于手工验证 `code-analyzer` CLI 的主要功能。目标读者是不熟悉 Rust、CLI 或代码分析工具的新手，所以步骤会写得比较细。

测试时建议一边执行本文档，一边记录：

- 实际执行的命令。
- 命令是否成功。
- 输出是否符合“期待结果”。
- 如果失败，复制错误信息、命令、当前目录、输入项目结构。

## 1. 测试目标

人工测试重点验证：

- CLI 是否能正常启动和显示帮助。
- 是否能分析一个小项目。
- 是否能识别符号、定义、引用和调用关系。
- 是否能生成 graph、map、impact、review、context、report。
- 是否能处理多语言代码。
- 输出文件、缓存、配置、错误场景是否正常。

## 2. 前置条件

请确认已经安装：

- Windows PowerShell。
- Rust toolchain，包含 `cargo`。
- 当前仓库路径为 `E:\zetaagent\code-analyzer-cli`。

打开 PowerShell，进入项目目录：

```powershell
cd E:\zetaagent\code-analyzer-cli
```

确认 cargo 可用：

```powershell
cargo --version
```

期待结果：

- 能看到类似 `cargo 1.xx.x` 的版本号。
- 如果提示找不到 `cargo`，需要先安装 Rust。

## 3. 构建 CLI

执行：

```powershell
cargo build
```

期待结果：

- 命令成功结束。
- 看到类似 `Finished dev profile`。
- 生成文件：`target\debug\code-analyzer.exe`。

后续文档统一使用这个可执行文件：

```powershell
.\target\debug\code-analyzer.exe
```

如果你已经把 release 版本放进 PATH，也可以把命令替换成：

```powershell
code-analyzer
```

## 4. 准备测试数据

本节会创建一个小型测试项目，包含 Rust、TypeScript、Python、Go 文件，以及一个配置文件。

建议放在临时目录：

```powershell
$root = "$env:TEMP\code-analyzer-manual-fixture"
Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Path $root | Out-Null
New-Item -ItemType Directory -Path "$root\src\services" | Out-Null
New-Item -ItemType Directory -Path "$root\web" | Out-Null
New-Item -ItemType Directory -Path "$root\py" | Out-Null
New-Item -ItemType Directory -Path "$root\go\util" | Out-Null
New-Item -ItemType Directory -Path "$root\tests" | Out-Null
```

### 4.1 创建 Rust 文件

```powershell
Set-Content -Path "$root\src\main.rs" -Value @'
mod util;
mod services;

use crate::services::worker::start;

fn main() {
    run();
}

fn run() {
    util::helper();
    start();
    security_login();
}

fn security_login() {
    util::audit();
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_run() {
        super::run();
    }
}
'@

Set-Content -Path "$root\src\util.rs" -Value @'
pub fn helper() {}

pub fn audit() {}
'@

Set-Content -Path "$root\src\services\mod.rs" -Value @'
pub mod worker;
'@

Set-Content -Path "$root\src\services\worker.rs" -Value @'
pub fn start() {
    work();
}

fn work() {}
'@
```

### 4.2 创建 TypeScript 文件

```powershell
Set-Content -Path "$root\web\main.ts" -Value @'
import { helper } from "./util";

export function boot() {
    helper();
}
'@

Set-Content -Path "$root\web\util.ts" -Value @'
export function helper() {
    return "ok";
}
'@
```

### 4.3 创建 Python 文件

```powershell
Set-Content -Path "$root\py\app.py" -Value @'
from util import helper

def run_app():
    helper()
'@

Set-Content -Path "$root\py\util.py" -Value @'
def helper():
    return "ok"
'@
```

### 4.4 创建 Go 文件

```powershell
Set-Content -Path "$root\go\main.go" -Value @'
package main

import "example/util"

func Run() {
    util.Helper()
}
'@

Set-Content -Path "$root\go\util\helper.go" -Value @'
package util

func Helper() {}
'@
```

### 4.5 创建测试文件和配置文件

```powershell
Set-Content -Path "$root\tests\main_test.rs" -Value @'
fn test_manual_fixture() {}
'@

Set-Content -Path "$root\code-analyzer.toml" -Value @'
languages = ["rust", "typescript", "python", "go"]
ignore = ["target", "node_modules", "dist"]
default_limit = 50
sensitive_paths = ["security", "auth", "payment", "crypto"]
test_patterns = ["test", "tests", "spec"]
'@
```

### 4.6 检查测试数据是否创建成功

执行：

```powershell
Get-ChildItem $root -Recurse
```

期待结果：

- 能看到 `src\main.rs`。
- 能看到 `web\main.ts` 和 `web\util.ts`。
- 能看到 `py\app.py` 和 `py\util.py`。
- 能看到 `go\main.go` 和 `go\util\helper.go`。
- 能看到 `code-analyzer.toml`。

## 5. 测试案例 1：help 命令

执行：

```powershell
.\target\debug\code-analyzer.exe help
```

期待结果：

- 命令成功。
- 输出包含 `Commands:`。
- 输出包含 `analyze`、`symbols`、`graph`、`impact`、`review`、`report` 等命令。
- 输出包含 `License: MIT`。
- 输出包含 `jianxincai@hotmail.com`。

如果失败：

- 检查是否已经执行 `cargo build`。
- 检查当前目录是否是 `E:\zetaagent\code-analyzer-cli`。

## 6. 测试案例 2：clap 自动帮助

执行：

```powershell
.\target\debug\code-analyzer.exe analyze --help
```

期待结果：

- 命令成功。
- 输出解释 `analyze` 命令。
- 能看到参数 `--langs`、`--config`、`--cache-dir`、`--no-cache`、`--full`。

## 7. 测试案例 3：analyze 基础分析

执行：

```powershell
.\target\debug\code-analyzer.exe analyze $root --langs rust --full
```

期待结果：

- 输出是 JSON。
- 顶层包含 `"schema_version": "1.0"`。
- 包含 `"structure"`、`"definitions"`、`"calls"`、`"imports"`、`"stats"`。
- `definitions.functions` 中应能看到 `main`、`run`、`security_login`、`helper`、`audit`、`start`、`work`。
- `calls.edges` 中应能看到 `run` 调用 `util::helper` 或 `helper`，以及 `main` 调用 `run`。

建议检查方法：

```powershell
.\target\debug\code-analyzer.exe analyze $root --langs rust --full | Select-String '"name"'
```

## 8. 测试案例 4：analyze 默认限制输出

执行：

```powershell
.\target\debug\code-analyzer.exe analyze $root --langs rust --max-functions 2 --max-calls 1
```

期待结果：

- 输出是 JSON。
- 顶层包含 `"output"` 和 `"truncated"`。
- `truncated.functions` 应提示只返回了一部分函数。
- `truncated.calls` 应提示只返回了一部分调用。

这个测试确认 CLI 默认适合大项目和 AI agent 使用，不会无限输出。

## 9. 测试案例 5：输出到文件

执行：

```powershell
$analysisFile = "$root\manual-output\analysis.json"
.\target\debug\code-analyzer.exe analyze $root --langs rust --output file -f $analysisFile
```

期待结果：

- 命令成功。
- 屏幕上没有大段 JSON 输出。
- 文件 `$analysisFile` 被创建。

检查文件：

```powershell
Get-Content $analysisFile | Select-String '"schema_version"'
```

期待结果：

- 能看到 `"schema_version": "1.0"`。
- 如果出现两行 `"schema_version": "1.0"`，这是正常的。因为这里没有使用 `--full`，`analyze` 会输出一个带 `output` 字段的限制结果：外层 wrapper 有一个 `schema_version`，内层 `output` 里的完整分析结果也有一个 `schema_version`。

如果只想看到完整分析对象的一处 schema version，可以执行：

```powershell
.\target\debug\code-analyzer.exe analyze $root --langs rust --output file -f $analysisFile --full
Get-Content $analysisFile | Select-String '"schema_version"'
```

## 10. 测试案例 6：symbols 查询符号

执行：

```powershell
.\target\debug\code-analyzer.exe symbols $root run --langs rust
```

期待结果：

- 输出是 JSON。
- `items` 中包含名字为 `run` 的函数。
- `total_matches` 大于等于 1。

执行精确匹配：

```powershell
.\target\debug\code-analyzer.exe symbols $root run --langs rust --exact
```

期待结果：

- 只返回名字精确等于 `run` 的符号。

## 11. 测试案例 7：definitions 查定义

执行：

```powershell
.\target\debug\code-analyzer.exe definitions $root helper --langs rust
```

期待结果：

- 输出是 JSON。
- `items` 中应包含 `src\util.rs` 里的 `helper`。
- 如果返回多个 `helper`，这是正常的，因为 TypeScript、Python、Go 也有 helper，但本命令加了 `--langs rust` 后应只看 Rust。

## 12. 测试案例 8：references 查引用

执行：

```powershell
.\target\debug\code-analyzer.exe references $root helper --langs rust
```

期待结果：

- 输出是 JSON。
- 能看到 `src\main.rs` 中 `run` 调用 `helper` 或 `util::helper` 的关系。

注意：

- 引用结果来自静态提取，不等同于编译器级别的全部引用。

## 13. 测试案例 9：call-graph 调用图遍历

查看 `run` 调用了什么：

```powershell
.\target\debug\code-analyzer.exe call-graph $root run --langs rust --direction outgoing --depth 2
```

期待结果：

- 输出是 JSON。
- `edges` 中能看到从 `run` 出发的调用边。
- 应包含到 `helper`、`start` 或 `security_login` 的调用。

查看谁调用了 `helper`：

```powershell
.\target\debug\code-analyzer.exe call-graph $root helper --langs rust --direction incoming --depth 2
```

期待结果：

- 输出中应能看到 `run` 是 `helper` 的上游调用者之一。

## 14. 测试案例 10：graph Mermaid 输出

执行：

```powershell
.\target\debug\code-analyzer.exe graph $root --langs rust --format mermaid --full
```

期待结果：

- 输出以 `flowchart LR` 开头。
- 输出中包含 `-->|direct|`。
- 能看到 `run`、`helper`、`main` 等节点名。

保存到文件：

```powershell
$mermaidFile = "$root\manual-output\graph.mmd"
.\target\debug\code-analyzer.exe graph $root --langs rust --format mermaid --full -f $mermaidFile
Get-Content $mermaidFile
```

期待结果：

- 文件存在。
- 文件内容是 Mermaid flowchart。

## 15. 测试案例 11：graph DOT 输出

执行：

```powershell
$dotFile = "$root\manual-output\graph.dot"
.\target\debug\code-analyzer.exe graph $root --langs rust --format dot --full -f $dotFile
Get-Content $dotFile
```

期待结果：

- 文件内容以 `digraph code` 开头。
- 文件中包含 `->`。

## 16. 测试案例 12：graph JSON 并包含 imports

执行：

```powershell
.\target\debug\code-analyzer.exe graph $root --langs rust --format json --include-imports --full
```

期待结果：

- 输出是 JSON。
- 包含 `"nodes"` 和 `"edges"`。
- `edges` 中至少有一些 `"kind": "direct"`。
- 如果 import 提取成功，能看到 `"kind": "import"`。

## 17. 测试案例 13：map 代码地图

执行：

```powershell
.\target\debug\code-analyzer.exe map $root --format markdown --limit 20
```

期待结果：

- 输出 Markdown。
- 包含 `# Codebase Map`。
- 包含 `## Summary`。
- 包含 `## Modules`。
- 包含 `## Entrypoints` 或 `## Core Symbols`。

这个命令适合作为阅读陌生项目的第一步。

## 18. 测试案例 14：context 推荐阅读范围

执行：

```powershell
.\target\debug\code-analyzer.exe context $root "security login" --limit 10
```

期待结果：

- 输出是 JSON。
- `query` 等于 `security login`。
- `recommended_symbols` 中应优先出现 `security_login`。
- `recommended_files` 中可能包含 `src\main.rs`。

## 19. 测试案例 15：resolve Rust 路径解析

执行：

```powershell
.\target\debug\code-analyzer.exe resolve $root --langs rust --full --no-cache
```

期待结果：

- 输出是 JSON。
- 包含 `resolved_edges`、`ambiguous_edges`、`unresolved_edges`。
- `summary.total_calls` 大于 0。
- 应有一些调用进入 `resolved_edges`。
- 如果有 `unresolved_edges`，不一定是 bug。resolver 是保守策略，不确定时不会强行猜。

重点检查：

- `util::helper` 是否能解析到 `src\util.rs::helper`。
- `services::worker::start` 或 imported `start` 是否能解析到 `src\services\worker.rs::start`。

说明：

- 这里建议加 `--no-cache`，避免人工测试时读到旧版本 analyzer 生成的缓存。
- 如果不加 `--no-cache`，默认缓存目录是测试项目下的 `.code-analyzer-cache`。
- 如需清理缓存，可以执行：`Remove-Item "$root\.code-analyzer-cache" -Recurse -Force -ErrorAction SilentlyContinue`。

## 20. 测试案例 16：resolve TypeScript 相对 import

执行：

```powershell
.\target\debug\code-analyzer.exe resolve $root --langs typescript --full --no-cache
```

期待结果：

- `web\main.ts` 中的 `helper()` 应解析到 `web\util.ts::helper`。
- `resolved_edges` 中应有 `resolution` 为 `imported_symbol` 或相近含义的结果。

## 21. 测试案例 17：resolve Python import

执行：

```powershell
.\target\debug\code-analyzer.exe resolve $root --langs python --full --no-cache
```

期待结果：

- `py\app.py` 中的 `helper()` 应解析到 `py\util.py::helper`。
- `summary.resolved` 大于 0。

## 22. 测试案例 18：resolve Go selector

执行：

```powershell
.\target\debug\code-analyzer.exe resolve $root --langs go --full --no-cache
```

期待结果：

- `go\main.go` 中的 `util.Helper()` 应解析到 `go\util\helper.go::Helper`。
- `resolved_edges` 中能看到 `Helper`。

## 23. 测试案例 19：impact 按文件分析影响

执行：

```powershell
.\target\debug\code-analyzer.exe impact $root --file src/main.rs --langs rust --format markdown
```

期待结果：

- 输出 Markdown。
- 包含 `# Impact Analysis`。
- 包含 changed roots 或 root symbols。
- 包含 affected files。
- 应看到 `src/main.rs`。

## 24. 测试案例 20：impact 按 symbol 分析影响

执行：

```powershell
.\target\debug\code-analyzer.exe impact $root --symbol helper --langs rust --depth 3
```

期待结果：

- 输出是 JSON。
- `roots` 中包含 `helper`。
- `direct_callers` 或 `transitive_callers` 中应能看到 `run`。
- `affected_files` 包含 `src/main.rs` 或 `src/util.rs`。

## 25. 测试案例 21：review 按文件审查

执行：

```powershell
.\target\debug\code-analyzer.exe review $root --file src/main.rs --langs rust --format markdown
```

期待结果：

- 输出 Markdown。
- 包含 `# Review Analysis`。
- 包含风险等级。
- 包含 affected files。
- 包含 suggested tests 或说明没有找到测试。

## 26. 测试案例 22：review SARIF 输出

执行：

```powershell
.\target\debug\code-analyzer.exe review $root --file src/main.rs --langs rust --format sarif
```

期待结果：

- 输出是 SARIF JSON。
- 顶层包含 `"version": "2.1.0"`。
- 包含 `"runs"`。
- 如果有风险结果，`ruleId` 应为 `code-analyzer.review-risk`。

## 27. 测试案例 23：review fail-on 阈值

执行：

```powershell
.\target\debug\code-analyzer.exe review $root --file src/main.rs --langs rust --fail-on low
```

期待结果：

- 如果风险等级是 low、medium 或 high，命令会失败退出。
- PowerShell 中可以用 `$LASTEXITCODE` 查看退出码：

```powershell
$LASTEXITCODE
```

期待结果：

- 通常应为 `2`。

再执行：

```powershell
.\target\debug\code-analyzer.exe review $root --file src/main.rs --langs rust --fail-on high
```

期待结果：

- 如果风险没有达到 high，命令应成功。
- 如果风险达到 high，命令失败也合理，需要看输出中的 risk level。

## 28. 测试案例 24：report Markdown

执行：

```powershell
.\target\debug\code-analyzer.exe report $root --format markdown --limit 10
```

期待结果：

- 输出 Markdown。
- 包含 `# Codebase Report`。
- 包含 `## Summary`。
- 包含 `## Modules`。
- 包含 `## Core Symbols`。

## 29. 测试案例 25：report HTML 文件

执行：

```powershell
$htmlFile = "$root\manual-output\report.html"
.\target\debug\code-analyzer.exe report $root --format html --limit 10 -f $htmlFile
Get-Content $htmlFile | Select-String "<html"
```

期待结果：

- 文件存在。
- 文件中包含 HTML 内容。
- 也可以用浏览器打开 `$htmlFile` 人工查看排版。

## 30. 测试案例 26：配置文件生效

因为 `$root` 下已经创建了 `code-analyzer.toml`，执行：

```powershell
.\target\debug\code-analyzer.exe analyze $root --full
```

期待结果：

- 即使不传 `--langs`，也会根据配置分析 Rust、TypeScript、Python、Go。
- 输出的 `meta.languages` 中应包含这些语言。

再执行 CLI 参数覆盖：

```powershell
.\target\debug\code-analyzer.exe analyze $root --langs rust --full
```

期待结果：

- 输出主要只包含 Rust 文件。

## 31. 测试案例 27：缓存功能

执行：

```powershell
$cacheDir = "$root\.manual-cache"
Remove-Item $cacheDir -Recurse -Force -ErrorAction SilentlyContinue
.\target\debug\code-analyzer.exe analyze $root --langs rust --cache-dir $cacheDir --full
Get-ChildItem $cacheDir
```

期待结果：

- `$cacheDir` 被创建。
- 里面有缓存文件。

再次执行：

```powershell
.\target\debug\code-analyzer.exe analyze $root --langs rust --cache-dir $cacheDir --full
```

期待结果：

- 命令成功。
- 输出仍然是完整 JSON。

禁用缓存：

```powershell
.\target\debug\code-analyzer.exe analyze $root --langs rust --cache-dir $cacheDir --no-cache --full
```

期待结果：

- 命令成功。
- 不应依赖缓存读取。

## 32. 测试案例 28：错误路径

执行：

```powershell
.\target\debug\code-analyzer.exe analyze "$root\not-exists"
```

期待结果：

- 命令失败。
- 输出错误信息。
- 不应返回一个看似成功的空 JSON。

## 33. 测试案例 29：未知语言或无匹配语言

执行：

```powershell
.\target\debug\code-analyzer.exe analyze $root --langs ruby --full
```

期待结果：

- 命令应成功或给出合理输出。
- 如果成功，通常文件数为 0 或没有相关定义。
- 不应 panic。

如果你认为这里应该改成明确报错，可以记录为产品行为建议。

## 34. 测试案例 30：真实项目冒烟测试

选择一个真实项目，例如当前独立工具本身：

```powershell
.\target\debug\code-analyzer.exe map E:\zetaagent\code-analyzer-cli --langs rust --format markdown --limit 20
```

期待结果：

- 命令成功。
- 能看到本项目的模块和核心符号。

再执行：

```powershell
.\target\debug\code-analyzer.exe review E:\zetaagent\code-analyzer-cli --file src/main.rs --langs rust --format markdown
```

期待结果：

- 命令成功。
- 能输出 review 分析。

## 35. 测试案例 31：git diff 增量影响分析

这个案例验证 `impact --diff` 和 `review --diff`。它们不是“只分析变更文件”的增量编译，而是使用 git working tree 的变更文件作为输入，分析这些变更可能影响哪些符号和文件。

### 35.1 准备一个临时 git 仓库

进入测试 fixture：

```powershell
cd $root
git init
git config user.email "manual-test@example.com"
git config user.name "Manual Test"
git add .
git commit -m "initial fixture"
```

期待结果：

- `git init` 成功。
- `git commit` 成功。
- 如果提示 git 找不到，需要先安装 Git。

### 35.2 制造一个 working tree 变更

修改 `src\util.rs`：

```powershell
Add-Content "$root\src\util.rs" "`n// manual diff test"
git status --short
```

期待结果：

- `git status --short` 显示 `src/util.rs` 被修改。

### 35.3 测试 impact --diff

回到 CLI 项目目录：

```powershell
cd E:\zetaagent\code-analyzer-cli
.\target\debug\code-analyzer.exe impact $root --diff --langs rust --format markdown --no-cache
```

期待结果：

- 输出 Markdown。
- 包含 `# Impact Analysis`。
- Roots 中应包含 `src\util.rs` 里的符号，例如 `helper` 或 `audit`。
- Affected files 中通常应包含 `src/util.rs` 和调用方 `src/main.rs`。
- 如果修改的是注释，工具仍然按“文件变更”分析该文件内符号，这是正常行为。

### 35.4 测试 review --diff

执行：

```powershell
.\target\debug\code-analyzer.exe review $root --diff --langs rust --format markdown --no-cache
```

期待结果：

- 输出 Markdown。
- 包含 `# Review Analysis`。
- Changed Files 中应包含 `src/util.rs`。
- Affected Files 中应包含与 `util.rs` 相关的文件。
- Risk level 应为 `low`、`medium` 或 `high` 之一。

### 35.5 清理变更

如果后续还要继续使用这个 fixture，可以撤销刚才的修改：

```powershell
cd $root
git checkout -- src\util.rs
```

## 36. 测试案例 32：git-ref 变更范围分析

这个案例验证 `--git-ref`。它会分析从某个 git ref 到当前 `HEAD` 之间变更了哪些文件，再对这些文件做 impact 或 review。

### 36.1 准备一个新提交

进入测试 fixture：

```powershell
cd $root
Add-Content "$root\src\main.rs" "`n// manual git-ref test"
git add src\main.rs
git commit -m "change main for git-ref test"
```

期待结果：

- commit 成功。
- 当前 `HEAD` 比 `HEAD~1` 多了一个修改 `src/main.rs` 的提交。

### 36.2 测试 impact --git-ref

回到 CLI 项目目录：

```powershell
cd E:\zetaagent\code-analyzer-cli
.\target\debug\code-analyzer.exe impact $root --git-ref HEAD~1 --langs rust --format markdown --no-cache
```

期待结果：

- 输出 Markdown。
- 包含 `# Impact Analysis`。
- Roots 中应包含 `src/main.rs` 里的符号，例如 `main`、`run`、`security_login`。
- Affected files 中应包含 `src/main.rs`，并可能包含被调用或受影响的相关文件。

### 36.3 测试 review --git-ref

执行：

```powershell
.\target\debug\code-analyzer.exe review $root --git-ref HEAD~1 --langs rust --format markdown --no-cache
```

期待结果：

- 输出 Markdown。
- 包含 `# Review Analysis`。
- Changed Files 中应包含 `src/main.rs`。
- Risk 部分应给出 level、score 和 reason。

### 36.4 测试 CI gate

执行：

```powershell
.\target\debug\code-analyzer.exe review $root --git-ref HEAD~1 --langs rust --fail-on low --no-cache
$LASTEXITCODE
```

期待结果：

- 如果风险等级是 `low`、`medium` 或 `high`，退出码应为 `2`。
- 如果没有匹配到变更或风险判断逻辑变化，需要检查 review 输出。

## 37. 如何用 guide 理解这些测试案例

这些人工测试案例和 README guide 的关系如下：

- `analyze` 对应“静态分析、syntax tree、symbol extraction”这些概念。
- `symbols`、`definitions`、`references` 对应“symbol、definition、reference”。
- `call-graph` 和 `graph` 对应“call graph、import graph”。
- `resolve` 对应“resolver、resolved / ambiguous / unresolved、confidence”。
- `impact --file`、`impact --symbol`、`impact --diff`、`impact --git-ref` 对应“impact analysis”。
- `review --file`、`review --diff`、`review --git-ref` 对应“review risk、suggested tests、CI gate”。
- `report` 对应“codebase map、hotspots、core symbols”的汇总展示。
- `--cache-dir` 和 `--no-cache` 对应“重复分析时的缓存和排查旧结果”的测试。

如果某个测试结果看不懂，建议先在 README 里看对应概念，再回到本测试文档执行具体命令。

## 38. Bug 记录模板

如果发现问题，建议按下面格式记录：

```text
问题标题：

测试案例编号：

执行环境：
- Windows 版本：
- PowerShell 版本：
- cargo --version：
- code-analyzer 构建方式：debug/release

执行命令：

期待结果：

实际结果：

完整错误输出：

是否稳定复现：
- 是/否

补充信息：
- 输入项目路径：
- 相关文件内容：
```

## 39. 建议测试顺序

第一次完整人工测试建议按顺序执行：

1. 构建 CLI。
2. 创建测试数据。
3. 先测 `help`、`analyze`、`symbols`。
4. 再测 `definitions`、`references`、`call-graph`。
5. 再测 `graph`、`map`、`context`。
6. 再测 `resolve` 的 Rust、TypeScript、Python、Go。
7. 再测 `impact`、`review`、`report`。
8. 再测 `impact --diff`、`review --diff`、`impact --git-ref`、`review --git-ref`。
9. 最后测配置、缓存和错误路径。

如果中途发现 bug，可以先暂停后续测试，把 bug 信息发给我。我会根据实际输出判断是测试数据问题、文档问题、还是代码需要修复。
## 40. 附加测试案例：统一分页协议

这个案例验证 `symbols` 这类列表型命令的统一分页协议。分页协议也适用于 `definitions`、`references` 和 `call-graph`。

准备条件：

- 已经完成前面的 fixture 准备。
- PowerShell 当前目录在 `E:\zetaagent\code-analyzer-cli`。
- `$root` 仍然指向人工测试 fixture。

执行第一页：

```powershell
.\target\debug\code-analyzer.exe symbols $root --langs rust --limit 2 --offset 0
```

期待结果：

- 命令成功。
- 输出是 JSON。
- 能看到 `"pagination"`。
- `pagination.offset` 应为 `0`。
- `pagination.limit` 应为 `2`。
- `pagination.returned` 应为 `2`。
- 如果 `pagination.has_more` 是 `true`，应能看到 `pagination.next_offset`。

为了更容易检查，可以执行：

```powershell
$page1 = .\target\debug\code-analyzer.exe symbols $root --langs rust --limit 2 --offset 0 | ConvertFrom-Json
$page1.pagination
```

期待结果：

- `offset` 是 `0`。
- `limit` 是 `2`。
- `returned` 是 `2`。
- `has_more` 通常是 `True`。
- `next_offset` 通常是 `2`。

执行下一页：

```powershell
$next = $page1.pagination.next_offset
.\target\debug\code-analyzer.exe symbols $root --langs rust --limit 2 --offset $next
```

期待结果：

- 第二页输出仍然是 JSON。
- `pagination.offset` 等于刚才的 `$next`。
- 如果还有更多结果，继续返回新的 `next_offset`。
- 如果没有更多结果，`pagination.has_more` 为 `false`，并且不再返回 `next_offset`。

说明：

- agent 调用 tool 时也使用同样的协议。
- 第一次请求传 `limit`，后续请求传上一页返回的 `pagination.next_offset`。
- 不需要旧版 `handle + read + section` 分页方式。
