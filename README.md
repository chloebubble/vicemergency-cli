# vicemergency

A small command-line tool for reading current Victorian emergency incidents and warnings from the VicEmergency text-only feed.

## Install

Build and install it with Cargo:

```sh
cargo install --path .
```

If you just want to try it without installing:

```sh
cargo run -- --help
```

## Usage

By default, `vicemergency` draws a styled table in a terminal and falls back to plain text when piped somewhere else.

```sh
# Show current incidents and warnings
vicemergency

# Sort by update time (newest first, or oldest first with -r)
vicemergency -t
vicemergency -tr

# Include timestamps and event URLs
vicemergency --details

# Write to a file (the format is guessed from the file extension)
vicemergency -o incidents.json
vicemergency -o incidents.csv --details

# Print a specific format to stdout
vicemergency -f markdown

# Ignore the cache and fetch the live feed
vicemergency --refresh
```

## Interactive mode

If you don't want to remember all the flags, `vicemergency -i` walks through the options one by one (area filter, match mode, sort order, extra details, output path, and format). Press Enter to keep any default shown in brackets, and any flags you already passed on the command line won't be asked again.

```sh
vicemergency -i -t -f json   # Pre-fill newest-first sorting and JSON output
vicemergency --area          # Just ask for the area name
vicemergency --regex         # Ask for a regex pattern
```

Running `vicemergency` with no arguments still prints the full feed straight away. When stdin is a terminal, leaving off a value for `--area`, `--format`, `--output`, or `--cache-minutes` (or passing `--literal` or `--regex` without an area) will prompt for the missing value instead of failing. When stdin is redirected, incomplete commands still fail unless you pass `-i` explicitly. Prompts are written to stderr, and Ctrl-D (EOF) cancels the run.

## Filtering by area

Passing `--area` (or `-a` / `--suburb`) filters the output down to entries that mention a place in the Type, Status, or Location columns, listing each match once in whatever sort order you asked for.

```sh
# Fuzzy match "North Melbourne" (catches things like "North-Melbourne" or "North Melbuorne")
vicemergency --area "North Melbourne"

# Match the exact substring anywhere in a field, case-insensitively
vicemergency -a "St. Kilda" --literal

# Match with a Rust regex and save the results
vicemergency -a '\b(Carlton|Fitzroy)\b' --regex -o matches.json
```

Matching is case-insensitive in all three modes. The default fuzzy mode compares consecutive whole words, treating whitespace and punctuation as separators, and allows a single typo (an extra, missing, swapped, or wrong character) once a query has at least five letters or digits.

A short summary of how many entries matched, including any fuzzy matches, goes to stderr so stdout and exported files only have the data. If nothing matches, you get an empty result and a notice on stderr. Keep in mind that each run only checks one snapshot of the text feed (use `--refresh` if you want fresh data), and matching a place name in text doesn't tell you whether a warning boundary actually covers where you are.

## Options

| Option | Description |
| --- | --- |
| `-i, --interactive` | Prompt for search, sorting, and output options. |
| `-a, --area <NAME>` | Filter by area name and print a match summary to stderr (alias `--suburb`). |
| `--literal` | Match the area as a plain substring instead of fuzzy matching. |
| `--regex` | Treat the area as a Rust regular expression (conflicts with `--literal`). |
| `-f, --format <FORMAT>` | Output format: `txt`, `markdown`/`md`, `html`, `rst`, `latex`/`tex`, `org`, `grid`, `csv`, `tsv`, `json`, `jsonl`/`ndjson`, `yaml`/`yml`, or `xml`. Defaults to `txt`, or is inferred from `-o`. |
| `-o, --output <OUTPUT>` | Write output to a file instead of stdout. |
| `--details` | Include raw epoch milliseconds (`Updated Ms`) and event `URL`. |
| `--plain` | Print plain text instead of the styled terminal table. |
| `--cache-minutes <N>` | Reuse the cached feed for `N` minutes (`10` by default; `0` disables caching). |
| `--refresh` | Fetch a fresh copy of the feed and update the cache. |
| `-t, --sort-time` | Sort entries by update time, newest first. |
| `-r, --reverse` | Reverse entry order (gives oldest first when combined with `--sort-time`). |

## Cache

To avoid hitting the feed on every run, `vicemergency` caches the raw HTML at `$XDG_CACHE_HOME/vicemergency/feed.html` (or `~/.cache/vicemergency/feed.html`) for 10 minutes, and only overwrites the cache when the fetched page parses cleanly.

When stderr is a terminal, cache hits print the age of the cached copy. Pass `--refresh` to pull the live feed right away, or `--cache-minutes 0` to skip the cache altogether.
