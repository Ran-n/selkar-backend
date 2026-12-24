/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 12:21:51.336008
+ Revised: 	2026/12/24 13:03:01.177346
*/

//! `selkar-backend`: reads its settings, starts logging and runs the server. `--version` prints the
//! version, and `grant-admin <email>` makes an account an admin; both then exit.

use std::process::ExitCode;

use selkar_backend::config::Config;

const WORKER_THREADS: usize = 2;
const BLOCKING_THREADS: usize = 4;

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let done = match arguments[..] {
        ["--version"] => {
            println!("selkar-backend {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        [] => start(None),
        ["grant-admin", email] => start(Some(email)),
        _ => Err("usage: selkar-backend [--version | grant-admin <email>]".into()),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            eprintln!("selkar-backend: {reason}");
            ExitCode::FAILURE
        }
    }
}

/// Runs the server or, given an email, only makes that account an admin.
fn start(new_admin: Option<&str>) -> Result<(), String> {
    let config = Config::read(|name| std::env::var(name).ok()).map_err(|error| error.to_string())?;
    selkar_backend::logging::start(&config.log)?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(WORKER_THREADS)
        .max_blocking_threads(BLOCKING_THREADS)
        .enable_all()
        .build()
        .map_err(|error| format!("The runtime didn't start: {error}"))?;
    let result = runtime.block_on(async {
        match new_admin {
            Some(email) => selkar_backend::grant_admin(config, email).await,
            // The signal is registered before the port answers, so a stop sent at once is heard.
            None => selkar_backend::run(config, selkar_backend::server::stop_signal()).await,
        }
    });
    if let Err(reason) = &result {
        tracing::error!(target: "selkar_backend", %reason, "failed");
    }
    result
}
