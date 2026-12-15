#![forbid(unsafe_code)]
//! SigmaOS-night-light — GNOME night-light control via gsettings.
//!
//! Commands:
//!   status                  Show all night-light settings
//!   enable|disable          Toggle night-light-enabled
//!   auto on|off             Toggle sunrise/sunset schedule
//!   temp KELVIN             Set color temperature (1000–6500)
//!   schedule HH:MM HH:MM    Set manual window
//!
//! Env: SIGMAOS_GSETTINGS.

use std::process::ExitCode;

use night_light::{validate_temperature, validate_time, NightLight};

fn fail(msg: impl std::fmt::Display) -> ExitCode {
    eprintln!("sigmaos-night-light: {msg}");
    ExitCode::FAILURE
}

const USAGE: &str = "usage: sigmaos-night-light <command>\n\
         \n\
         commands:\n\
         \x20 status\n\
         \x20 enable|disable\n\
         \x20 auto on|off\n\
         \x20 temp KELVIN\n\
         \x20 schedule HH:MM HH:MM";

fn usage() -> ! {
    eprintln!("{USAGE}");
    std::process::exit(2);
}

fn help() -> ! {
    println!("{USAGE}");
    std::process::exit(0);
}

fn on_off(s: &str) -> Result<bool, ExitCode> {
    match s {
        "on" | "true" | "yes" | "1" => Ok(true),
        "off" | "false" | "no" | "0" => Ok(false),
        _ => {
            eprintln!("sigmaos-night-light: expected on|off");
            Err(ExitCode::FAILURE)
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        help();
    }
    let nl = NightLight::new();
    match args[0].as_str() {
        "status" => match nl.status() {
            Ok(st) => {
                println!("enabled: {}", st.enabled);
                println!("automatic schedule: {}", st.automatic);
                println!("temperature: {}K", st.temperature);
                println!("schedule: {} → {}", st.schedule_from, st.schedule_to);
                ExitCode::SUCCESS
            }
            Err(e) => fail(e),
        },
        "enable" => match nl.set_enabled(true) {
            Ok(()) => {
                println!("night light enabled");
                ExitCode::SUCCESS
            }
            Err(e) => fail(e),
        },
        "disable" => match nl.set_enabled(false) {
            Ok(()) => {
                println!("night light disabled");
                ExitCode::SUCCESS
            }
            Err(e) => fail(e),
        },
        "auto" => {
            let Some(v) = args.get(1) else { usage() };
            match on_off(v) {
                Ok(b) => match nl.set_automatic(b) {
                    Ok(()) => {
                        println!("automatic schedule {}", if b { "on" } else { "off" });
                        ExitCode::SUCCESS
                    }
                    Err(e) => fail(e),
                },
                Err(c) => c,
            }
        }
        "temp" => {
            let Some(v) = args.get(1) else { usage() };
            let k: u32 = match v.parse() {
                Ok(k) => k,
                Err(_) => return fail(format_args!("invalid temperature {v:?}")),
            };
            if let Err(e) = validate_temperature(k) {
                return fail(e);
            }
            match nl.set_temperature(k) {
                Ok(()) => {
                    println!("temperature set to {k}K");
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        "schedule" => {
            let (Some(from), Some(to)) = (args.get(1), args.get(2)) else {
                usage()
            };
            if let Err(e) = validate_time(from).and_then(|_| validate_time(to)) {
                return fail(e);
            }
            match nl.set_schedule(from, to) {
                Ok(()) => {
                    println!("schedule set to {from} → {to}");
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        _ => usage(),
    }
}
