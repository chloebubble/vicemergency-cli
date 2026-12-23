use std::fs;
use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::SystemTime;

use clap::{CommandFactory, Parser, ValueEnum, error::ErrorKind};

use vicemergency::display::display;
use vicemergency::feed::{
    CacheOptions, DETAIL_FIELDS, FIELDS, SortOrder, default_cache_path, fetch, load_feed_with,
};
use vicemergency::render::{Format, render};

mod area;
mod interactive;
mod spinner;
use area::Area;
use spinner::Spinner;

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
    /// Prompt for search, sorting and output options
    #[arg(short, long)]
    interactive: bool,

    /// Show matching entries and alert on stderr (case-insensitive, fuzzy by default)
    #[arg(short, long, visible_alias = "suburb", value_name = "NAME")]
    area: Option<String>,

    /// Match the area as a literal substring
    #[arg(long, conflicts_with = "regex")]
    literal: bool,

    /// Interpret the area as a regular expression
    #[arg(long)]
    regex: bool,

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
        allow_negative_numbers = true,
        value_parser = parse_non_negative_minutes
    )]
    cache_minutes: Option<u64>,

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

    let area = cli.area.as_deref().map(|name| {
        Area::new(name, cli.literal, cli.regex)
            .unwrap_or_else(|err| Cli::command().error(ErrorKind::ValueValidation, err).exit())
    });
    let sort = SortOrder::from_flags(cli.sort_time, cli.reverse);
    let cache = default_cache_path();
    let mut stderr = io::stderr();
    let stderr_is_tty = stderr.is_terminal();
    let opts = CacheOptions {
        cache_path: cache.as_deref(),
        minutes: cli.cache_minutes.unwrap_or(10),
        refresh: cli.refresh,
        now: SystemTime::now(),
        stderr_is_tty,
    };
    let mut rows = load_feed_with(cli.details, sort, &opts, &mut stderr, || {
        let _spinner = Spinner::start(stderr_is_tty, "Fetching VicEmergency feed...");
        fetch()
    })?;
    if let Some(area) = area {
        let alert = area.filter(&mut rows);
        let _ = writeln!(io::stderr(), "{alert}");
    }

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
    match interactive::parse().and_then(run) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            let _ = writeln!(io::stderr(), "vicemergency: {err}");
            ExitCode::FAILURE
        }
    }
}
