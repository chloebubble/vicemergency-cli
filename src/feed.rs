use std::cmp::Ordering;
use std::env;
use std::fmt;
use std::fs;
use std::io::{self, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime};

use flate2::read::GzDecoder;
use scraper::{ElementRef, Html, Node, Selector};
use url::Url;

pub const URL: &str = "https://emergency.vic.gov.au/public/textonly.html";
pub const FIELDS: [&str; 4] = ["Type", "Status", "Location", "Last Updated"];
pub const DETAIL_FIELDS: [&str; 2] = ["Updated Ms", "URL"];

#[derive(Debug)]
pub enum FeedError {
    Http(Box<ureq::Error>),
    Io(io::Error),
    Utf8(std::string::FromUtf8Error),
    Parse(&'static str),
}

impl fmt::Display for FeedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Http(err) => write!(f, "{err}"),
            Self::Io(err) => write!(f, "{err}"),
            Self::Utf8(err) => write!(f, "{err}"),
            Self::Parse(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for FeedError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Http(err) => Some(err),
            Self::Io(err) => Some(err),
            Self::Utf8(err) => Some(err),
            Self::Parse(_) => None,
        }
    }
}

impl From<ureq::Error> for FeedError {
    fn from(err: ureq::Error) -> Self {
        Self::Http(Box::new(err))
    }
}

impl From<io::Error> for FeedError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<std::string::FromUtf8Error> for FeedError {
    fn from(err: std::string::FromUtf8Error) -> Self {
        Self::Utf8(err)
    }
}

struct Selectors {
    table: Selector,
    thead_th: Selector,
    tbody_tr: Selector,
    td: Selector,
    last_updated: Selector,
    link: Selector,
    hidden: Selector,
}

fn selectors() -> &'static Selectors {
    static SELECTORS: OnceLock<Selectors> = OnceLock::new();
    SELECTORS.get_or_init(|| Selectors {
        table: Selector::parse("table").expect("valid selector"),
        thead_th: Selector::parse("thead th").expect("valid selector"),
        tbody_tr: Selector::parse("tbody tr").expect("valid selector"),
        td: Selector::parse("td").expect("valid selector"),
        last_updated: Selector::parse(".lastUpdated").expect("valid selector"),
        link: Selector::parse("a[href]").expect("valid selector"),
        hidden: Selector::parse(".hidden, [hidden], script, style").expect("valid selector"),
    })
}

pub fn decode_feed_bytes(data: Vec<u8>) -> Result<String, FeedError> {
    let bytes = if data.starts_with(&[0x1f, 0x8b]) {
        let mut decoder = GzDecoder::new(data.as_slice());
        let mut out = Vec::new();
        decoder.read_to_end(&mut out)?;
        out
    } else {
        data
    };
    Ok(String::from_utf8(bytes)?)
}

pub fn fetch() -> Result<String, FeedError> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .into();
    let data = agent.get(URL).call()?.body_mut().read_to_vec()?;
    decode_feed_bytes(data)
}

fn text_stripped(el: ElementRef<'_>) -> String {
    el.text().map(str::trim).filter(|s| !s.is_empty()).collect()
}

fn collect_visible_text<'a>(el: ElementRef<'a>, hidden: &Selector, parts: &mut Vec<&'a str>) {
    if hidden.matches(&el) {
        return;
    }
    for child in el.children() {
        match child.value() {
            Node::Text(text) => parts.push(text.as_ref()),
            Node::Element(_) => {
                if let Some(child_el) = ElementRef::wrap(child) {
                    collect_visible_text(child_el, hidden, parts);
                }
            }
            _ => {}
        }
    }
}

fn visible_cell_text(cell: ElementRef<'_>, hidden: &Selector) -> String {
    let mut parts = Vec::new();
    collect_visible_text(cell, hidden, &mut parts);
    parts
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortOrder {
    #[default]
    Feed,
    FeedReversed,
    NewestFirst,
    OldestFirst,
}

impl SortOrder {
    pub fn from_flags(sort_time: bool, reverse: bool) -> Self {
        match (sort_time, reverse) {
            (false, false) => Self::Feed,
            (false, true) => Self::FeedReversed,
            (true, false) => Self::NewestFirst,
            (true, true) => Self::OldestFirst,
        }
    }
}

pub fn parse(html: &str, details: bool) -> Result<Vec<Vec<String>>, FeedError> {
    parse_sorted(html, details, SortOrder::Feed)
}

pub fn parse_sorted(
    html: &str,
    details: bool,
    sort: SortOrder,
) -> Result<Vec<Vec<String>>, FeedError> {
    let sels = selectors();
    let doc = Html::parse_document(html);
    let tables: Vec<_> = doc.select(&sels.table).collect();
    if tables.is_empty() {
        return Err(FeedError::Parse("No feed table found"));
    }

    let base_url = Url::parse(URL).expect("valid feed URL");
    let mut entries: Vec<(Vec<String>, Option<i64>)> = Vec::new();

    for table in tables {
        let headers: Vec<String> = table.select(&sels.thead_th).map(text_stripped).collect();
        if headers.len() != FIELDS.len() || headers.iter().zip(FIELDS).any(|(a, b)| a != b) {
            return Err(FeedError::Parse("Unexpected feed headers"));
        }

        for tr in table.select(&sels.tbody_tr) {
            let cells: Vec<_> = tr.select(&sels.td).collect();
            if cells.len() != FIELDS.len() {
                return Err(FeedError::Parse("Unexpected feed row"));
            }

            let stamp = tr
                .select(&sels.last_updated)
                .next()
                .map(text_stripped)
                .unwrap_or_default();
            let updated_ms = stamp.parse::<i64>().ok();
            let link = tr
                .select(&sels.link)
                .next()
                .and_then(|a| a.attr("href"))
                .map(|href| {
                    base_url
                        .join(href)
                        .map(String::from)
                        .unwrap_or_else(|_| href.to_string())
                })
                .unwrap_or_default();

            let mut values: Vec<String> = cells
                .into_iter()
                .map(|cell| visible_cell_text(cell, &sels.hidden))
                .collect();
            if details {
                values.push(stamp);
                values.push(link);
            }
            entries.push((values, updated_ms));
        }
    }

    match sort {
        SortOrder::Feed => {}
        SortOrder::FeedReversed => entries.reverse(),
        SortOrder::NewestFirst => entries.sort_by(|(_, a), (_, b)| match (a, b) {
            (Some(a), Some(b)) => b.cmp(a),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        }),
        SortOrder::OldestFirst => entries.sort_by(|(_, a), (_, b)| match (a, b) {
            (Some(a), Some(b)) => a.cmp(b),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        }),
    }

    Ok(entries.into_iter().map(|(values, _)| values).collect())
}

pub fn default_cache_path() -> Option<PathBuf> {
    let root = match env::var_os("XDG_CACHE_HOME") {
        Some(val) if !val.is_empty() => PathBuf::from(val),
        _ => env::home_dir()?.join(".cache"),
    };
    Some(root.join("vicemergency").join("feed.html"))
}

fn write_cache_atomic(cache: &Path, html: &str) -> io::Result<()> {
    let parent = cache.parent().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "cache path has no parent directory",
        )
    })?;
    fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(html.as_bytes())?;
    temp.flush()?;
    temp.persist(cache).map_err(|err| err.error)?;
    Ok(())
}

#[derive(Debug, Clone, Copy)]
pub struct CacheOptions<'a> {
    pub cache_path: Option<&'a Path>,
    pub minutes: u64,
    pub refresh: bool,
    pub now: SystemTime,
    pub stderr_is_tty: bool,
}

pub fn load_feed_with<F, W>(
    details: bool,
    sort: SortOrder,
    opts: &CacheOptions<'_>,
    stderr: &mut W,
    fetch_fn: F,
) -> Result<Vec<Vec<String>>, FeedError>
where
    F: FnOnce() -> Result<String, FeedError>,
    W: Write,
{
    if opts.minutes == 0 {
        return parse_sorted(&fetch_fn()?, details, sort);
    }

    if !opts.refresh
        && let Some(cache) = opts.cache_path
        && let Ok(mut file) = fs::File::open(cache)
        && let Ok(meta) = file.metadata()
        && let Ok(modified) = meta.modified()
        && let Ok(age) = opts.now.duration_since(modified)
        && age < Duration::from_secs(opts.minutes.saturating_mul(60))
    {
        let mut cached = String::new();
        if file.read_to_string(&mut cached).is_ok()
            && let Ok(rows) = parse_sorted(&cached, details, sort)
        {
            if opts.stderr_is_tty {
                let _ = writeln!(
                    stderr,
                    "Cached feed · {}s old · --refresh for live data",
                    age.as_secs()
                );
            }
            return Ok(rows);
        }
    }

    let html = fetch_fn()?;
    let rows = parse_sorted(&html, details, sort)?;
    match opts.cache_path {
        Some(cache) => {
            if let Err(err) = write_cache_atomic(cache, &html) {
                let _ = writeln!(stderr, "Could not cache feed: {err}");
            }
        }
        None => {
            let _ = writeln!(
                stderr,
                "Could not cache feed: could not determine cache directory"
            );
        }
    }
    Ok(rows)
}

pub fn load_feed(
    details: bool,
    sort: SortOrder,
    minutes: u64,
    refresh: bool,
) -> Result<Vec<Vec<String>>, FeedError> {
    let cache = default_cache_path();
    let mut stderr = io::stderr();
    let opts = CacheOptions {
        cache_path: cache.as_deref(),
        minutes,
        refresh,
        now: SystemTime::now(),
        stderr_is_tty: stderr.is_terminal(),
    };
    load_feed_with(details, sort, &opts, &mut stderr, fetch)
}
