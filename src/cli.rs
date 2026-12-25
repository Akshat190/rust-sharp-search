//! Command-line argument parsing for the `sharpsight` binary.

use crate::mcp::HTTP_PORT;

/// Options for a normal server run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cli {
    /// Serve MCP over Streamable HTTP instead of stdio.
    pub http: bool,
    /// Retry blocked or sparse pages as link-preview user agents.
    pub fallbacks: bool,
    /// Fall back to an Internet Archive snapshot when a page is still blocked or fails.
    pub archive_fallback: bool,
    /// Port for the HTTP transport (ignored for stdio).
    pub port: u16,
    /// SearXNG base URL from the command line (overrides the `SEARXNG_URL` environment variable).
    pub searxng_url: Option<String>,
}

impl Default for Cli {
    fn default() -> Self {
        Self {
            http: false,
            fallbacks: true,
            archive_fallback: true,
            port: HTTP_PORT,
            searxng_url: None,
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
            "--no-archive" => cli.archive_fallback = false,
            "-h" | "--help" => return Ok(Command::Help),
            "-V" | "--version" => return Ok(Command::Version),
            "--port" => {
                let value = iter
                    .next()
                    .ok_or_else(|| "option --port needs a value".to_string())?;
                cli.port = parse_port(&value)?;
            }
            "--searxng-url" => {
                let value = iter
                    .next()
                    .ok_or_else(|| "option --searxng-url needs a value".to_string())?;
                cli.searxng_url = Some(parse_searxng_url(&value)?);
            }
            other => {
                if let Some(value) = other.strip_prefix("--port=") {
                    cli.port = parse_port(value)?;
                } else if let Some(value) = other.strip_prefix("--searxng-url=") {
                    cli.searxng_url = Some(parse_searxng_url(value)?);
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

fn parse_searxng_url(value: &str) -> Result<String, String> {
    let invalid = || format!("invalid SearXNG URL: {value} (expected http:// or https://)");
    let trimmed = value.trim();
    let parsed = url::Url::parse(trimmed).map_err(|_| invalid())?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return Err(invalid());
    }
    Ok(trimmed.trim_end_matches('/').to_string())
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

                archive_fallback: true,
                port: 8080,
                searxng_url: None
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

                archive_fallback: true,
                port: 8080,
                searxng_url: None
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
    fn searxng_url_forms() {
        assert_eq!(
            run(&["--searxng-url", "http://127.0.0.1:8888"])
                .searxng_url
                .as_deref(),
            Some("http://127.0.0.1:8888")
        );
        assert_eq!(
            run(&["--searxng-url=https://search.example/"])
                .searxng_url
                .as_deref(),
            Some("https://search.example")
        );
        assert_eq!(
            run(&["--searxng-url", "  https://search.example/base/  "])
                .searxng_url
                .as_deref(),
            Some("https://search.example/base")
        );
    }

    #[test]
    fn invalid_searxng_urls_are_errors() {
        for args in [
            vec!["--searxng-url"],
            vec!["--searxng-url="],
            vec!["--searxng-url", "not-a-url"],
            vec!["--searxng-url", "ftp://example.com"],
            vec!["--searxng-url", "http://"],
            vec!["--searxng-url=file:///etc/passwd"],
        ] {
            let error = parse(&args).unwrap_err();
            assert!(
                error.contains("--searxng-url") || error.contains("invalid SearXNG URL"),
                "{args:?}: {error}"
            );
        }
    }

    #[test]
    fn no_archive_flag() {
        assert!(run(&[]).archive_fallback);
        let cli = run(&["--no-archive"]);
        assert!(!cli.archive_fallback);
        assert!(cli.fallbacks);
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
