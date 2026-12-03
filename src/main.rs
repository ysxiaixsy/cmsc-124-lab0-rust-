use std::{env, fs, path::Path, process::ExitCode, thread};

use cmsc_124_rust::{
    EXIT_BAD_INPUT, EXIT_RUNTIME_ERROR, STACK_BYTES, Stage, globals, repl, run_source,
};

const USAGE: &str = "Usage:\n  ./run\n  ./run --tokenize\n  ./run --parse\n  ./run <source-file>\n  ./run --tokenize <source-file>\n  ./run --parse <source-file>\n  ./run --eval <source-file>\n  ./run --eval\n  ./run --help";

fn main() -> ExitCode {
    let interpreter = match thread::Builder::new()
        .stack_size(STACK_BYTES)
        .spawn(run_cli)
    {
        Ok(interpreter) => interpreter,
        Err(error) => {
            eprintln!("Error: Failed to start the interpreter: {error}");
            return ExitCode::from(EXIT_RUNTIME_ERROR);
        }
    };
    // Joining only fails after a panic, which has already printed its own message.
    interpreter
        .join()
        .unwrap_or(ExitCode::from(EXIT_RUNTIME_ERROR))
}

fn run_cli() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let Some(first) = args.next() else {
        repl(Stage::Eval);
        return ExitCode::SUCCESS;
    };

    let (stage, path) = match first.to_str() {
        Some("--help") => {
            if args.next().is_some() {
                return usage_error("--help does not take a source file");
            }
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Some("--tokenize") => (Stage::Tokenize, args.next()),
        Some("--parse") => (Stage::Parse, args.next()),
        Some("--eval") => (Stage::Eval, args.next()),
        _ if first.to_string_lossy().starts_with('-') => {
            return usage_error(&format!("Unknown flag: {}", first.to_string_lossy()));
        }
        _ => (Stage::Run, Some(first)),
    };
    if args.next().is_some() {
        return usage_error("Too many arguments: expected one source file");
    }

    if let Some(path) = path {
        match fs::read_to_string(&path) {
            Ok(source) => ExitCode::from(run_source(stage, &source, &globals())),
            Err(error) => {
                eprintln!(
                    "Error: Failed to read '{}': {error}",
                    Path::new(&path).display()
                );
                ExitCode::from(EXIT_BAD_INPUT)
            }
        }
    } else {
        repl(stage);
        ExitCode::SUCCESS
    }
}

fn usage_error(message: &str) -> ExitCode {
    eprintln!("Error: {message}\n{USAGE}");
    ExitCode::from(EXIT_BAD_INPUT)
}
