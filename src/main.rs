use std::fs;
use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, ValueEnum};

use vicemergency::display::display;
use vicemergency::feed::{DETAIL_FIELDS, FIELDS, SortOrder, load_feed};
use vicemergency::render::{Format, render};

#[derive(Debug, Clone, Copy, ValueEnum)]
enum FormatArg {
    Csv,
    Grid,
    Html,
    Json,
    Jsonl,
    Latex,
    Markdown,
    Md,
    Ndjson,
    Org,
    Rst,
    Tex,
    Tsv,
    Txt,
    Xml,
    Yaml,
    Yml,
}

impl From<FormatArg> for Format {
    fn from(arg: FormatArg) -> Self {
        match arg {
            FormatArg::Csv => Self::Csv,
            FormatArg::Grid => Self::Grid,
            FormatArg::Html => Self::Html,
            FormatArg::Json => Self::Json,
            FormatArg::Jsonl | FormatArg::Ndjson => Self::Jsonl,
            FormatArg::Latex | FormatArg::Tex => Self::Latex,
            FormatArg::Markdown | FormatArg::Md => Self::Markdown,
            FormatArg::Org => Self::Org,
            FormatArg::Rst => Self::Rst,
            FormatArg::Tsv => Self::Tsv,
            FormatArg::Txt => Self::Txt,
            FormatArg::Xml => Self::Xml,
            FormatArg::Yaml | FormatArg::Yml => Self::Yaml,
        }
    }
}

fn parse_non_negative_minutes(raw: &str) -> Result<u64, String> {
    let value: i64 = raw
        .parse()
        .map_err(|_| format!("invalid int value: '{raw}'"))?;
    if value < 0 {
        return Err("--cache-minutes must be non-negative".to_string());
    }
    Ok(value as u64)
}

#[derive(Debug, Parser)]
#[command(about = "Fetch VicEmergency incidents and warnings.")]
struct Cli {
    /// Default txt, inferred from known output extensions
    #[arg(short = 'f', long = "format", value_enum)]
    format: Option<FormatArg>,

    /// Write to this file
    #[arg(short = 'o', long = "output", value_name = "OUTPUT")]
    output: Option<PathBuf>,

    /// Include epoch milliseconds and event URL
    #[arg(long)]
    details: bool,

    /// Disable rich terminal tables
    #[arg(long)]
    plain: bool,

    /// Reuse the feed for N minutes (default 10, 0 disables caching)
    #[arg(
        long = "cache-minutes",
        value_name = "N",
        default_value = "10",
        allow_hyphen_values = true,
        value_parser = parse_non_negative_minutes
    )]
    cache_minutes: u64,

    /// Fetch now and update the cache
    #[arg(long)]
    refresh: bool,

    /// Sort entries by update time (newest first)
    #[arg(short = 't', long = "sort-time")]
    sort_time: bool,

    /// Reverse entry order (oldest first with --sort-time)
    #[arg(short = 'r', long = "reverse")]
    reverse: bool,
}

fn resolve_format(cli: &Cli) -> Format {
    if let Some(arg) = cli.format {
        return arg.into();
    }
    let suffix = cli
        .output
        .as_deref()
        .and_then(|path| path.extension())
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase);
    suffix
        .as_deref()
        .and_then(Format::from_name)
        .unwrap_or(Format::Txt)
}

fn run(cli: Cli) -> Result<(), Box<dyn std::error::Error>> {
    let fmt = resolve_format(&cli);
    let mut fields: Vec<&str> = FIELDS.to_vec();
    if cli.details {
        fields.extend_from_slice(&DETAIL_FIELDS);
    }

    let sort = SortOrder::from_flags(cli.sort_time, cli.reverse);
    let rows = load_feed(cli.details, sort, cli.cache_minutes, cli.refresh)?;

    if fmt == Format::Txt && cli.output.is_none() && io::stdout().is_terminal() && !cli.plain {
        if let Err(err) = display(&fields, &rows)
            && err.kind() != io::ErrorKind::BrokenPipe
        {
            return Err(err.into());
        }
    } else {
        let data = render(fmt, &fields, &rows);
        if let Some(path) = cli.output {
            fs::write(path, data.as_bytes())?;
        } else {
            let mut stdout = io::stdout().lock();
            if let Err(err) = stdout
                .write_all(data.as_bytes())
                .and_then(|()| stdout.flush())
                && err.kind() != io::ErrorKind::BrokenPipe
            {
                return Err(err.into());
            }
        }
    }

    Ok(())
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            let _ = writeln!(io::stderr(), "vicemergency: {err}");
            ExitCode::FAILURE
        }
    }
}
