//! Launcher for Qubit Studio.
//!
//! The server binds loopback, opens the browser and runs until the process is
//! stopped. Environment overrides (`QUBIT_PORT`, `QUBIT_TOKEN`,
//! `QUBIT_NO_OPEN`) exist for headless tests; normal use needs no terminal
//! interaction beyond starting the binary.

use qubit_studio::{StudioConfig, run};

fn main() {
    let mut config = StudioConfig::default();
    if let Ok(port) = std::env::var("QUBIT_PORT") {
        if let Ok(port) = port.parse::<u16>() {
            config.port = port;
        }
    }
    if let Ok(token) = std::env::var("QUBIT_TOKEN") {
        if !token.is_empty() {
            config.token = Some(token);
        }
    }
    if std::env::var("QUBIT_NO_OPEN").is_ok() {
        config.open_browser = false;
    }
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--port" => {
                if let Some(value) = args.next() {
                    if let Ok(port) = value.parse::<u16>() {
                        config.port = port;
                    }
                }
            }
            "--token" => {
                if let Some(value) = args.next() {
                    if !value.is_empty() {
                        config.token = Some(value);
                    }
                }
            }
            "--no-open" => config.open_browser = false,
            "--help" | "-h" => {
                println!("Qubit Studio launcher");
                println!("  --port <PORT>   loopback port (0 chooses one)");
                println!("  --no-open       do not launch a browser");
                println!("The Studio itself is a browser app; there is no CLI mode.");
                return;
            }
            _ => {}
        }
    }
    match run(config) {
        Ok(handle) => handle.wait(),
        Err(error) => {
            eprintln!("Qubit Studio failed to start: {error}");
            std::process::exit(1);
        }
    }
}
