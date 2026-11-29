//! `daedalus-ls`: the bundled fallback language server (LSP over stdio).
//! The logic lives in `daedalus_core::ls_server`; this binary only wires
//! stdin/stdout. Built with the same edition feature as the IDE, so it
//! serves exactly that edition's languages.

fn main() {
    let code =
        match daedalus_core::ls_server::run(std::io::stdin().lock(), std::io::stdout().lock()) {
            Ok(code) => code,
            Err(e) => {
                eprintln!("daedalus-ls: {e}");
                1
            }
        };
    std::process::exit(code);
}
