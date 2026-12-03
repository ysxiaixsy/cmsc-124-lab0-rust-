// TrapScript: the scanner, parser and evaluator, and the one path that runs source through
// them. main.rs only reads the command line and hands a file or the REPL to this
mod ast;
mod environment;
mod error;
mod evaluator;
mod gas;
mod natives;
mod parser;
mod printer;
mod receipt;
mod runtime;
mod tokenizer;
mod tokens;
mod value;

use std::io::{self, Write};

pub use environment::Environment;
pub use natives::globals;
use parser::Parser;
use tokenizer::tokenizer;

// The parser and evaluator recurse once per level of nesting, and the default main-thread
// stack is only 1 MB on Windows. parser::MAX_NESTING is sized to fit inside this, and
// evaluator::CALL_STACK_BYTES is the share of it that calls are allowed to fill.
pub const STACK_BYTES: usize = 256 * 1024 * 1024;

// Exit codes, following sysexits: 65 (EX_DATAERR) for a bad command line, unreadable file, or
// scan or parse error, and 70 (EX_SOFTWARE) for a runtime error or an interpreter failure.
pub const EXIT_OK: u8 = 0;
pub const EXIT_BAD_INPUT: u8 = 65;
pub const EXIT_RUNTIME_ERROR: u8 = 70;

#[derive(Clone, Copy)]
pub enum Stage {
    Run,
    Tokenize,
    Parse,
    Eval,
}

// Files and REPL lines share the same scan, parse, and evaluation path.
pub fn run_source(stage: Stage, source: &str, environment: &Environment) -> u8 {
    // A byte-order mark at the very start says how the text is encoded, not what it says.
    // Notepad can save one, and Windows PowerShell adds one when it pipes text in, so it is
    // skipped here rather than reported as an unexpected character on line 1.
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let scanned = tokenizer(source);
    if !scanned.errors.is_empty() {
        // Token mode also reports the tokens preceding the first scan error.
        if let Stage::Tokenize = stage
            && let Some(end) = scanned.first_error_at
        {
            for token in &scanned.tokens[..end] {
                eprintln!("{token:#?}");
            }
        }
        for error in scanned.errors {
            eprintln!("Error: {error}");
        }
        return EXIT_BAD_INPUT;
    }
    if let Stage::Tokenize = stage {
        for token in scanned.tokens {
            println!("{token:#?}");
        }
        return EXIT_OK;
    }

    // Reject the whole source before printing trees or evaluating expressions.
    let program = match Parser::new(scanned.tokens).parse() {
        Ok(program) => program,
        Err(errors) => {
            for error in errors {
                eprintln!("{}", error.message);
            }
            return EXIT_BAD_INPUT;
        }
    };
    // the two execution modes differ only in what a bare expression statement does
    let output = match stage {
        Stage::Parse => {
            printer::print(&program, |tree| println!("{tree}"));
            return EXIT_OK;
        }
        Stage::Eval => evaluator::Output::EveryValue,
        Stage::Run => evaluator::Output::PrintOnly,
        // token mode has already returned, before parsing
        Stage::Tokenize => unreachable!(),
    };
    if let Err(error) =
        evaluator::evaluate(&program, environment, output, |value| println!("{value}"))
    {
        eprintln!("{error}");
        return EXIT_RUNTIME_ERROR;
    }
    EXIT_OK
}

pub fn repl(stage: Stage) {
    // One environment for the whole session: a runtime error ends a line, not its variables.
    let environment = natives::globals();
    loop {
        print!("> ");
        if let Err(error) = io::stdout().flush() {
            eprintln!("Error: Failed to write prompt: {error}");
            break;
        }

        let mut line = String::new();
        match natives::read_input_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {
                // Trim only the line ending; spaces may belong to a string.
                run_source(stage, line.trim_end_matches(['\r', '\n']), &environment);
            }
            Err(error) => {
                eprintln!("Error: Failed to read input: {error}");
                break;
            }
        }
    }
    println!();
}
