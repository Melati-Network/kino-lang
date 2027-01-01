use std::io::{self, BufReader};
use std::process::ExitCode;

fn main() -> ExitCode {
    let stdin = io::stdin();
    let stdout = io::stdout();
    if let Err(err) = kino_lsp::run_stdio(BufReader::new(stdin.lock()), stdout.lock()) {
        eprintln!("kino-lsp error: {err}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
