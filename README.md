# Rusk

A compact, Rust-inspired programming language written in Rust with zero external dependencies (`std` only).

Rusk includes a lexer, recursive-descent parser, static semantic analyzer, tree-walking interpreter, interactive REPL, and a Rust transpiler backend that compiles `.rusk` programs into standalone native executables via `rustc`.

## Features

- **Variables & Mutability:** Immutable `let` and mutable `let mut` bindings with lexical scoping
- **Functions:** `fn` declarations, arguments, and recursion
- **Control Flow:** `if` / `else` expressions and `while` loops
- **Expression-Oriented Blocks:** Blocks return their final expression when not terminated by a semicolon (`;`)
- **Pre-Codegen Checks:** Validates variable scopes, mutability rules, function existence, and argument counts before running or compiling
- **Two Execution Modes:** Run directly with the built-in interpreter/REPL or compile to a native executable via `rustc`

## Requirements

- Rust toolchain (`cargo` and `rustc`) installed and available on your `PATH`

## Usage

### Compile to a Native Executable
```bash
cargo run -- build collatz.rusk collatz.exe
./collatz.exe

```

### Emit Generated Rust Code

```bash
cargo run -- emit collatz.rusk collatz.rs

```

### Run with the Interpreter

```bash
cargo run -- run collatz.rusk
# or shorthand:
cargo run -- collatz.rusk

```

### Start the Interactive REPL

```bash
cargo run

```

## Example Program (`collatz.rusk`)

```rust
fn step(n) {
    if n - (n / 2) * 2 == 0 {
        n / 2
    } else {
        3 * n + 1
    }
}

fn collatz_steps(start) {
    let mut current = start;
    let mut count = 0;

    while current != 1 {
        current = step(current);
        count = count + 1;
    }

    count
}

let seed = {
    let base = 5;
    base + 2
};

let steps = collatz_steps(seed);
print(seed);
print(steps);

```

Output:

```text
7
16

```

## Architecture

1. **Lexer (`tokenize`):** Converts raw source text into tokens while skipping whitespace and `//` comments.
2. **Parser (`Parser`):** Recursive-descent parser with operator precedence (`*`/`/` -> `+`/`-` -> comparisons) that produces an AST (`Program`, `FnDef`, `Stmt`, `Expr`, `Block`).
3. **Semantic Analyzer (`Analyzer`):** Walks the AST to catch undefined variables, writes to immutable bindings, unknown function calls, and wrong argument counts.
4. **Backends:**
* **`RustEmitter`:** Lowers the AST into valid Rust code and invokes `rustc -O` to produce a standalone binary.
* **`Interpreter`:** Evaluates the AST directly in memory for `run` and the REPL.
