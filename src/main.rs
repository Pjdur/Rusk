use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::Path;
use std::process::Command;

// --- 1. Lexer ---

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Let,
    Mut,
    Fn,
    If,
    Else,
    While,
    Ident(String),
    Int(i64),
    Plus,
    Minus,
    Star,
    Slash,
    Eq,
    EqEq,
    NotEq,
    Lt,
    Gt,
    LtEq,
    GtEq,
    LParen,
    RParen,
    LBrace,
    RBrace,
    Comma,
    Semi,
    Eof,
}

fn tokenize(input: &str) -> Result<Vec<Token>, String> {
    let mut tokens = Vec::new();
    let mut chars = input.chars().peekable();

    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if c == '/' && matches!(chars.clone().nth(1), Some('/')) {
            while let Some(&ch) = chars.peek() {
                chars.next();
                if ch == '\n' {
                    break;
                }
            }
        } else if c.is_ascii_digit() {
            let mut num = String::new();
            while let Some(&ch) = chars.peek() {
                if ch.is_ascii_digit() {
                    num.push(ch);
                    chars.next();
                } else {
                    break;
                }
            }
            let val = num.parse::<i64>().map_err(|e| e.to_string())?;
            tokens.push(Token::Int(val));
        } else if c.is_ascii_alphabetic() || c == '_' {
            let mut ident = String::new();
            while let Some(&ch) = chars.peek() {
                if ch.is_ascii_alphanumeric() || ch == '_' {
                    ident.push(ch);
                    chars.next();
                } else {
                    break;
                }
            }
            let tok = match ident.as_str() {
                "let" => Token::Let,
                "mut" => Token::Mut,
                "fn" => Token::Fn,
                "if" => Token::If,
                "else" => Token::Else,
                "while" => Token::While,
                _ => Token::Ident(ident),
            };
            tokens.push(tok);
        } else {
            chars.next();
            let tok = match c {
                '+' => Token::Plus,
                '-' => Token::Minus,
                '*' => Token::Star,
                '/' => Token::Slash,
                '(' => Token::LParen,
                ')' => Token::RParen,
                '{' => Token::LBrace,
                '}' => Token::RBrace,
                ',' => Token::Comma,
                ';' => Token::Semi,
                '=' => {
                    if chars.peek() == Some(&'=') {
                        chars.next();
                        Token::EqEq
                    } else {
                        Token::Eq
                    }
                }
                '!' => {
                    if chars.peek() == Some(&'=') {
                        chars.next();
                        Token::NotEq
                    } else {
                        return Err("unexpected '!'".into());
                    }
                }
                '<' => {
                    if chars.peek() == Some(&'=') {
                        chars.next();
                        Token::LtEq
                    } else {
                        Token::Lt
                    }
                }
                '>' => {
                    if chars.peek() == Some(&'=') {
                        chars.next();
                        Token::GtEq
                    } else {
                        Token::Gt
                    }
                }
                _ => return Err(format!("unexpected character '{c}'")),
            };
            tokens.push(tok);
        }
    }

    tokens.push(Token::Eof);
    Ok(tokens)
}

// --- 2. AST ---

#[derive(Debug, Clone)]
enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Eq,
    NotEq,
    Lt,
    Gt,
    LtEq,
    GtEq,
}

#[derive(Debug, Clone)]
enum Stmt {
    Let {
        name: String,
        mutable: bool,
        value: Expr,
    },
    Assign {
        name: String,
        value: Expr,
    },
    While {
        cond: Expr,
        body: Block,
    },
    Expr(Expr),
}

#[derive(Debug, Clone)]
struct Block {
    stmts: Vec<Stmt>,
    tail: Option<Box<Expr>>,
}

#[derive(Debug, Clone)]
enum Expr {
    Int(i64),
    Ident(String),
    Binary {
        left: Box<Expr>,
        op: BinOp,
        right: Box<Expr>,
    },
    If {
        cond: Box<Expr>,
        then_block: Block,
        else_block: Option<Block>,
    },
    Call {
        callee: String,
        args: Vec<Expr>,
    },
    Block(Block),
}

#[derive(Debug, Clone)]
struct FnDef {
    params: Vec<String>,
    body: Block,
}

struct Program {
    functions: HashMap<String, FnDef>,
    main_block: Block,
}

// --- 3. Recursive-Descent Parser ---

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn new(tokens: Vec<Token>) -> Self {
        Self { tokens, pos: 0 }
    }

    fn peek(&self) -> &Token {
        self.tokens.get(self.pos).unwrap_or(&Token::Eof)
    }

    fn advance(&mut self) -> Token {
        let tok = self.peek().clone();
        if self.pos < self.tokens.len() {
            self.pos += 1;
        }
        tok
    }

    fn expect(&mut self, expected: Token) -> Result<(), String> {
        let tok = self.advance();
        if tok == expected {
            Ok(())
        } else {
            Err(format!("expected {expected:?}, got {tok:?}"))
        }
    }

    fn parse_program(&mut self) -> Result<Program, String> {
        let mut functions = HashMap::new();
        let mut stmts = Vec::new();
        let mut tail = None;

        while *self.peek() != Token::Eof {
            if *self.peek() == Token::Fn {
                self.advance();
                let name = match self.advance() {
                    Token::Ident(n) => n,
                    other => return Err(format!("expected function name, got {other:?}")),
                };
                self.expect(Token::LParen)?;
                let mut params = Vec::new();
                while *self.peek() != Token::RParen {
                    match self.advance() {
                        Token::Ident(p) => params.push(p),
                        other => return Err(format!("expected parameter name, got {other:?}")),
                    }
                    if *self.peek() == Token::Comma {
                        self.advance();
                    } else {
                        break;
                    }
                }
                self.expect(Token::RParen)?;
                let body = self.parse_block()?;
                functions.insert(name, FnDef { params, body });
            } else {
                let stmt = self.parse_stmt()?;
                let had_semi = *self.peek() == Token::Semi;
                if had_semi {
                    self.advance();
                }
                if *self.peek() == Token::Eof && !had_semi {
                    if let Stmt::Expr(e) = stmt {
                        tail = Some(Box::new(e));
                        break;
                    }
                }
                stmts.push(stmt);
            }
        }

        Ok(Program {
            functions,
            main_block: Block { stmts, tail },
        })
    }

    fn parse_block(&mut self) -> Result<Block, String> {
        self.expect(Token::LBrace)?;
        let mut stmts = Vec::new();
        let mut tail = None;

        while *self.peek() != Token::RBrace && *self.peek() != Token::Eof {
            let stmt = self.parse_stmt()?;
            let had_semi = *self.peek() == Token::Semi;
            if had_semi {
                self.advance();
            }
            if *self.peek() == Token::RBrace && !had_semi {
                if let Stmt::Expr(e) = stmt {
                    tail = Some(Box::new(e));
                    break;
                }
            }
            stmts.push(stmt);
        }

        self.expect(Token::RBrace)?;
        Ok(Block { stmts, tail })
    }

    fn parse_stmt(&mut self) -> Result<Stmt, String> {
        match self.peek() {
            Token::Let => {
                self.advance();
                let mutable = if *self.peek() == Token::Mut {
                    self.advance();
                    true
                } else {
                    false
                };
                let name = match self.advance() {
                    Token::Ident(n) => n,
                    other => return Err(format!("expected identifier after let, got {other:?}")),
                };
                self.expect(Token::Eq)?;
                let value = self.parse_expr()?;
                Ok(Stmt::Let {
                    name,
                    mutable,
                    value,
                })
            }
            Token::While => {
                self.advance();
                let cond = self.parse_expr()?;
                let body = self.parse_block()?;
                Ok(Stmt::While { cond, body })
            }
            Token::Ident(name) if self.tokens.get(self.pos + 1) == Some(&Token::Eq) => {
                let name = name.clone();
                self.advance();
                self.advance();
                let value = self.parse_expr()?;
                Ok(Stmt::Assign { name, value })
            }
            _ => Ok(Stmt::Expr(self.parse_expr()?)),
        }
    }

    fn parse_expr(&mut self) -> Result<Expr, String> {
        self.parse_comparison()
    }

    fn parse_comparison(&mut self) -> Result<Expr, String> {
        let mut expr = self.parse_term()?;
        loop {
            let op = match self.peek() {
                Token::EqEq => BinOp::Eq,
                Token::NotEq => BinOp::NotEq,
                Token::Lt => BinOp::Lt,
                Token::Gt => BinOp::Gt,
                Token::LtEq => BinOp::LtEq,
                Token::GtEq => BinOp::GtEq,
                _ => break,
            };
            self.advance();
            let right = self.parse_term()?;
            expr = Expr::Binary {
                left: Box::new(expr),
                op,
                right: Box::new(right),
            };
        }
        Ok(expr)
    }

    fn parse_term(&mut self) -> Result<Expr, String> {
        let mut expr = self.parse_factor()?;
        loop {
            let op = match self.peek() {
                Token::Plus => BinOp::Add,
                Token::Minus => BinOp::Sub,
                _ => break,
            };
            self.advance();
            let right = self.parse_factor()?;
            expr = Expr::Binary {
                left: Box::new(expr),
                op,
                right: Box::new(right),
            };
        }
        Ok(expr)
    }

    fn parse_factor(&mut self) -> Result<Expr, String> {
        let mut expr = self.parse_primary()?;
        loop {
            let op = match self.peek() {
                Token::Star => BinOp::Mul,
                Token::Slash => BinOp::Div,
                _ => break,
            };
            self.advance();
            let right = self.parse_primary()?;
            expr = Expr::Binary {
                left: Box::new(expr),
                op,
                right: Box::new(right),
            };
        }
        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr, String> {
        match self.peek().clone() {
            Token::Int(n) => {
                self.advance();
                Ok(Expr::Int(n))
            }
            Token::Ident(name) => {
                self.advance();
                if *self.peek() == Token::LParen {
                    self.advance();
                    let mut args = Vec::new();
                    while *self.peek() != Token::RParen {
                        args.push(self.parse_expr()?);
                        if *self.peek() == Token::Comma {
                            self.advance();
                        } else {
                            break;
                        }
                    }
                    self.expect(Token::RParen)?;
                    Ok(Expr::Call {
                        callee: name,
                        args,
                    })
                } else {
                    Ok(Expr::Ident(name))
                }
            }
            Token::LParen => {
                self.advance();
                let expr = self.parse_expr()?;
                self.expect(Token::RParen)?;
                Ok(expr)
            }
            Token::LBrace => Ok(Expr::Block(self.parse_block()?)),
            Token::If => {
                self.advance();
                let cond = Box::new(self.parse_expr()?);
                let then_block = self.parse_block()?;
                let else_block = if *self.peek() == Token::Else {
                    self.advance();
                    Some(self.parse_block()?)
                } else {
                    None
                };
                Ok(Expr::If {
                    cond,
                    then_block,
                    else_block,
                })
            }
            other => Err(format!("unexpected token {other:?} in expression")),
        }
    }
}

// --- 4. Semantic Analyzer (Pre-Codegen Validation) ---

struct Analyzer<'a> {
    functions: &'a HashMap<String, FnDef>,
    scopes: Vec<HashMap<String, bool>>, // name -> mutable
}

impl<'a> Analyzer<'a> {
    fn new(functions: &'a HashMap<String, FnDef>) -> Self {
        Self {
            functions,
            scopes: vec![HashMap::new()],
        }
    }

    fn check_program(&mut self, program: &Program) -> Result<(), String> {
        for (name, fn_def) in &program.functions {
            if name == "print" {
                return Err("cannot shadow built-in function `print`".into());
            }
            self.scopes.push(HashMap::new());
            for param in &fn_def.params {
                if let Some(scope) = self.scopes.last_mut() {
                    scope.insert(param.clone(), false);
                }
            }
            let res = self.check_block(&fn_def.body);
            self.scopes.pop();
            res?;
        }

        self.check_block(&program.main_block)
    }

    fn check_block(&mut self, block: &Block) -> Result<(), String> {
        self.scopes.push(HashMap::new());
        for stmt in &block.stmts {
            if let Err(e) = self.check_stmt(stmt) {
                self.scopes.pop();
                return Err(e);
            }
        }
        if let Some(tail) = &block.tail {
            if let Err(e) = self.check_expr(tail) {
                self.scopes.pop();
                return Err(e);
            }
        }
        self.scopes.pop();
        Ok(())
    }

    fn check_stmt(&mut self, stmt: &Stmt) -> Result<(), String> {
        match stmt {
            Stmt::Let {
                name,
                mutable,
                value,
            } => {
                self.check_expr(value)?;
                if let Some(scope) = self.scopes.last_mut() {
                    scope.insert(name.clone(), *mutable);
                }
                Ok(())
            }
            Stmt::Assign { name, value } => {
                self.check_expr(value)?;
                for scope in self.scopes.iter().rev() {
                    if let Some(&mutable) = scope.get(name) {
                        if !mutable {
                            return Err(format!(
                                "cannot assign twice to immutable variable `{name}`"
                            ));
                        }
                        return Ok(());
                    }
                }
                Err(format!("cannot find value `{name}` in this scope"))
            }
            Stmt::While { cond, body } => {
                self.check_expr(cond)?;
                self.check_block(body)
            }
            Stmt::Expr(expr) => self.check_expr(expr),
        }
    }

    fn check_expr(&mut self, expr: &Expr) -> Result<(), String> {
        match expr {
            Expr::Int(_) => Ok(()),
            Expr::Ident(name) => {
                for scope in self.scopes.iter().rev() {
                    if scope.contains_key(name) {
                        return Ok(());
                    }
                }
                Err(format!("cannot find value `{name}` in this scope"))
            }
            Expr::Block(block) => self.check_block(block),
            Expr::Binary { left, right, .. } => {
                self.check_expr(left)?;
                self.check_expr(right)
            }
            Expr::If {
                cond,
                then_block,
                else_block,
            } => {
                self.check_expr(cond)?;
                self.check_block(then_block)?;
                if let Some(eb) = else_block {
                    self.check_block(eb)?;
                }
                Ok(())
            }
            Expr::Call { callee, args } => {
                for arg in args {
                    self.check_expr(arg)?;
                }
                if callee == "print" {
                    return Ok(());
                }
                let fn_def = self
                    .functions
                    .get(callee)
                    .ok_or_else(|| format!("cannot find function `{callee}`"))?;
                if fn_def.params.len() != args.len() {
                    return Err(format!(
                        "function `{callee}` takes {} arguments but {} were supplied",
                        fn_def.params.len(),
                        args.len()
                    ));
                }
                Ok(())
            }
        }
    }
}

// --- 5. Rust Code Generator (Transpiler Backend) ---

struct RustEmitter {
    out: String,
    indent: usize,
}

impl RustEmitter {
    fn new() -> Self {
        Self {
            out: String::new(),
            indent: 0,
        }
    }

    fn write_indent(&mut self) {
        for _ in 0..self.indent {
            self.out.push_str("    ");
        }
    }

    fn line(&mut self, s: &str) {
        self.write_indent();
        self.out.push_str(s);
        self.out.push('\n');
    }

    fn emit_program(&mut self, prog: &Program) {
        self.line("// Generated by Rusk compiler");
        self.line("#![allow(unused_variables, dead_code, unused_mut, unused_parens)]");
        self.line("");

        for (name, fn_def) in &prog.functions {
            let params: Vec<String> = fn_def
                .params
                .iter()
                .map(|p| format!("{p}: i64"))
                .collect();
            self.line(&format!("fn {name}({}) -> i64 {{", params.join(", ")));
            self.indent += 1;
            self.emit_block_body(&fn_def.body, false);
            self.indent -= 1;
            self.line("}");
            self.line("");
        }

        self.line("fn main() {");
        self.indent += 1;
        self.line("let _rusk_exit: i64 = {");
        self.indent += 1;
        self.emit_block_body(&prog.main_block, false);
        self.indent -= 1;
        self.line("};");
        self.indent -= 1;
        self.line("}");
    }

    fn emit_block(&mut self, block: &Block, unit_tail: bool, trailing_semi: bool) {
        self.out.push_str("{\n");
        self.indent += 1;
        self.emit_block_body(block, unit_tail);
        self.indent -= 1;
        self.write_indent();
        if trailing_semi {
            self.out.push_str("};\n");
        } else {
            self.out.push('}');
        }
    }

    fn emit_block_body(&mut self, block: &Block, unit_tail: bool) {
        for stmt in &block.stmts {
            self.emit_stmt(stmt);
        }
        if let Some(tail) = &block.tail {
            self.write_indent();
            self.emit_expr(tail);
            if unit_tail {
                self.out.push_str(";\n");
            } else {
                self.out.push('\n');
            }
        } else if !unit_tail {
            self.line("0");
        }
    }

    fn emit_stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Let {
                name,
                mutable,
                value,
            } => {
                let mut_kw = if *mutable { "mut " } else { "" };
                self.write_indent();
                self.out.push_str(&format!("let {mut_kw}{name}: i64 = "));
                self.emit_expr(value);
                self.out.push_str(";\n");
            }
            Stmt::Assign { name, value } => {
                self.write_indent();
                self.out.push_str(&format!("{name} = "));
                self.emit_expr(value);
                self.out.push_str(";\n");
            }
            Stmt::While { cond, body } => {
                self.write_indent();
                self.out.push_str("while (");
                self.emit_expr(cond);
                self.out.push_str(") != 0 ");
                self.emit_block(body, true, true);
            }
            Stmt::Expr(expr) => {
                self.write_indent();
                self.emit_expr(expr);
                self.out.push_str(";\n");
            }
        }
    }

    fn emit_expr(&mut self, expr: &Expr) {
        match expr {
            Expr::Int(n) => self.out.push_str(&n.to_string()),
            Expr::Ident(name) => self.out.push_str(name),
            Expr::Block(block) => {
                self.emit_block(block, false, false);
            }
            Expr::Binary { left, op, right } => {
                let op_str = match op {
                    BinOp::Add => "+",
                    BinOp::Sub => "-",
                    BinOp::Mul => "*",
                    BinOp::Div => "/",
                    BinOp::Eq => "==",
                    BinOp::NotEq => "!=",
                    BinOp::Lt => "<",
                    BinOp::Gt => ">",
                    BinOp::LtEq => "<=",
                    BinOp::GtEq => ">=",
                };
                if matches!(
                    op,
                    BinOp::Eq | BinOp::NotEq | BinOp::Lt | BinOp::Gt | BinOp::LtEq | BinOp::GtEq
                ) {
                    self.out.push_str("i64::from(");
                    self.emit_expr(left);
                    self.out.push_str(&format!(" {op_str} "));
                    self.emit_expr(right);
                    self.out.push(')');
                } else {
                    self.emit_expr(left);
                    self.out.push_str(&format!(" {op_str} "));
                    self.emit_expr(right);
                }
            }
            Expr::If {
                cond,
                then_block,
                else_block,
            } => {
                self.out.push_str("if (");
                self.emit_expr(cond);
                self.out.push_str(") != 0 ");
                self.emit_block(then_block, false, false);
                self.out.push_str(" else ");
                if let Some(eb) = else_block {
                    self.emit_block(eb, false, false);
                } else {
                    self.out.push_str("{ 0 }");
                }
            }
            Expr::Call { callee, args } => {
                if callee == "print" {
                    self.out.push_str("{ ");
                    for (i, arg) in args.iter().enumerate() {
                        if i > 0 {
                            self.out.push_str("print!(\" \"); ");
                        }
                        self.out.push_str("print!(\"{}\", ");
                        self.emit_expr(arg);
                        self.out.push_str("); ");
                    }
                    self.out.push_str("println!(); 0 }");
                    return;
                }

                self.out.push_str(&format!("{callee}("));
                for (i, arg) in args.iter().enumerate() {
                    if i > 0 {
                        self.out.push_str(", ");
                    }
                    self.emit_expr(arg);
                }
                self.out.push(')');
            }
        }
    }
}

fn compile_to_rust(rusk_src: &str) -> Result<String, String> {
    let tokens = tokenize(rusk_src)?;
    let program = Parser::new(tokens).parse_program()?;
    Analyzer::new(&program.functions).check_program(&program)?;

    let mut emitter = RustEmitter::new();
    emitter.emit_program(&program);
    Ok(emitter.out)
}

fn compile_to_exe(rusk_src: &str, out_exe: &str) -> Result<(), String> {
    let rust_code = compile_to_rust(rusk_src)?;
    let rs_path = Path::new(out_exe).with_extension("rs");
    fs::write(&rs_path, rust_code)
        .map_err(|e| format!("failed to write {}: {e}", rs_path.display()))?;

    let status = Command::new("rustc")
        .arg(&rs_path)
        .arg("-O")
        .arg("-o")
        .arg(out_exe)
        .status()
        .map_err(|e| format!("failed to run rustc: {e}"))?;

    if !status.success() {
        return Err("rustc failed to compile generated code".into());
    }
    Ok(())
}

// --- 6. Tree-Walking Interpreter (for `run` and REPL) ---

#[derive(Clone)]
struct Binding {
    val: i64,
    mutable: bool,
}

struct Interpreter {
    functions: HashMap<String, FnDef>,
    scopes: Vec<HashMap<String, Binding>>,
}

impl Interpreter {
    fn new(functions: HashMap<String, FnDef>) -> Self {
        Self {
            functions,
            scopes: vec![HashMap::new()],
        }
    }

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    fn define(&mut self, name: String, val: i64, mutable: bool) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name, Binding { val, mutable });
        }
    }

    fn get(&self, name: &str) -> Result<i64, String> {
        for scope in self.scopes.iter().rev() {
            if let Some(b) = scope.get(name) {
                return Ok(b.val);
            }
        }
        Err(format!("cannot find value `{name}` in this scope"))
    }

    fn set(&mut self, name: &str, val: i64) -> Result<(), String> {
        for scope in self.scopes.iter_mut().rev() {
            if let Some(b) = scope.get_mut(name) {
                if !b.mutable {
                    return Err(format!("cannot assign twice to immutable variable `{name}`"));
                }
                b.val = val;
                return Ok(());
            }
        }
        Err(format!("cannot find value `{name}` in this scope"))
    }

    fn eval_block(&mut self, block: &Block) -> Result<i64, String> {
        self.push_scope();
        let mut res = 0;

        for stmt in &block.stmts {
            res = self.eval_stmt(stmt)?;
        }

        if let Some(tail) = &block.tail {
            res = self.eval_expr(tail)?;
        } else if !block.stmts.is_empty() {
            res = 0;
        }

        self.pop_scope();
        Ok(res)
    }

    fn eval_stmt(&mut self, stmt: &Stmt) -> Result<i64, String> {
        match stmt {
            Stmt::Let {
                name,
                mutable,
                value,
            } => {
                let v = self.eval_expr(value)?;
                self.define(name.clone(), v, *mutable);
                Ok(0)
            }
            Stmt::Assign { name, value } => {
                let v = self.eval_expr(value)?;
                self.set(name, v)?;
                Ok(0)
            }
            Stmt::While { cond, body } => {
                while self.eval_expr(cond)? != 0 {
                    self.eval_block(body)?;
                }
                Ok(0)
            }
            Stmt::Expr(expr) => self.eval_expr(expr),
        }
    }

    fn eval_expr(&mut self, expr: &Expr) -> Result<i64, String> {
        match expr {
            Expr::Int(n) => Ok(*n),
            Expr::Ident(name) => self.get(name),
            Expr::Block(block) => self.eval_block(block),
            Expr::Binary { left, op, right } => {
                let l = self.eval_expr(left)?;
                let r = self.eval_expr(right)?;
                match op {
                    BinOp::Add => Ok(l + r),
                    BinOp::Sub => Ok(l - r),
                    BinOp::Mul => Ok(l * r),
                    BinOp::Div => {
                        if r == 0 {
                            Err("attempt to divide by zero".into())
                        } else {
                            Ok(l / r)
                        }
                    }
                    BinOp::Eq => Ok(i64::from(l == r)),
                    BinOp::NotEq => Ok(i64::from(l != r)),
                    BinOp::Lt => Ok(i64::from(l < r)),
                    BinOp::Gt => Ok(i64::from(l > r)),
                    BinOp::LtEq => Ok(i64::from(l <= r)),
                    BinOp::GtEq => Ok(i64::from(l >= r)),
                }
            }
            Expr::If {
                cond,
                then_block,
                else_block,
            } => {
                if self.eval_expr(cond)? != 0 {
                    self.eval_block(then_block)
                } else if let Some(eb) = else_block {
                    self.eval_block(eb)
                } else {
                    Ok(0)
                }
            }
            Expr::Call { callee, args } => {
                let arg_vals: Vec<i64> = args
                    .iter()
                    .map(|a| self.eval_expr(a))
                    .collect::<Result<_, _>>()?;

                if callee == "print" {
                    for (i, v) in arg_vals.iter().enumerate() {
                        if i > 0 {
                            print!(" ");
                        }
                        print!("{v}");
                    }
                    println!();
                    return Ok(0);
                }

                let fn_def = self
                    .functions
                    .get(callee)
                    .cloned()
                    .ok_or_else(|| format!("cannot find function `{callee}`"))?;

                if fn_def.params.len() != arg_vals.len() {
                    return Err(format!(
                        "function `{callee}` takes {} arguments but {} were supplied",
                        fn_def.params.len(),
                        arg_vals.len()
                    ));
                }

                let saved_scopes = std::mem::take(&mut self.scopes);
                self.scopes = vec![HashMap::new()];
                for (param, val) in fn_def.params.iter().zip(arg_vals) {
                    self.define(param.clone(), val, false);
                }
                let result = self.eval_block(&fn_def.body);
                self.scopes = saved_scopes;
                result
            }
        }
    }
}

fn run_source(src: &str) -> Result<i64, String> {
    let tokens = tokenize(src)?;
    let program = Parser::new(tokens).parse_program()?;
    Analyzer::new(&program.functions).check_program(&program)?;
    let mut interp = Interpreter::new(program.functions);
    interp.eval_block(&program.main_block)
}

fn main() {
    let mut args = env::args().skip(1);
    match args.next().as_deref() {
        Some("build") => {
            let input = args.next().unwrap_or_else(|| {
                eprintln!("usage: rusk build <input.rusk> [output.exe]");
                std::process::exit(1);
            });
            let default_out = if cfg!(windows) { "out.exe" } else { "out" };
            let output = args.next().unwrap_or_else(|| default_out.to_string());

            let src = fs::read_to_string(&input).unwrap_or_else(|e| {
                eprintln!("error reading `{input}`: {e}");
                std::process::exit(1);
            });
            if let Err(e) = compile_to_exe(&src, &output) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            println!("built {output}");
        }
        Some("emit") => {
            let input = args.next().unwrap_or_else(|| {
                eprintln!("usage: rusk emit <input.rusk> [output.rs]");
                std::process::exit(1);
            });
            let src = fs::read_to_string(&input).unwrap_or_else(|e| {
                eprintln!("error reading `{input}`: {e}");
                std::process::exit(1);
            });
            match compile_to_rust(&src) {
                Ok(rust_code) => {
                    if let Some(out_rs) = args.next() {
                        if let Err(e) = fs::write(&out_rs, rust_code) {
                            eprintln!("error writing `{out_rs}`: {e}");
                            std::process::exit(1);
                        }
                        println!("emitted {out_rs}");
                    } else {
                        print!("{rust_code}");
                    }
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    std::process::exit(1);
                }
            }
        }
        Some("run") => {
            let input = args.next().unwrap_or_else(|| {
                eprintln!("usage: rusk run <input.rusk>");
                std::process::exit(1);
            });
            let src = fs::read_to_string(&input).unwrap_or_else(|e| {
                eprintln!("error reading `{input}`: {e}");
                std::process::exit(1);
            });
            if let Err(e) = run_source(&src) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
        }
        Some(path) => {
            let src = fs::read_to_string(path).unwrap_or_else(|e| {
                eprintln!("error reading `{path}`: {e}");
                std::process::exit(1);
            });
            if let Err(e) = run_source(&src) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
        }
        None => {
            println!("Rusk REPL (type expressions or `let` statements, Ctrl+D to exit)");
            let stdin = io::stdin();
            let mut stdout = io::stdout();
            let mut interp = Interpreter::new(HashMap::new());

            loop {
                print!("rusk> ");
                let _ = stdout.flush();
                let mut line = String::new();
                if stdin.lock().read_line(&mut line).unwrap_or(0) == 0 {
                    break;
                }
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let res = tokenize(trimmed)
                    .and_then(|toks| Parser::new(toks).parse_program())
                    .and_then(|prog| {
                        interp.functions.extend(prog.functions);
                        let mut out = 0;
                        for stmt in &prog.main_block.stmts {
                            out = interp.eval_stmt(stmt)?;
                        }
                        if let Some(tail) = &prog.main_block.tail {
                            out = interp.eval_expr(tail)?;
                        }
                        Ok(out)
                    });

                match res {
                    Ok(val) => println!("= {val}"),
                    Err(e) => eprintln!("error: {e}"),
                }
            }
        }
    }
}
