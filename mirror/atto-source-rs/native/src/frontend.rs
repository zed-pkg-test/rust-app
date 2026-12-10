//! A deliberately bounded Oreslang parser for the shared v1 scalar conformance surface.
//! No implicit support for actors, async, heap ownership, or polymorphic calls.
use logos::Logos;
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub functions: Vec<Function>,
    pub exports: Vec<Export>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportScope {
    Public,
    Package,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportKind {
    Function,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Export {
    pub name: String,
    pub scope: ExportScope,
    pub kind: ExportKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Function {
    pub name: String,
    pub exported: bool,
    pub params: Vec<String>,
    pub locals: Vec<Local>,
    pub expression: Expr,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Local {
    pub name: String,
    pub value: Expr,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expr {
    Integer(i64),
    Name(String),
    Call { name: String, args: Vec<Expr> },
    Add(Box<Expr>, Box<Expr>),
    Subtract(Box<Expr>, Box<Expr>),
    Multiply(Box<Expr>, Box<Expr>),
    Negate(Box<Expr>),
}
// Internal guarded-i32 profile: one forward terminal branch, no public AST
// change or implicit conversion into the ordinary scalar compiler.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Compare {
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
}
#[derive(Clone, Debug)]
pub(crate) enum Condition {
    Compare(Compare, Expr, Expr),
    And(Box<Condition>, Box<Condition>),
    Or(Box<Condition>, Box<Condition>),
}
#[derive(Clone, Debug)]
pub(crate) struct Guard {
    pub condition: Condition,
    pub yes: Expr,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    pub offset: usize,
    pub class: &'static str,
    pub message: String,
}
impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} at byte {}: {}",
            self.class, self.offset, self.message
        )
    }
}
impl std::error::Error for ParseError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Logos)]
enum Kind {
    #[token("pub")]
    Pub,
    #[token("export")]
    Export,
    #[token("[")]
    LBracket,
    #[token("]")]
    RBracket,
    #[token("define")]
    Define,
    #[token("static")]
    Static,
    #[token("fnc")]
    Fnc,
    #[token("return")]
    Return,
    #[token("const")]
    Const,
    #[token("val")]
    Val,
    #[token("int")]
    Int,
    #[token("as")]
    As,
    #[token("end")]
    End,
    #[token("->")]
    Arrow,
    #[token("(")]
    LParen,
    #[token(")")]
    RParen,
    #[token("{")]
    LBrace,
    #[token("}")]
    RBrace,
    #[token(";")]
    Semicolon,
    #[token(":")]
    Colon,
    #[token("=")]
    Equals,
    #[token(",")]
    Comma,
    #[token("+")]
    Plus,
    #[token("-")]
    Minus,
    #[token("*")]
    Star,
    #[token("<")]
    Lt,
    #[token("<=")]
    Le,
    #[token(">")]
    Gt,
    #[token(">=")]
    Ge,
    #[token("&&")]
    And,
    #[token("||")]
    Or,
    // Explicitly classify removed operators instead of letting a generic
    // lexer error obscure the canonical Java/LLVM diagnostic family.
    #[token("%")]
    RemovedModulo,
    #[token("^^")]
    RemovedDoubleCaret,
    #[token("^")]
    RemovedCaret,
    #[regex(r"[0-9][0-9_]*")]
    Number,
    #[regex(r"[A-Za-z_][A-Za-z0-9_]*")]
    Identifier,
    #[regex(
        r"[ \t\n\r\f\u{0085}\u{2028}\u{2029}]+|//[^\r\n\u{0085}\u{2028}\u{2029}]*",
        logos::skip,
        allow_greedy = true
    )]
    Whitespace,
}
#[derive(Clone, Debug)]
struct Token {
    kind: Kind,
    text: String,
    start: usize,
}
// Keep source comments aligned with the Logos lexer, which recognizes
// CR, LF, NEL (U+0085), LINE SEPARATOR and PARAGRAPH SEPARATOR. Offsets stay
// byte-based so a // comment cannot hide a later /* block or actor declaration.
fn line_break_width(bytes: &[u8], at: usize) -> usize {
    match bytes.get(at).copied() {
        Some(b'\r' | b'\n') => 1,
        Some(0xc2) if bytes.get(at + 1) == Some(&0x85) => 2,
        Some(0xe2)
            if bytes.get(at + 1) == Some(&0x80)
                && matches!(bytes.get(at + 2), Some(0xa8 | 0xa9)) =>
        {
            3
        }
        _ => 0,
    }
}

/// Strip nested block comments without moving token offsets. Unsupported Unicode
/// inside a comment becomes ASCII whitespace; outside stays byte-identical.
fn without_block_comments(source: &str) -> Result<String, ParseError> {
    let mut bytes = source.as_bytes().to_vec();
    let src = source.as_bytes();
    let mut i = 0;
    let mut depth = 0_u32;
    let mut open = 0_usize;
    while i < src.len() {
        // A block opener inside a // line comment is not a block comment.
        // Leave the line untouched for Logos to skip; preserve source offsets.
        if depth == 0 && i + 1 < src.len() && src[i] == b'/' && src[i + 1] == b'/' {
            while i < src.len() && line_break_width(src, i) == 0 {
                i += 1;
            }
        } else if i + 1 < src.len() && src[i] == b'/' && src[i + 1] == b'*' {
            if depth == 0 {
                open = i;
            }
            depth += 1;
            bytes[i] = b' ';
            bytes[i + 1] = b' ';
            i += 2;
        } else if i + 1 < src.len() && src[i] == b'*' && src[i + 1] == b'/' && depth > 0 {
            depth -= 1;
            bytes[i] = b' ';
            bytes[i + 1] = b' ';
            i += 2;
        } else {
            if depth > 0 && src[i] != b'\n' && src[i] != b'\r' {
                bytes[i] = b' ';
            }
            i += 1;
        }
    }
    if depth != 0 {
        return Err(ParseError {
            offset: open,
            class: "unterminated_comment",
            message: "nested /* block comment is not closed".into(),
        });
    }
    String::from_utf8(bytes).map_err(|_| ParseError {
        offset: 0,
        class: "syntax_error",
        message: "comment preprocessing failed".into(),
    })
}

// Only a single underscore between decimal digits is admitted.
// Without this check, tokens such as 1__0 and 1_ silently normalize to 10 and
// 1, allowing malformed source to compile with a different spelling.
fn normalized_integer_digits(token: &Token) -> Result<String, ParseError> {
    let bytes = token.text.as_bytes();
    for index in 0..bytes.len() {
        if bytes[index] == b'_'
            && (index == 0
                || index + 1 == bytes.len()
                || !bytes[index - 1].is_ascii_digit()
                || !bytes[index + 1].is_ascii_digit())
        {
            return Err(ParseError {
                offset: token.start + index,
                class: "syntax_error",
                message: "invalid integer digit separator".into(),
            });
        }
    }
    Ok(token.text.replace('_', ""))
}

pub const MAX_SOURCE_BYTES: usize = 256 * 1024;
pub const MAX_TOKENS: usize = 2048;
pub const MAX_PAREN_NESTING: usize = 64;
/// Bound recursive primary parsing and left-associated AST depth.
pub const MAX_PRIMARY_DEPTH: usize = 128;
pub const MAX_INFIX_OPERATORS: usize = 256;

/// Execution-domain words reserved by every Oreslang backend (Java and LLVM
/// reject them as identifiers too).
pub const EXECUTION_DOMAIN_WORDS: [&str; 3] = ["cpu", "gpu", "quantum"];

/// This compiler lowers no cpu/gpu/quantum region or CPU/GPU Task. Reject them
/// with a dedicated diagnostic before parsing, never an incidental syntax
/// error that a later grammar extension could turn into host execution.
fn reject_execution_domains(tokens: &[Token]) -> Result<(), ParseError> {
    for (index, token) in tokens.iter().enumerate() {
        if token.kind != Kind::Identifier {
            continue;
        }
        if matches!(token.text.as_str(), "await" | "suspends") {
            return Err(ParseError {
                offset: token.start,
                class: "suspension_unsupported",
                message: "suspension requires continuation-aware lowering; no scalar fallback"
                    .into(),
            });
        }
        let opens_block = tokens.get(index + 1).map(|next| next.kind) == Some(Kind::LBrace);
        let opens_task_scope = token.text == "task"
            && tokens
                .get(index + 1)
                .is_some_and(|next| next.kind == Kind::Identifier && next.text == "scope")
            && tokens.get(index + 2).map(|next| next.kind) == Some(Kind::LBrace);
        let message = if EXECUTION_DOMAIN_WORDS.contains(&token.text.as_str()) {
            format!(
                "execution domain '{}' is reserved and not lowered by this backend; no implicit CPU fallback",
                token.text
            )
        } else if opens_task_scope || (opens_block && (token.text == "task" || token.text == "nb"))
        {
            "execution task requires scheduler-aware Future lowering; no implicit inline execution"
                .into()
        } else {
            continue;
        };
        return Err(ParseError {
            offset: token.start,
            class: "execution_domain_unsupported",
            message,
        });
    }
    Ok(())
}

/// Source HTTP actors require request/mail ownership, state-loan, cancellation
/// and physical shutdown lowering. An optional host HTTP server is not proof
/// of an executable source actor. Only examine actual lexer tokens, not text
/// inside comments; preserve normal user identifiers such as `http`.
fn reject_http_actor_declarations(tokens: &[Token]) -> Result<(), ParseError> {
    for (index, token) in tokens.iter().enumerate() {
        if token.kind != Kind::Define {
            continue;
        }
        let mut cursor = index + 1;
        let mut http = false;
        while let Some(next) = tokens.get(cursor) {
            let modifier = match next.kind {
                Kind::Pub => true,
                Kind::Identifier => matches!(
                    next.text.as_str(),
                    "private"
                        | "shared"
                        | "untrusted"
                        | "serial"
                        | "http"
                        | "tcp"
                        | "websocket"
                        | "ws"
                        | "stream"
                        | "unary"
                        | "abstract"
                ),
                _ => false,
            };
            if !modifier {
                break;
            }
            http |= next.text == "http";
            cursor += 1;
        }
        if http {
            if let Some(next) = tokens.get(cursor) {
                if next.kind == Kind::Identifier
                    && matches!(next.text.as_str(), "actor" | "isoactor")
                {
                    return Err(ParseError {
                        offset: next.start,
                        class: "http_actor_backend_unsupported",
                        message: "HTTP_ACTOR_BACKEND_UNSUPPORTED: Rust scalar compiler cannot lower source HTTP actor request/mail lifetimes, guarded state, or physical shutdown".into(),
                    });
                }
            }
        }
    }
    Ok(())
}

/// This scalar backend has no singleton identity or guarded shared-memory lowering.
/// The word stays contextual for ordinary scalar identifiers.
fn reject_singleton_declarations(tokens: &[Token]) -> Result<(), ParseError> {
    for (i, token) in tokens.iter().enumerate() {
        let after = match token.kind {
            Kind::Define => {
                if tokens.get(i + 1).map(|t| t.kind) == Some(Kind::Pub) {
                    i + 2
                } else {
                    i + 1
                }
            }
            Kind::Pub if tokens.get(i + 1).map(|t| t.kind) == Some(Kind::Define) => i + 2,
            _ => continue,
        };
        if let Some(next) = tokens.get(after) {
            if next.kind == Kind::Identifier && next.text == "singleton" {
                return Err(ParseError {
                    offset: next.start,
                    class: "singleton_unsupported",
                    message: "ORES-SINGLETON-UNSUPPORTED: singleton requires compiler-resolved application-domain identity, once-only immutable publication and owned shared-region RW lowering".into(),
                });
            }
        }
    }
    Ok(())
}

pub fn parse(source: &str) -> Result<Program, ParseError> {
    parse_scalar(source, false, false, false).map(|p| p.0)
}

// The unsigned AST is intentionally internal: its integer payloads store exact
// bits, not signed mathematical values. Only the unsigned MIR path consumes it.
pub(crate) fn parse_unsigned(source: &str) -> Result<Program, ParseError> {
    parse_scalar(source, true, false, false).map(|p| p.0)
}

pub(crate) fn parse_i32(source: &str) -> Result<Program, ParseError> {
    parse_scalar(source, false, true, false).map(|p| p.0)
}

pub(crate) fn parse_guarded_i32(source: &str) -> Result<(Program, Option<Guard>), ParseError> {
    parse_scalar(source, false, true, true)
}

fn parse_scalar(
    source: &str,
    unsigned: bool,
    narrow_i32: bool,
    guarded: bool,
) -> Result<(Program, Option<Guard>), ParseError> {
    if source.len() > MAX_SOURCE_BYTES {
        return Err(ParseError {
            offset: MAX_SOURCE_BYTES,
            class: "resource_limit",
            message: "Oreslang source exceeds 256 KiB prototype limit".into(),
        });
    }
    // Reject terminal controls before comment stripping can erase evidence.
    // Offsets are UTF-8 byte offsets, matching the lexer and CLI diagnostics.
    if let Some((offset, byte)) = source
        .bytes()
        .enumerate()
        .find(|(_, byte)| matches!(*byte, 0 | 0x1b | 0x7f))
    {
        let (class, message) = if byte == 0 {
            ("source_admission", "source contains NUL byte")
        } else {
            (
                "invalid_source_control",
                "source contains terminal control byte",
            )
        };
        return Err(ParseError {
            offset,
            class,
            message: message.into(),
        });
    }
    let prepared = without_block_comments(source)?;
    let mut tokens = Vec::new();
    let mut paren_depth = 0_usize;
    for (kind, range) in Kind::lexer(&prepared).spanned() {
        let kind = match kind {
            Ok(kind) => kind,
            Err(_) => {
                // A complete unsupported declaration header must retain its
                // typed denial even when its body uses tokens outside this
                // scalar lexer (e.g. ActorMail<int>). Only the already lexed
                // prefix is inspected, never raw source or fabricated tokens.
                reject_http_actor_declarations(&tokens)?;
                return Err(ParseError {
                    offset: range.start,
                    class: "syntax_error",
                    message: "unsupported token".into(),
                });
            }
        };
        if tokens.len() >= MAX_TOKENS {
            return Err(ParseError {
                offset: range.start,
                class: "resource_limit",
                message: "token count exceeds prototype limit".into(),
            });
        }
        match kind {
            Kind::Lt | Kind::Le | Kind::Gt | Kind::Ge | Kind::And | Kind::Or if !guarded => {
                // These were formerly lexer errors. Preserve the earlier typed
                // HTTP actor header denial before the scalar token rejection.
                reject_http_actor_declarations(&tokens)?;
                return Err(ParseError {
                    offset: range.start,
                    class: "syntax_error",
                    message: "unsupported token".into(),
                });
            }
            Kind::RemovedModulo | Kind::RemovedCaret | Kind::RemovedDoubleCaret => {
                return Err(ParseError {
                    offset: range.start,
                    class: "removed_operator",
                    message: "operator is reserved; use named arithmetic functions".into(),
                });
            }
            Kind::LParen => {
                paren_depth += 1;
                if paren_depth > MAX_PAREN_NESTING {
                    return Err(ParseError {
                        offset: range.start,
                        class: "resource_limit",
                        message: "parenthesis depth exceeds prototype limit".into(),
                    });
                }
            }
            Kind::RParen => {
                paren_depth = paren_depth.saturating_sub(1);
            }
            _ => {}
        }
        tokens.push(Token {
            kind,
            text: prepared[range.clone()].to_owned(),
            start: range.start,
        });
    }
    reject_singleton_declarations(&tokens)?;
    reject_execution_domains(&tokens)?;
    reject_http_actor_declarations(&tokens)?;
    let mut parser = Parser {
        tokens,
        cursor: 0,
        source_len: source.len(),
        primary_depth: 0,
        infix_operators: 0,
        unsigned,
        narrow_i32,
        guarded,
        guard: None,
    };
    let mut functions = Vec::new();
    let mut directives = Vec::new();
    while parser.peek().is_some() {
        if guarded && !functions.is_empty() {
            return Err(ParseError {
                offset: parser.pos(),
                class: "guarded_i32_profile",
                message: "exactly one function required".into(),
            });
        }
        if parser.peek() == Some(Kind::Export) {
            directives.push(parser.export_directive()?);
        } else {
            functions.push(parser.function()?);
        }
    }
    if functions.is_empty() {
        return Err(ParseError {
            offset: 0,
            class: "syntax_error",
            message: "expected a function declaration".into(),
        });
    }
    // Resolve against the complete file, including trailing declarations.
    // A package export is a tree-shaker root, never a public object symbol.
    let mut exports = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (export, offset) in directives {
        let err = |class, message: &str| ParseError {
            offset,
            class,
            message: message.into(),
        };
        if !seen.insert(export.name.clone()) {
            return Err(err("duplicate_export", "duplicate export name"));
        }
        let mut matches = functions.iter_mut().filter(|f| f.name == export.name);
        let function = matches
            .next()
            .ok_or_else(|| err("export_unresolved", "export must name a local function"))?;
        if matches.next().is_some() {
            return Err(err(
                "duplicate_declaration",
                "ambiguous local function export",
            ));
        }
        if export.scope == ExportScope::Package && (function.exported || function.name == "main") {
            return Err(err(
                "export_visibility_conflict",
                "package export cannot name a public function or native entry point",
            ));
        }
        if export.scope == ExportScope::Public {
            function.exported = true;
        }
        exports.push(export);
    }
    Ok((Program { functions, exports }, parser.guard))
}
struct Parser {
    tokens: Vec<Token>,
    cursor: usize,
    source_len: usize,
    primary_depth: usize,
    infix_operators: usize,
    unsigned: bool,
    narrow_i32: bool,
    guarded: bool,
    guard: Option<Guard>,
}
impl Parser {
    fn peek(&self) -> Option<Kind> {
        self.tokens.get(self.cursor).map(|t| t.kind)
    }
    fn pos(&self) -> usize {
        self.tokens
            .get(self.cursor)
            .map_or(self.source_len, |t| t.start)
    }
    fn expect(&mut self, kind: Kind) -> Result<Token, ParseError> {
        if self.peek() != Some(kind) {
            return Err(ParseError {
                offset: self.pos(),
                class: "syntax_error",
                message: format!("expected {:?}, got {:?}", kind, self.peek()),
            });
        }
        let token = self.tokens[self.cursor].clone();
        self.cursor += 1;
        Ok(token)
    }
    fn export_directive(&mut self) -> Result<(Export, usize), ParseError> {
        let offset = self.expect(Kind::Export)?.start;
        self.expect(Kind::Pub)?;
        let scope = if self.peek() == Some(Kind::LBracket) {
            self.expect(Kind::LBracket)?;
            let scope = self.expect(Kind::Identifier)?;
            if scope.text != "pkg" {
                return Err(ParseError {
                    offset: scope.start,
                    class: "export_visibility_conflict",
                    message: "expected package visibility 'pkg'".into(),
                });
            }
            self.expect(Kind::RBracket)?;
            ExportScope::Package
        } else {
            ExportScope::Public
        };
        if self.peek() == Some(Kind::Fnc) {
            self.expect(Kind::Fnc)?;
        } else if self.tokens.get(self.cursor).is_some_and(|t| {
            t.kind == Kind::Identifier
                && matches!(
                    t.text.as_str(),
                    "class" | "actor" | "enum" | "module" | "struct"
                )
        }) {
            return Err(ParseError {
                offset: self.pos(),
                class: "export_kind_mismatch",
                message: "native scalar compiler only admits function exports".into(),
            });
        }
        let name = self.expect(Kind::Identifier)?.text;
        self.expect(Kind::Semicolon)?;
        Ok((
            Export {
                name,
                scope,
                kind: ExportKind::Function,
            },
            offset,
        ))
    }

    fn scalar_type_ahead(&self) -> bool {
        if self.narrow_i32 {
            self.tokens
                .get(self.cursor)
                .is_some_and(|t| t.kind == Kind::Identifier && t.text == "i32")
        } else if self.unsigned {
            self.tokens.get(self.cursor).is_some_and(|t| {
                t.kind == Kind::Identifier && matches!(t.text.as_str(), "u64" | "uint")
            })
        } else {
            self.peek() == Some(Kind::Int)
        }
    }
    fn scalar_type(&mut self) -> Result<(), ParseError> {
        if self.narrow_i32 {
            if !self.scalar_type_ahead() {
                return Err(ParseError {
                    offset: self.pos(),
                    class: "i32_type_required",
                    message: "explicit i32 required".into(),
                });
            }
            self.expect(Kind::Identifier)?;
        } else if !self.unsigned {
            self.expect(Kind::Int)?;
        } else if self.scalar_type_ahead() {
            self.expect(Kind::Identifier)?;
        } else {
            return Err(ParseError {
                offset: self.pos(),
                class: "unsigned_type_required",
                message: "explicit u64 or uint required".into(),
            });
        }
        Ok(())
    }
    fn function(&mut self) -> Result<Function, ParseError> {
        // Canonical AttoLang permits both "define pub fnc" and
        // "pub define fnc"; the declaration still must be a scalar fnc.
        let leading_define = self.peek() == Some(Kind::Define);
        if leading_define {
            self.expect(Kind::Define)?;
        }
        let exported = self.peek() == Some(Kind::Pub);
        if exported {
            self.expect(Kind::Pub)?;
        }
        if !leading_define && self.peek() == Some(Kind::Define) {
            self.expect(Kind::Define)?;
        }
        if self.peek() == Some(Kind::Static) {
            self.expect(Kind::Static)?;
        }
        self.expect(Kind::Fnc)?;
        let name = self.expect(Kind::Identifier)?.text;
        self.expect(Kind::LParen)?;
        let mut params = Vec::new();
        if self.peek() != Some(Kind::RParen) {
            loop {
                let name = if self.scalar_type_ahead() {
                    self.scalar_type()?;
                    self.expect(Kind::Identifier)?.text
                } else {
                    let name = self.expect(Kind::Identifier)?.text;
                    self.expect(Kind::Colon)?;
                    self.scalar_type()?;
                    name
                };
                params.push(name);
                if self.peek() == Some(Kind::Comma) {
                    self.expect(Kind::Comma)?;
                } else {
                    break;
                }
            }
        }
        self.expect(Kind::RParen)?;
        let uses_end = match self.peek() {
            Some(Kind::Arrow) | Some(Kind::Colon) => {
                if self.peek() == Some(Kind::Arrow) {
                    self.expect(Kind::Arrow)?;
                } else {
                    self.expect(Kind::Colon)?;
                }
                self.scalar_type()?;
                self.expect(Kind::LBrace)?;
                false
            }
            Some(Kind::As) if !self.unsigned && !self.narrow_i32 => {
                self.expect(Kind::As)?;
                true
            }
            _ => {
                return Err(ParseError {
                    offset: self.pos(),
                    class: "syntax_error",
                    message: "expected ': int {', '-> int {' or 'as'".into(),
                })
            }
        };
        let mut locals = Vec::new();
        // Canonical scalar locals are immutable by default. All admitted
        // spellings lower to the same typed local; this does not admit mut/let
        // rebinding or infer any non-integer type.
        while matches!(self.peek(), Some(Kind::Const | Kind::Val)) || self.scalar_type_ahead() {
            if self.peek() == Some(Kind::Const) {
                self.expect(Kind::Const)?;
            } else if self.peek() == Some(Kind::Val) {
                self.expect(Kind::Val)?;
            }
            let local_name = if self.scalar_type_ahead() {
                self.scalar_type()?;
                self.expect(Kind::Identifier)?.text
            } else {
                let name = self.expect(Kind::Identifier)?.text;
                if self.peek() == Some(Kind::Colon) {
                    self.expect(Kind::Colon)?;
                    self.scalar_type()?;
                }
                name
            };
            self.expect(Kind::Equals)?;
            let value = self.expression()?;
            self.expect(Kind::Semicolon)?;
            locals.push(Local {
                name: local_name,
                value,
            });
        }
        // A source-level immutable binding must never silently turn into a
        // write; the Rust scalar compiler does not yet lower let/mut.
        if let (Some(name), Some(op)) = (
            self.tokens.get(self.cursor),
            self.tokens.get(self.cursor + 1),
        ) {
            let is_bound = name.kind == Kind::Identifier
                && (params.iter().any(|param| param == &name.text)
                    || locals.iter().any(|local| local.name == name.text));
            let compound_rhs = self.tokens.get(self.cursor + 2).map(|token| token.kind);
            let is_assignment = op.kind == Kind::Equals
                || (matches!(op.kind, Kind::Plus | Kind::Minus)
                    && compound_rhs == Some(Kind::Equals));
            if is_bound && is_assignment {
                return Err(ParseError {
                    offset: name.start,
                    class: "immutable_binding",
                    message: "immutable binding cannot be reassigned; let/mut unsupported".into(),
                });
            }
        }
        let expression = if self.guarded && self.word("do") {
            self.require_word("do")?;
            self.require_word("if")?;
            let condition = self.condition_or()?;
            self.require_word("then")?;
            let yes = self.terminal_return()?;
            let no = if self.word("else") {
                self.require_word("else")?;
                let no = self.terminal_return()?;
                self.require_word("fi")?;
                no
            } else {
                self.require_word("fi")?;
                self.terminal_return()?
            };
            self.guard = Some(Guard { condition, yes });
            no
        } else {
            self.terminal_return()?
        };
        if uses_end {
            self.expect(Kind::End)?;
        } else {
            self.expect(Kind::RBrace)?;
        }
        Ok(Function {
            name,
            exported,
            params,
            locals,
            expression,
        })
    }
    fn word(&self, word: &str) -> bool {
        self.tokens
            .get(self.cursor)
            .is_some_and(|t| t.kind == Kind::Identifier && t.text == word)
    }
    fn require_word(&mut self, word: &str) -> Result<(), ParseError> {
        if !self.word(word) {
            return Err(ParseError {
                offset: self.pos(),
                class: "syntax_error",
                message: format!("expected {word}"),
            });
        }
        self.expect(Kind::Identifier)?;
        Ok(())
    }
    fn terminal_return(&mut self) -> Result<Expr, ParseError> {
        self.expect(Kind::Return)?;
        let value = self.expression()?;
        self.expect(Kind::Semicolon)?;
        Ok(value)
    }
    fn condition_atom(&mut self) -> Result<Condition, ParseError> {
        let a = self.expression()?;
        self.charge_infix()?;
        let op = match self.peek() {
            Some(Kind::Lt) => Compare::Lt,
            Some(Kind::Le) => Compare::Le,
            Some(Kind::Gt) => Compare::Gt,
            Some(Kind::Ge) => Compare::Ge,
            Some(Kind::Identifier) if self.word("eq") => Compare::Eq,
            Some(Kind::Identifier) if self.word("neq") => Compare::Ne,
            _ => {
                return Err(ParseError {
                    offset: self.pos(),
                    class: "syntax_error",
                    message: "expected signed comparison".into(),
                })
            }
        };
        self.cursor += 1;
        let b = self.expression()?;
        Ok(Condition::Compare(op, a, b))
    }
    fn condition_and(&mut self) -> Result<Condition, ParseError> {
        let mut left = self.condition_atom()?;
        while self.peek() == Some(Kind::And) {
            self.charge_infix()?;
            self.expect(Kind::And)?;
            left = Condition::And(Box::new(left), Box::new(self.condition_atom()?));
        }
        Ok(left)
    }
    fn condition_or(&mut self) -> Result<Condition, ParseError> {
        let mut left = self.condition_and()?;
        while self.peek() == Some(Kind::Or) {
            self.charge_infix()?;
            self.expect(Kind::Or)?;
            left = Condition::Or(Box::new(left), Box::new(self.condition_and()?));
        }
        Ok(left)
    }
    fn charge_infix(&mut self) -> Result<(), ParseError> {
        if self.infix_operators >= MAX_INFIX_OPERATORS {
            return Err(ParseError {
                offset: self.pos(),
                class: "resource_limit",
                message: "infix operator count exceeds prototype limit".into(),
            });
        }
        self.infix_operators += 1;
        Ok(())
    }
    fn expression(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.product()?;
        loop {
            lhs = match self.peek() {
                Some(Kind::Plus) => {
                    self.charge_infix()?;
                    self.expect(Kind::Plus)?;
                    Expr::Add(Box::new(lhs), Box::new(self.product()?))
                }
                Some(Kind::Minus) => {
                    self.charge_infix()?;
                    self.expect(Kind::Minus)?;
                    Expr::Subtract(Box::new(lhs), Box::new(self.product()?))
                }
                _ => break,
            };
        }
        Ok(lhs)
    }
    fn product(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.primary()?;
        while self.peek() == Some(Kind::Star) {
            self.charge_infix()?;
            self.expect(Kind::Star)?;
            lhs = Expr::Multiply(Box::new(lhs), Box::new(self.primary()?));
        }
        Ok(lhs)
    }
    fn primary(&mut self) -> Result<Expr, ParseError> {
        if self.primary_depth >= MAX_PRIMARY_DEPTH {
            return Err(ParseError {
                offset: self.pos(),
                class: "resource_limit",
                message: "primary expression depth exceeds prototype limit".into(),
            });
        }
        self.primary_depth += 1;
        let result = self.primary_inner();
        self.primary_depth -= 1;
        result
    }
    fn primary_inner(&mut self) -> Result<Expr, ParseError> {
        match self.peek() {
            Some(Kind::Plus) => {
                self.expect(Kind::Plus)?;
                self.primary()
            }
            Some(Kind::Number) => {
                let t = self.expect(Kind::Number)?;
                if self.unsigned {
                    let bits =
                        normalized_integer_digits(&t)?
                            .parse::<u64>()
                            .map_err(|_| ParseError {
                                offset: t.start,
                                class: "integer_overflow",
                                message: "u64 integer literal overflow".into(),
                            })?;
                    return Ok(Expr::Integer(bits as i64));
                }
                let integer =
                    normalized_integer_digits(&t)?
                        .parse::<i64>()
                        .map_err(|_| ParseError {
                            offset: t.start,
                            class: "integer_overflow",
                            message: "i64 integer literal overflow".into(),
                        })?;
                if self.narrow_i32 && i32::try_from(integer).is_err() {
                    return Err(ParseError {
                        offset: t.start,
                        class: "integer_overflow",
                        message: "i32 integer literal overflow".into(),
                    });
                }
                Ok(Expr::Integer(integer))
            }
            Some(Kind::Identifier) => {
                let name = self.expect(Kind::Identifier)?.text;
                if self.peek() != Some(Kind::LParen) {
                    return Ok(Expr::Name(name));
                }
                self.expect(Kind::LParen)?;
                let mut args = Vec::new();
                if self.peek() != Some(Kind::RParen) {
                    loop {
                        args.push(self.expression()?);
                        if self.peek() == Some(Kind::Comma) {
                            self.expect(Kind::Comma)?;
                        } else {
                            break;
                        }
                    }
                }
                self.expect(Kind::RParen)?;
                Ok(Expr::Call { name, args })
            }
            Some(Kind::Minus) => {
                let minus = self.expect(Kind::Minus)?;
                if self.unsigned {
                    return Err(ParseError {
                        offset: minus.start,
                        class: "unsigned_negation",
                        message: "unary minus is not admitted in this unsigned profile".into(),
                    });
                }
                // The signed i64 minimum is valid even though its positive
                // magnitude is outside i64.
                if self.peek() == Some(Kind::Number) {
                    let token = self.tokens[self.cursor].clone();
                    let magnitude = normalized_integer_digits(&token)?;
                    if self.narrow_i32 && magnitude == "2147483648" {
                        self.expect(Kind::Number)?;
                        return Ok(Expr::Integer(i64::from(i32::MIN)));
                    }
                    if !self.narrow_i32 && magnitude == "9223372036854775808" {
                        self.expect(Kind::Number)?;
                        return Ok(Expr::Integer(i64::MIN));
                    }
                }
                let expr = self.primary()?;
                if let Expr::Integer(value) = expr {
                    if self.narrow_i32 && value == i64::from(i32::MIN) {
                        return Err(ParseError {
                            offset: minus.start,
                            class: "integer_overflow",
                            message: "negated literal cannot fit in i32".into(),
                        });
                    }
                    return value.checked_neg().map(Expr::Integer).ok_or(ParseError {
                        offset: minus.start,
                        class: "integer_overflow",
                        message: "negated literal cannot fit in i64".into(),
                    });
                }
                Ok(Expr::Negate(Box::new(expr)))
            }
            Some(Kind::LParen) => {
                self.expect(Kind::LParen)?;
                let value = self.expression()?;
                self.expect(Kind::RParen)?;
                Ok(value)
            }
            _ => Err(ParseError {
                offset: self.pos(),
                class: "syntax_error",
                message: "expected integer, name, call, or parenthesized expression".into(),
            }),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_excessive_parenthesis_nesting_before_recursive_descent() {
        let expression = format!(
            "{}1{}",
            "(".repeat(MAX_PAREN_NESTING + 1),
            ")".repeat(MAX_PAREN_NESTING + 1)
        );
        let src = format!("fnc f(): int {{ return {expression}; }}");
        assert_eq!(parse(&src).unwrap_err().class, "resource_limit");
    }

    #[test]
    fn rejects_excessive_tokens_before_deep_ast_construction() {
        let expression = "1+".repeat(MAX_TOKENS) + "1";
        let src = format!("fnc f(): int {{ return {expression}; }}");
        assert_eq!(parse(&src).unwrap_err().class, "resource_limit");
    }

    #[test]
    fn rejects_oversized_source_before_preprocessing_comments() {
        let src = " ".repeat(MAX_SOURCE_BYTES + 1);
        assert_eq!(parse(&src).unwrap_err().class, "resource_limit");
    }

    #[test]
    fn canonical_function_call_and_underscore() {
        let ast = parse("pub fnc main(): int { return add(4_0, 2); }\nfnc add(int a, int b): int { return a+b; }").unwrap();
        assert_eq!(ast.functions[0].name, "main");
        assert_eq!(ast.functions[1].params, vec!["a", "b"]);
        assert!(matches!(ast.functions[0].expression, Expr::Call { .. }));
    }
    #[test]
    fn precedence_and_legacy_end() {
        let ast = parse("static fnc answer() as return 1 + 2 * 3; end").unwrap();
        assert!(matches!(ast.functions[0].expression, Expr::Add(..)));
    }
    #[test]
    fn nested_comments_and_minimum() {
        let ast = parse(
            "/* outer /* inner */ end */ pub fnc main(): int { return -9223372036854775808; }",
        )
        .unwrap();
        assert_eq!(ast.functions[0].expression, Expr::Integer(i64::MIN));
    }
    #[test]
    fn unclosed_comment_reports_class() {
        let err = parse("pub fnc main(): int { return 42; } /* unclosed").unwrap_err();
        assert_eq!(err.class, "unterminated_comment");
    }
    #[test]
    fn overflow_reports_class() {
        let err = parse("pub fnc main(): int { return 9223372036854775808; }").unwrap_err();
        assert_eq!(err.class, "integer_overflow");
    }
    #[test]
    fn const_locals() {
        let ast =
            parse("fnc owned(int owned): int { const local: int = owned; return local; }").unwrap();
        assert_eq!(ast.functions[0].locals.len(), 1);
    }
    #[test]
    fn ignores_double_slash_comment() {
        assert!(parse("// first\npub fnc main(): int { return 40+2; }").is_ok());
    }

    #[test]
    fn line_comment_block_opener_does_not_swallow_source() {
        let source = "// /* ignored until newline\npub fnc main(): int { return 42; }";
        let parsed = parse(source).expect("block opener inside // must be inert");
        assert_eq!(parsed.functions.len(), 1);
        assert_eq!(parsed.functions[0].expression, Expr::Integer(42));
    }

    #[test]
    fn line_comment_does_not_hide_real_unterminated_block() {
        let source = "// /* inert\n/* real unterminated block";
        let error = parse(source).expect_err("real unclosed block must still fail");
        assert_eq!(error.class, "unterminated_comment");
        assert_eq!(error.offset, source.find("\n/*").unwrap() + 1);
    }

    #[test]
    fn block_comment_does_not_turn_nested_line_markers_into_line_comments() {
        let source = "/* // /* nested */ outer */ pub fnc main(): int { return 42; }";
        let parsed = parse(source).expect("nested blocks remain valid");
        assert_eq!(parsed.functions.len(), 1);
        assert_eq!(parsed.functions[0].expression, Expr::Integer(42));
    }

    #[test]
    fn carriage_return_line_comment_is_opaque_to_block_scanner() {
        let source = "// /* not a block opener\rpub fnc main(): int { return 42; }";
        let parsed = parse(source).expect("CR terminates a line comment");
        assert_eq!(parsed.functions[0].expression, Expr::Integer(42));
    }
}
