use regex::{Regex, RegexBuilder};

pub struct Area<'a> {
    name: &'a str,
    matcher: Matcher,
}

enum Matcher {
    Pattern(Regex),
    Fuzzy {
        phrase: String,
        width: usize,
        allow_typo: bool,
    },
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Match {
    None,
    Possible,
    Exact,
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
}

impl<'a> Area<'a> {
    pub fn new(name: &'a str, literal: bool, regex: bool) -> Result<Self, String> {
        if name.trim().is_empty() {
            return Err("--area cannot be empty".into());
        }
        let matcher = if literal || regex {
            let pattern = if literal {
                regex::escape(name)
            } else {
                name.to_owned()
            };
            Matcher::Pattern(
                RegexBuilder::new(&pattern)
                    .case_insensitive(true)
                    .build()
                    .map_err(|err| format!("invalid --area pattern: {err}"))?,
            )
        } else {
            let tokens: Vec<_> = words(name).collect();
            if tokens.is_empty() {
                return Err("--area must contain a letter or number for fuzzy matching".into());
            }
            Matcher::Fuzzy {
                phrase: tokens.join(" ").to_lowercase(),
                width: tokens.len(),
                allow_typo: name.chars().filter(|c| c.is_alphanumeric()).count() >= 5,
            }
        };
        Ok(Self { name, matcher })
    }

    fn match_field(&self, field: &str) -> Match {
        match &self.matcher {
            Matcher::Pattern(re) => {
                if re.is_match(field) {
                    Match::Exact
                } else {
                    Match::None
                }
            }
            Matcher::Fuzzy {
                phrase,
                width,
                allow_typo,
            } => {
                let field = field.to_lowercase();
                let tokens: Vec<_> = words(&field).collect();
                let mut best = Match::None;
                for window in tokens.windows(*width) {
                    let candidate = window.join(" ");
                    if candidate == *phrase {
                        return Match::Exact;
                    }
                    if *allow_typo
                        && best == Match::None
                        && strsim::osa_distance(phrase, &candidate) == 1
                    {
                        best = Match::Possible;
                    }
                }
                best
            }
        }
    }

    pub fn filter(&self, rows: &mut Vec<Vec<String>>) -> String {
        let mut approximate = 0;
        rows.retain(|row| {
            // Prefer an exact mention anywhere in Type, Status or Location.
            match row
                .iter()
                .take(3)
                .map(|field| self.match_field(field))
                .max()
            {
                Some(Match::Exact) => true,
                Some(Match::Possible) => {
                    approximate += 1;
                    true
                }
                _ => false,
            }
        });

        let name = self.name;
        match rows.len() {
            0 => format!("No matches for {name:?} in this feed."),
            n => {
                let noun = if n == 1 { "match" } else { "matches" };
                let mut alert = format!("ALERT: {n} {noun} for {name:?} in this feed.");
                if approximate > 0 {
                    alert.push_str(&format!(" Possible fuzzy matches: {approximate}."));
                }
                alert
            }
        }
    }
}
