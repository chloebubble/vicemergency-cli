use std::env;
use std::io::{self, Write};

use comfy_table::{Attribute, Cell, Color, ContentArrangement, Table};

const RICH_HEAVY_HEAD: &str = "││━─┡━╇┩│─┼├┤┳┴┏┓└┘";
const ANSI_DIM_CYAN: &str = "\x1b[2;36m";
const ANSI_ITALIC: &str = "\x1b[3m";
const ANSI_RESET: &str = "\x1b[0m";

fn color_enabled() -> bool {
    env::var_os("NO_COLOR").is_none_or(|v| v.is_empty())
}

fn is_border_line(line: &str) -> bool {
    !line.is_empty()
        && line.chars().all(|c| {
            matches!(
                c,
                '┏' | '━'
                    | '┳'
                    | '┓'
                    | '┡'
                    | '╇'
                    | '┩'
                    | '├'
                    | '─'
                    | '┼'
                    | '┤'
                    | '└'
                    | '┴'
                    | '┘'
            )
        })
}

fn style_content_line(line: &str, bar_cols: &[usize], bar_char: char) -> String {
    let mut out = String::with_capacity(line.len() + bar_cols.len() * 12);
    let mut chars = line.chars().peekable();
    let mut col = 0usize;
    let mut bar_idx = 0usize;

    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            out.push(ch);
            if chars.peek() == Some(&'[') {
                out.push(chars.next().unwrap());
                for esc in chars.by_ref() {
                    out.push(esc);
                    if ('@'..='~').contains(&esc) {
                        break;
                    }
                }
            }
            continue;
        }

        if bar_idx < bar_cols.len() && col == bar_cols[bar_idx] && ch == '│' {
            out.push_str(ANSI_DIM_CYAN);
            out.push(bar_char);
            out.push_str(ANSI_RESET);
            bar_idx += 1;
        } else {
            out.push(ch);
        }
        col += 1;
    }

    out
}

pub fn format_table(
    fields: &[&str],
    rows: &[Vec<String>],
    width: Option<u16>,
    styled: bool,
) -> String {
    let mut table = Table::new();
    table
        .load_preset(RICH_HEAVY_HEAD)
        .set_content_arrangement(ContentArrangement::Dynamic);
    if let Some(w) = width {
        table.set_width(w);
    }
    if styled {
        table.enforce_styling();
    }

    let header_cells: Vec<Cell> = fields
        .iter()
        .map(|&field| {
            let cell = Cell::new(field);
            if styled {
                cell.fg(Color::DarkCyan).add_attribute(Attribute::Bold)
            } else {
                cell
            }
        })
        .collect();
    table.set_header(header_cells);

    for row in rows {
        let mut cells = Vec::with_capacity(row.len());
        if let Some(first) = row.first() {
            let mut cell = Cell::new(first);
            if styled {
                cell = cell.add_attribute(Attribute::Bold);
                if first.starts_with("Emergency Warning") {
                    cell = cell.fg(Color::DarkRed);
                } else if first.starts_with("Watch and Act") {
                    cell = cell.fg(Color::DarkYellow);
                }
            }
            cells.push(cell);
        }
        for value in row.iter().skip(1) {
            cells.push(Cell::new(value));
        }
        table.add_row(cells);
    }

    let raw_lines: Vec<String> = table.lines().collect();
    let table_width = raw_lines.first().map_or(0, |line| line.chars().count());
    let bar_cols: Vec<usize> = raw_lines
        .first()
        .map(|line| {
            line.chars()
                .enumerate()
                .filter_map(|(i, c)| matches!(c, '┏' | '┳' | '┓').then_some(i))
                .collect()
        })
        .unwrap_or_default();

    let title = format!("VicEmergency • Incidents & Warnings ({})", rows.len());
    let title_width = title.chars().count();
    let left_pad = table_width.saturating_sub(title_width) / 2;
    let right_pad = table_width.saturating_sub(title_width + left_pad);
    let centered_title = format!("{}{}{}", " ".repeat(left_pad), title, " ".repeat(right_pad));

    let mut out = String::new();
    if styled {
        out.push_str(ANSI_ITALIC);
        out.push_str(&centered_title);
        out.push_str(ANSI_RESET);
    } else {
        out.push_str(centered_title.trim_end());
    }
    out.push('\n');

    let mut in_header = true;
    for (idx, line) in raw_lines.iter().enumerate() {
        if idx > 0 && is_border_line(line) {
            in_header = false;
        }
        if is_border_line(line) {
            if styled {
                out.push_str(ANSI_DIM_CYAN);
                out.push_str(line);
                out.push_str(ANSI_RESET);
            } else {
                out.push_str(line);
            }
        } else if styled {
            let bar_char = if in_header { '┃' } else { '│' };
            out.push_str(&style_content_line(line, &bar_cols, bar_char));
        } else {
            let replaced = if in_header {
                style_plain_header_bars(line, &bar_cols)
            } else {
                line.clone()
            };
            out.push_str(&replaced);
        }
        out.push('\n');
    }

    out
}

fn style_plain_header_bars(line: &str, bar_cols: &[usize]) -> String {
    let mut out = String::with_capacity(line.len());
    let mut bar_idx = 0usize;
    for (col, ch) in line.chars().enumerate() {
        if bar_idx < bar_cols.len() && col == bar_cols[bar_idx] && ch == '│' {
            out.push('┃');
            bar_idx += 1;
        } else {
            out.push(ch);
        }
    }
    out
}

pub fn display(fields: &[&str], rows: &[Vec<String>]) -> io::Result<()> {
    let rendered = format_table(fields, rows, None, color_enabled());
    let mut stdout = io::stdout().lock();
    stdout.write_all(rendered.as_bytes())?;
    stdout.flush()
}
