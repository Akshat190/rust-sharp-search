//! Command-line argument parsing for the `sharp-search` binary.

use crate::mcp::HTTP_PORT;

/// Options for a normal server run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cli {
    /// Serve MCP over Streamable HTTP instead of stdio.
    pub http: bool,
    /// Retry blocked or sparse pages as link-preview user agents.
    pub fallbacks: bool,
    /// Port for the HTTP transport (ignored for stdio).
    pub port: u16,
}

impl Default for Cli {
    fn default() -> Self {
        Self {
            http: false,
            fallbacks: true,
            port: HTTP_PORT,
        }
    }
}

/// What the command line asked the binary to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Run(Cli),
    Help,
    Version,
}

/// Parse arguments (without the program name).
///
/// Unknown options and invalid values are returned as readable errors.
pub fn parse<I, S>(args: I) -> Result<Command, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut cli = Cli::default();
    let mut iter = args.into_iter().map(|arg| arg.as_ref().to_string());
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--http" => cli.http = true,
            "--no-fallbacks" => cli.fallbacks = false,
            "-h" | "--help" => return Ok(Command::Help),
            "-V" | "--version" => return Ok(Command::Version),
            "--port" => {
                let value = iter
                    .next()
                    .ok_or_else(|| "option --port needs a value".to_string())?;
                cli.port = parse_port(&value)?;
            }
            other => {
                if let Some(value) = other.strip_prefix("--port=") {
                    cli.port = parse_port(value)?;
                } else {
                    return Err(format!("unknown option: {other}"));
                }
            }
        }
    }
    Ok(Command::Run(cli))
}

fn parse_port(value: &str) -> Result<u16, String> {
    let invalid = || format!("invalid port: {value} (expected 1-65535)");
    let port: u16 = value.trim().parse().map_err(|_| invalid())?;
    if port == 0 {
        return Err(invalid());
    }
    Ok(port)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(args: &[&str]) -> Cli {
        match parse(args) {
            Ok(Command::Run(cli)) => cli,
            other => panic!("expected Run, got {other:?}"),
        }
    }

    #[test]
    fn defaults() {
        assert_eq!(
            run(&[]),
            Cli {
                http: false,
                fallbacks: true,
                port: 8080
            }
        );
    }

    #[test]
    fn flags() {
        assert_eq!(
            run(&["--http", "--no-fallbacks"]),
            Cli {
                http: true,
                fallbacks: false,
                port: 8080
            }
        );
    }

    #[test]
    fn port_forms() {
        assert_eq!(run(&["--http", "--port", "9000"]).port, 9000);
        assert_eq!(run(&["--port=65535"]).port, 65535);
        assert_eq!(run(&["--port", "1"]).port, 1);
    }

    #[test]
    fn invalid_ports_are_errors() {
        for args in [
            vec!["--port"],
            vec!["--port", "0"],
            vec!["--port", "65536"],
            vec!["--port", "abc"],
            vec!["--port="],
            vec!["--port=-1"],
        ] {
            let error = parse(&args).unwrap_err();
            assert!(
                error.contains("--port") || error.contains("invalid port"),
                "{args:?}: {error}"
            );
        }
    }

    #[test]
    fn help_and_version_short_circuit() {
        for flag in ["-h", "--help"] {
            assert_eq!(parse(["--http", flag]), Ok(Command::Help));
        }
        for flag in ["-V", "--version"] {
            assert_eq!(parse([flag]), Ok(Command::Version));
        }
    }

    #[test]
    fn unknown_option_is_an_error() {
        assert_eq!(
            parse(["--bogus"]),
            Err("unknown option: --bogus".to_string())
        );
    }
}
