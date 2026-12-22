use std::io::{self, IsTerminal, Write};

use clap::{CommandFactory, FromArgMatches, ValueEnum};

use super::{Area, Cli, FormatArg, parse_non_negative_minutes};

pub fn parse() -> Result<Cli, Box<dyn std::error::Error>> {
    let matches = Cli::command().try_get_matches().unwrap_or_else(|original| {
        // Only relax missing values. Keep Clap's original errors for bad flags,
        // invalid values, help requests and unattended commands.
        let mut command = Cli::command();
        for id in ["area", "format", "output", "cache_minutes"] {
            command = command.mut_arg(id, |arg| arg.num_args(0..=1));
        }
        match command.try_get_matches() {
            Ok(m) if io::stdin().is_terminal() || m.get_flag("interactive") => m,
            _ => original.exit(),
        }
    });
    let mut cli = Cli::from_arg_matches(&matches)?;
    let guided = cli.interactive;
    let required = matches.contains_id("area") || cli.literal || cli.regex;
    if required && cli.area.is_none() && !guided && !io::stdin().is_terminal() {
        Cli::command()
            .error(
                clap::error::ErrorKind::MissingRequiredArgument,
                "--literal and --regex require --area <NAME>",
            )
            .exit();
    }
    let prompt_area = cli.area.is_none() && (guided || required);
    if prompt_area {
        let label = if required { "Area" } else { "Area [all]" };
        cli.area = ask(label, |s| {
            if s.is_empty() && !required {
                return Ok(None);
            }
            if s.is_empty() {
                return Err("Enter an area or pattern.".into());
            }
            Ok(Some(s.to_owned()))
        })?;
    }
    if guided && !cli.literal && !cli.regex && cli.area.is_some() {
        (cli.literal, cli.regex) = ask("Match [fuzzy] / literal / regex", |s| match s {
            "" | "fuzzy" => Ok((false, false)),
            "literal" => Ok((true, false)),
            "regex" => Ok((false, true)),
            _ => Err("Choose fuzzy, literal or regex.".into()),
        })?;
    }
    if (guided || prompt_area)
        && let Some(name) = &cli.area
        && let Err(err) = Area::new(name, cli.literal, cli.regex)
    {
        writeln!(io::stderr(), "{err}")?;
        cli.area = Some(ask("Area", |s| {
            Area::new(s, cli.literal, cli.regex)?;
            Ok(s.to_owned())
        })?);
    }
    if guided && !cli.sort_time && !cli.reverse {
        (cli.sort_time, cli.reverse) =
            ask("Order [feed] / newest / oldest / reverse", |s| match s {
                "" | "feed" => Ok((false, false)),
                "newest" => Ok((true, false)),
                "oldest" => Ok((true, true)),
                "reverse" => Ok((false, true)),
                _ => Err("Choose feed, newest, oldest or reverse.".into()),
            })?;
    }
    if guided && !cli.details {
        cli.details = ask("Include timestamps and URLs? [y/N]", |s| {
            match s.to_ascii_lowercase().as_str() {
                "" | "n" | "no" => Ok(false),
                "y" | "yes" => Ok(true),
                _ => Err("Enter yes or no.".into()),
            }
        })?;
    }
    if cli.cache_minutes.is_none() && matches.contains_id("cache_minutes") {
        cli.cache_minutes = Some(ask("Cache minutes [10]", |s| {
            if s.is_empty() {
                Ok(10)
            } else {
                parse_non_negative_minutes(s)
            }
        })?);
    }
    if cli.output.is_none() && (guided || matches.contains_id("output")) {
        let label = if matches.contains_id("output") {
            "Output file"
        } else {
            "Output file [stdout]"
        };
        cli.output = ask(label, |s| {
            if s.is_empty() && matches.contains_id("output") {
                return Err("Enter a file path.".into());
            }
            Ok((!s.is_empty()).then(|| s.into()))
        })?;
    }
    if cli.format.is_none() && (guided || matches.contains_id("format")) {
        cli.format = ask(
            "Format [auto], e.g. txt, json, csv, markdown",
            |s| match s {
                "" | "auto" => Ok(None),
                _ => FormatArg::from_str(s, true).map(Some),
            },
        )?;
    }
    Ok(cli)
}

fn ask<T>(label: &str, parse: impl Fn(&str) -> Result<T, String>) -> io::Result<T> {
    let mut stderr = io::stderr().lock();
    loop {
        write!(stderr, "{label}: ")?;
        stderr.flush()?;
        let mut line = String::new();
        if io::stdin().read_line(&mut line)? == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "input ended, cancelled",
            ));
        }
        match parse(line.trim()) {
            Ok(value) => return Ok(value),
            Err(message) => writeln!(stderr, "{message}")?,
        }
    }
}
