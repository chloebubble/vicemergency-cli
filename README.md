# vicemergency

Fetch Victoria emergency incidents and warnings from the VicEmergency text-only feed.

## Install

Install the binary with Cargo:

```sh
cargo install --path .
```

Or run it directly:

```sh
cargo run -- --help
```

## Usage

`vicemergency` prints a styled table in a terminal and plain text when piped.

```sh
# Show current incidents and warnings
vicemergency

# Sort by update time (newest first, or oldest first with -r)
vicemergency -t
vicemergency -tr

# Include timestamps and event URLs
vicemergency --details

# Export to a file (format follows the file extension)
vicemergency -o incidents.json
vicemergency -o incidents.csv --details

# Print a specific format to stdout
vicemergency -f markdown

# Force a live fetch and update the cache
vicemergency --refresh
```

## Interactive mode

Run `vicemergency -i` for a guided search. Choose an area, matching mode, sort order, details, output file and format. Press Enter to accept a bracketed default. Flags you supply up front skip the corresponding prompts.

```sh
vicemergency -i -t -f json   # Preselect newest first and JSON
vicemergency --area          # Prompt only for the area
vicemergency --regex         # Prompt for a regular expression
```

With no arguments, the CLI still shows all entries immediately. With terminal input, missing values for `--area`, `--format`, `--output` or `--cache-minutes` trigger prompts. So do `--literal` and `--regex` without an area. With redirected input, incomplete commands fail unless you explicitly pass `-i`. Prompts go to stderr. End of input cancels the run.

## Area alerts

Use `--area` (also `-a` or `--suburb`) to show only entries mentioning a place in Type, Status, or Location. Each matching entry appears once, in the requested sort order.

```sh
# Find North Melbourne, including North-Melbourne and North Melbuorne
vicemergency --area "North Melbourne"

# Match the exact text anywhere in a field, ignoring case
vicemergency -a "St. Kilda" --literal

# Search for either suburb and export matching entries
vicemergency -a '\b(Carlton|Fitzroy)\b' --regex -o matches.json
```

All modes ignore case by default. Fuzzy matching compares consecutive whole words, treating punctuation and whitespace as separators. Names with at least five letters or digits allow one insertion, deletion, substitution, or adjacent swap within the same word count.

The CLI reports the match count and the number of approximate matches on stderr, leaving stdout and exports clean. If nothing matches, it returns an empty result and a notice. Each run checks one feed snapshot. Use `--refresh` to bypass the cache. A text match alone cannot tell you whether a warning covers your location.

## Options

| Option | Description |
| --- | --- |
| `-i, --interactive` | Prompt for search, sorting and output options. |
| `-a, --area <NAME>` | Filter by area and report matches on stderr (alias `--suburb`). |
| `--literal` | Match the area as a literal substring. |
| `--regex` | Interpret the area as a Rust regular expression. Mutually exclusive with `--literal`. |
| `-f, --format <FORMAT>` | Set output format (`txt`, `markdown`/`md`, `html`, `rst`, `latex`/`tex`, `org`, `grid`, `csv`, `tsv`, `json`, `jsonl`/`ndjson`, `yaml`/`yml`, `xml`). Default: `txt`, or inferred from `-o`. |
| `-o, --output <OUTPUT>` | Write output to a file. |
| `--details` | Include epoch milliseconds (`Updated Ms`) and event `URL`. |
| `--plain` | Disable the styled terminal table. |
| `--cache-minutes <N>` | Reuse the cached feed for `N` minutes (`10` by default; `0` disables caching). |
| `--refresh` | Fetch live data and update the cache. |
| `-t, --sort-time` | Sort entries by update time, newest first. |
| `-r, --reverse` | Reverse entry order (oldest first with `--sort-time`). |

## Cache

`vicemergency` stores the raw feed at `$XDG_CACHE_HOME/vicemergency/feed.html` (or `~/.cache/vicemergency/feed.html`). It writes the cache file only when the feed HTML parses with no errors.

When stderr is a terminal, a cache hit prints the cache age. Pass `--refresh` to fetch live data immediately, or `--cache-minutes 0` to bypass the cache.
