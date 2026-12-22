use indexmap::IndexMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Txt,
    Markdown,
    Html,
    Rst,
    Latex,
    Org,
    Grid,
    Csv,
    Tsv,
    Json,
    Jsonl,
    Yaml,
    Xml,
}

impl Format {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "txt" => Some(Self::Txt),
            "markdown" | "md" => Some(Self::Markdown),
            "html" => Some(Self::Html),
            "rst" => Some(Self::Rst),
            "latex" | "tex" => Some(Self::Latex),
            "org" => Some(Self::Org),
            "grid" => Some(Self::Grid),
            "csv" => Some(Self::Csv),
            "tsv" => Some(Self::Tsv),
            "json" => Some(Self::Json),
            "jsonl" | "ndjson" => Some(Self::Jsonl),
            "yaml" | "yml" => Some(Self::Yaml),
            "xml" => Some(Self::Xml),
            _ => None,
        }
    }
}

pub fn render(fmt: Format, fields: &[&str], rows: &[Vec<String>]) -> String {
    match fmt {
        Format::Txt => render_plain(fields, rows),
        Format::Markdown => render_markdown(fields, rows),
        Format::Html => render_html(fields, rows),
        Format::Rst => render_rst(fields, rows),
        Format::Latex => render_latex(fields, rows),
        Format::Org => render_org(fields, rows),
        Format::Grid => render_grid(fields, rows),
        Format::Csv => render_delimited(b',', fields, rows),
        Format::Tsv => render_delimited(b'\t', fields, rows),
        Format::Json => render_json(fields, rows),
        Format::Jsonl => render_jsonl(fields, rows),
        Format::Yaml => render_yaml(fields, rows),
        Format::Xml => render_xml(fields, rows),
    }
}

fn col_widths(fields: &[&str], rows: &[Vec<String>]) -> Vec<usize> {
    const MIN_PADDING: usize = 2;
    let mut widths: Vec<usize> = fields
        .iter()
        .map(|h| h.chars().count() + MIN_PADDING)
        .collect();
    for row in rows {
        for (width, cell) in widths.iter_mut().zip(row.iter()) {
            *width = (*width).max(cell.chars().count());
        }
    }
    widths
}

fn pad_left(text: &str, width: usize) -> String {
    let len = text.chars().count();
    let mut out = String::with_capacity(text.len() + width.saturating_sub(len));
    out.push_str(text);
    for _ in 0..width.saturating_sub(len) {
        out.push(' ');
    }
    out
}

fn pad_cells(cells: &[impl AsRef<str>], widths: &[usize]) -> Vec<String> {
    cells
        .iter()
        .zip(widths.iter())
        .map(|(cell, &width)| pad_left(cell.as_ref(), width))
        .collect()
}

fn render_plain(fields: &[&str], rows: &[Vec<String>]) -> String {
    let widths = col_widths(fields, rows);
    let mut lines = Vec::with_capacity(rows.len() + 1);
    lines.push(pad_cells(fields, &widths).join("  ").trim_end().to_string());
    for row in rows {
        lines.push(pad_cells(row, &widths).join("  ").trim_end().to_string());
    }
    lines.join("\n") + "\n"
}

fn render_pipe_row(cells: &[String]) -> String {
    let mut out = String::from("|");
    for cell in cells {
        out.push(' ');
        out.push_str(cell);
        out.push_str(" |");
    }
    out
}

fn render_rule(
    begin: &str,
    fill: char,
    sep: &str,
    end: &str,
    widths: &[usize],
    pad: usize,
) -> String {
    let mut out = String::from(begin);
    for (i, &w) in widths.iter().enumerate() {
        if i > 0 {
            out.push_str(sep);
        }
        for _ in 0..(w + 2 * pad) {
            out.push(fill);
        }
    }
    out.push_str(end);
    out
}

fn render_markdown(fields: &[&str], rows: &[Vec<String>]) -> String {
    let escaped_rows: Vec<Vec<String>> = rows
        .iter()
        .map(|row| {
            row.iter()
                .map(|v| v.replace('\\', "\\\\").replace('|', "\\|"))
                .collect()
        })
        .collect();
    let widths = col_widths(fields, &escaped_rows);
    let mut lines = Vec::with_capacity(escaped_rows.len() + 2);
    lines.push(render_pipe_row(&pad_cells(fields, &widths)));
    lines.push(render_rule("|", '-', "|", "|", &widths, 1));
    for row in &escaped_rows {
        lines.push(render_pipe_row(&pad_cells(row, &widths)));
    }
    lines.join("\n") + "\n"
}

fn render_org(fields: &[&str], rows: &[Vec<String>]) -> String {
    let widths = col_widths(fields, rows);
    let mut lines = Vec::with_capacity(rows.len() + 2);
    lines.push(render_pipe_row(&pad_cells(fields, &widths)));
    lines.push(render_rule("|", '-', "+", "|", &widths, 1));
    for row in rows {
        lines.push(render_pipe_row(&pad_cells(row, &widths)));
    }
    lines.join("\n") + "\n"
}

fn render_grid(fields: &[&str], rows: &[Vec<String>]) -> String {
    let widths = col_widths(fields, rows);
    let dash = render_rule("+", '-', "+", "+", &widths, 1);
    let eq = render_rule("+", '=', "+", "+", &widths, 1);
    let mut lines = Vec::with_capacity(rows.len() * 2 + 4);
    lines.push(dash.clone());
    lines.push(render_pipe_row(&pad_cells(fields, &widths)));
    lines.push(eq);
    for (idx, row) in rows.iter().enumerate() {
        lines.push(render_pipe_row(&pad_cells(row, &widths)));
        if idx + 1 < rows.len() {
            lines.push(dash.clone());
        }
    }
    lines.push(dash);
    lines.join("\n") + "\n"
}

fn render_rst(fields: &[&str], rows: &[Vec<String>]) -> String {
    let rst_headers: Vec<&str> = fields
        .iter()
        .enumerate()
        .map(|(i, &h)| {
            if i == 0 && h.trim().is_empty() {
                ".."
            } else {
                h
            }
        })
        .collect();
    let rst_rows: Vec<Vec<String>> = rows
        .iter()
        .map(|row| {
            let mut copy = row.clone();
            if let Some(first) = copy.first_mut()
                && first.trim().is_empty()
            {
                *first = "..".to_string();
            }
            copy
        })
        .collect();

    let widths = col_widths(&rst_headers, &rst_rows);
    let rule = render_rule("", '=', "  ", "", &widths, 0);
    let mut lines = Vec::with_capacity(rst_rows.len() + 4);
    lines.push(rule.clone());
    lines.push(
        pad_cells(&rst_headers, &widths)
            .join("  ")
            .trim_end()
            .to_string(),
    );
    lines.push(rule.clone());
    for row in &rst_rows {
        lines.push(pad_cells(row, &widths).join("  ").trim_end().to_string());
    }
    lines.push(rule);
    lines.join("\n") + "\n"
}

fn html_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#x27;"),
            _ => out.push(ch),
        }
    }
    out
}

fn render_html(fields: &[&str], rows: &[Vec<String>]) -> String {
    let widths = col_widths(fields, rows);
    let mut lines = Vec::with_capacity(rows.len() + 7);
    lines.push("<table>".to_string());
    lines.push("<thead>".to_string());
    let header_cells: String = pad_cells(fields, &widths)
        .into_iter()
        .map(|cell| format!("<th>{}</th>", html_escape(&cell)))
        .collect();
    lines.push(format!("<tr>{header_cells}</tr>"));
    lines.push("</thead>".to_string());
    lines.push("<tbody>".to_string());
    for row in rows {
        let data_cells: String = pad_cells(row, &widths)
            .into_iter()
            .map(|cell| format!("<td>{}</td>", html_escape(&cell)))
            .collect();
        lines.push(format!("<tr>{data_cells}</tr>"));
    }
    lines.push("</tbody>".to_string());
    lines.push("</table>".to_string());
    lines.join("\n") + "\n"
}

fn latex_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str(r"\&"),
            '%' => out.push_str(r"\%"),
            '$' => out.push_str(r"\$"),
            '#' => out.push_str(r"\#"),
            '_' => out.push_str(r"\_"),
            '^' => out.push_str(r"\^{}"),
            '{' => out.push_str(r"\{"),
            '}' => out.push_str(r"\}"),
            '~' => out.push_str(r"\textasciitilde{}"),
            '\\' => out.push_str(r"\textbackslash{}"),
            '<' => out.push_str(r"\ensuremath{<}"),
            '>' => out.push_str(r"\ensuremath{>}"),
            _ => out.push(ch),
        }
    }
    out
}

fn render_latex_row(cells: &[String]) -> String {
    let escaped: Vec<String> = cells
        .iter()
        .map(|cell| format!(" {} ", latex_escape(cell)))
        .collect();
    format!("{}\\\\", escaped.join("&"))
}

fn render_latex(fields: &[&str], rows: &[Vec<String>]) -> String {
    let widths = col_widths(fields, rows);
    let align = if rows.is_empty() {
        String::new()
    } else {
        "l".repeat(fields.len())
    };
    let mut lines = Vec::with_capacity(rows.len() + 6);
    lines.push(format!("\\begin{{tabular}}{{{align}}}"));
    lines.push("\\hline".to_string());
    lines.push(render_latex_row(&pad_cells(fields, &widths)));
    lines.push("\\hline".to_string());
    for row in rows {
        lines.push(render_latex_row(&pad_cells(row, &widths)));
    }
    lines.push("\\hline".to_string());
    lines.push("\\end{tabular}".to_string());
    lines.join("\n") + "\n"
}

fn render_delimited(delimiter: u8, fields: &[&str], rows: &[Vec<String>]) -> String {
    let mut writer = csv::WriterBuilder::new()
        .delimiter(delimiter)
        .terminator(csv::Terminator::CRLF)
        .from_writer(Vec::new());
    writer.write_record(fields).expect("in-memory csv write");
    for row in rows {
        writer.write_record(row).expect("in-memory csv write");
    }
    let bytes = writer.into_inner().expect("in-memory csv flush");
    String::from_utf8(bytes).expect("utf-8 csv output")
}

fn field_keys(fields: &[&str]) -> Vec<String> {
    fields
        .iter()
        .map(|name| name.to_ascii_lowercase().replace(' ', "_"))
        .collect()
}

fn render_json(fields: &[&str], rows: &[Vec<String>]) -> String {
    let keys = field_keys(fields);
    let records: Vec<IndexMap<&str, &str>> = rows
        .iter()
        .map(|row| {
            keys.iter()
                .zip(row.iter())
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect()
        })
        .collect();
    let mut out = serde_json::to_string_pretty(&records).expect("json serialize");
    out.push('\n');
    out
}

fn render_jsonl(fields: &[&str], rows: &[Vec<String>]) -> String {
    let keys = field_keys(fields);
    let mut out = String::new();
    for row in rows {
        out.push('{');
        for (i, (k, v)) in keys.iter().zip(row.iter()).enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            out.push_str(&serde_json::to_string(k).expect("json string"));
            out.push_str(": ");
            out.push_str(&serde_json::to_string(v).expect("json string"));
        }
        out.push_str("}\n");
    }
    out
}

fn looks_like_yaml_special(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "null"
            | "~"
            | "true"
            | "false"
            | "yes"
            | "no"
            | "on"
            | "off"
            | "y"
            | "n"
            | ".nan"
            | ".inf"
            | "+.inf"
            | "-.inf"
            | "---"
            | "..."
    ) {
        return true;
    }

    // YAML 1.1 numbers (int, float, hex, octal, binary, underscored, sexagesimal) and dates.
    let body = s.strip_prefix(['+', '-']).unwrap_or(s);
    if !body.is_empty() {
        let cleaned: String = body.chars().filter(|&c| c != '_').collect();
        if !cleaned.is_empty()
            && (cleaned.chars().all(|c| c.is_ascii_digit())
                || cleaned.parse::<f64>().is_ok()
                || cleaned.starts_with("0x")
                || cleaned.starts_with("0X")
                || cleaned.starts_with("0o")
                || cleaned.starts_with("0O")
                || cleaned.starts_with("0b")
                || cleaned.starts_with("0B"))
        {
            return true;
        }
        // Sexagesimal like 12:30 or 1:23:45.6
        if body.contains(':')
            && body.split(':').all(|part| {
                !part.is_empty() && part.chars().all(|c| c.is_ascii_digit() || c == '.')
            })
        {
            return true;
        }
    }

    // ISO-8601 date prefix YYYY-MM-DD...
    let bytes = s.as_bytes();
    bytes.len() >= 10
        && bytes[0..4].iter().all(u8::is_ascii_digit)
        && bytes[4] == b'-'
        && bytes[5..7].iter().all(u8::is_ascii_digit)
        && bytes[7] == b'-'
        && bytes[8..10].iter().all(u8::is_ascii_digit)
}

fn needs_yaml_double_quote(s: &str) -> bool {
    s.chars().any(|c| {
        c < ' '
            || c == '\x7f'
            || ('\u{80}'..='\u{9f}').contains(&c)
            || c == '\u{2028}'
            || c == '\u{2029}'
    })
}

fn needs_yaml_quote(s: &str) -> bool {
    if s.is_empty() || s.trim() != s {
        return true;
    }
    if matches!(
        s.chars().next(),
        Some(
            '-' | '?'
                | ':'
                | ','
                | '['
                | ']'
                | '{'
                | '}'
                | '#'
                | '&'
                | '*'
                | '!'
                | '|'
                | '>'
                | '\''
                | '"'
                | '%'
                | '@'
                | '`'
        )
    ) {
        return true;
    }
    if s.contains(": ") || s.contains(" #") || s.ends_with(':') {
        return true;
    }
    looks_like_yaml_special(s)
}

fn format_yaml_scalar(s: &str) -> String {
    if needs_yaml_double_quote(s) {
        let mut out = String::with_capacity(s.len() + 2);
        out.push('"');
        for ch in s.chars() {
            match ch {
                '\\' => out.push_str("\\\\"),
                '"' => out.push_str("\\\""),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                '\0' => out.push_str("\\0"),
                c if (c as u32) < 0x20 || c == '\x7f' || ('\u{80}'..='\u{9f}').contains(&c) => {
                    out.push_str(&format!("\\x{:02x}", c as u32));
                }
                '\u{2028}' => out.push_str("\\u2028"),
                '\u{2029}' => out.push_str("\\u2029"),
                c => out.push(c),
            }
        }
        out.push('"');
        out
    } else if needs_yaml_quote(s) {
        format!("'{}'", s.replace('\'', "''"))
    } else {
        s.to_string()
    }
}

fn render_yaml(fields: &[&str], rows: &[Vec<String>]) -> String {
    if rows.is_empty() {
        return "[]\n".to_string();
    }
    let keys = field_keys(fields);
    let mut out = String::new();
    for row in rows {
        for (idx, (key, value)) in keys.iter().zip(row.iter()).enumerate() {
            let prefix = if idx == 0 { "- " } else { "  " };
            out.push_str(prefix);
            out.push_str(key);
            out.push_str(": ");
            out.push_str(&format_yaml_scalar(value));
            out.push('\n');
        }
    }
    out
}

fn xml_escape_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

fn render_xml(fields: &[&str], rows: &[Vec<String>]) -> String {
    if rows.is_empty() {
        return "<vicemergency />\n".to_string();
    }
    let keys = field_keys(fields);
    let mut out = String::from("<vicemergency>\n");
    for row in rows {
        out.push_str("  <event>\n");
        for (key, value) in keys.iter().zip(row.iter()) {
            if value.is_empty() {
                out.push_str(&format!("    <{key} />\n"));
            } else {
                out.push_str(&format!("    <{key}>{}</{key}>\n", xml_escape_text(value)));
            }
        }
        out.push_str("  </event>\n");
    }
    out.push_str("</vicemergency>\n");
    out
}
