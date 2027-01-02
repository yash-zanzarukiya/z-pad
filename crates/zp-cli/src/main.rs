use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

#[derive(Debug, PartialEq, Eq)]
enum ParsedArgs {
    Help,
    Version,
    Paths(Vec<PathBuf>),
}

fn parse_args<I>(args: I, cwd: Option<&Path>) -> Result<ParsedArgs, String>
where
    I: IntoIterator<Item = OsString>,
{
    let mut paths = Vec::new();
    let mut after_double_dash = false;

    for arg in args.into_iter().skip(1) {
        if arg.is_empty() {
            continue;
        }
        if !after_double_dash
            && let Some(s) = arg.to_str()
        {
            match s {
                "-h" | "--help" => return Ok(ParsedArgs::Help),
                "-V" | "--version" => return Ok(ParsedArgs::Version),
                "--" => {
                    after_double_dash = true;
                    continue;
                }
                _ if s.starts_with('-') => {
                    return Err(format!("unknown option '{s}' (run 'zp --help')"));
                }
                _ => {}
            }
        }
        let raw = PathBuf::from(arg);
        let resolved = if raw.is_absolute() {
            raw
        } else if let Some(base) = cwd {
            base.join(raw)
        } else {
            raw
        };
        if resolved.is_dir() {
            return Err(format!(
                "'{}' is a directory (Z Pad edits single files)",
                resolved.display()
            ));
        }
        paths.push(resolved);
    }

    Ok(ParsedArgs::Paths(paths))
}

fn locate_gui_exe() -> Result<PathBuf, String> {
    let exe_name = if cfg!(target_os = "windows") {
        "z-pad.exe"
    } else {
        "z-pad"
    };
    let current = std::env::current_exe().map_err(|e| format!("failed to locate zp: {e}"))?;
    let dir = current
        .parent()
        .ok_or_else(|| "failed to resolve zp directory".to_string())?;
    let candidate = dir.join(exe_name);
    if candidate.is_file() {
        Ok(candidate)
    } else {
        Err(format!("could not find '{exe_name}' next to '{}'", current.display()))
    }
}

fn main() -> ExitCode {
    let cwd = std::env::current_dir().ok();
    let parsed = match parse_args(std::env::args_os(), cwd.as_deref()) {
        Ok(p) => p,
        Err(err) => {
            eprintln!("zp: {err}");
            return ExitCode::FAILURE;
        }
    };

    match parsed {
        ParsedArgs::Help => {
            println!("Usage: zp [file...]");
            println!("Opens Z Pad or forwards existing/new file paths to the running instance.");
            ExitCode::SUCCESS
        }
        ParsedArgs::Version => {
            println!("zp {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        ParsedArgs::Paths(paths) => {
            let gui = match locate_gui_exe() {
                Ok(p) => p,
                Err(err) => {
                    eprintln!("zp: {err}");
                    return ExitCode::FAILURE;
                }
            };
            let mut cmd = Command::new(gui);
            cmd.args(&paths);
            if let Err(err) = cmd.spawn() {
                eprintln!("zp: failed to launch Z Pad: {err}");
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_args_resolves_relative_and_nonexistent_paths() {
        let cwd = std::env::temp_dir();
        let res = parse_args(
            vec![
                OsString::from("zp"),
                OsString::from("new-note-12345.md"),
            ],
            Some(&cwd),
        );
        assert_eq!(
            res,
            Ok(ParsedArgs::Paths(vec![cwd.join("new-note-12345.md")]))
        );
    }

    #[test]
    fn parse_args_handles_flags_double_dash_and_directories() {
        let cwd = std::env::temp_dir();
        assert_eq!(
            parse_args(vec![OsString::from("zp"), OsString::from("--help")], Some(&cwd)),
            Ok(ParsedArgs::Help)
        );
        assert_eq!(
            parse_args(vec![OsString::from("zp"), OsString::from("-V")], Some(&cwd)),
            Ok(ParsedArgs::Version)
        );
        assert_eq!(
            parse_args(
                vec![
                    OsString::from("zp"),
                    OsString::from("--"),
                    OsString::from("-dash.txt"),
                ],
                Some(&cwd),
            ),
            Ok(ParsedArgs::Paths(vec![cwd.join("-dash.txt")]))
        );
        assert!(parse_args(vec![OsString::from("zp"), OsString::from("--bogus")], Some(&cwd)).is_err());
        assert!(parse_args(vec![OsString::from("zp"), cwd.as_os_str().to_os_string()], Some(&cwd)).is_err());
    }
}
