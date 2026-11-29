// Copyright 2020 Sebastian Wiesner <sebastian@swsnr.de>
// Fused for mdbat.

// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Engine selection and the two halves of mdbat.

use std::fmt;
use std::fmt::Write as _;
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

use anyhow::Context;
use pulldown_cmark::{Options, Parser};
use pulldown_cmark_mdcat::resources::ResourceUrlHandler;
use pulldown_cmark_mdcat::{Environment, Settings};

/// Which engine renders an input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    /// The mdcat engine: render markdown for terminals.
    Markdown,
    /// The bat engine: syntax-highlighted pretty printing.
    Bat,
}

/// File extensions that mark a file as markdown.
pub static MARKDOWN_EXTENSIONS: [&str; 6] = ["md", "markdown", "mdown", "mkdn", "mkd", "mdx"];

/// Whether `filename` looks like a markdown file.
pub fn is_markdown_file(filename: &str) -> bool {
    Path::new(filename)
        .extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| MARKDOWN_EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// Decide which engine to use for `filename`.
///
/// `force_markdown` and `force_bat` reflect explicit `--markdown` and
/// `--no-markdown`/`--language` arguments and win over any detection.
/// Standard input (`-`) defaults to the markdown engine, matching mdcat;
/// other files default to markdown if their extension says so, and to the
/// bat engine for everything else.
pub fn engine_for(filename: &str, force_markdown: bool, force_bat: bool) -> Engine {
    if force_markdown {
        Engine::Markdown
    } else if force_bat {
        Engine::Bat
    } else if filename == "-" || is_markdown_file(filename) {
        Engine::Markdown
    } else {
        Engine::Bat
    }
}

/// Adapter from [`fmt::Write`] to [`std::io::Write`].
///
/// bat's [`bat::PrettyPrinter::print_with_writer`] requires a [`fmt::Write`],
/// while mdcat's [`mdcat::output::Output`] hands out an [`std::io::Write`].  The
/// underlying I/O error is stored in `error`, so callers can tell a broken
/// pipe from a genuine formatting failure.
pub(crate) struct IoWriter<'a> {
    inner: &'a mut dyn Write,
    error: &'a mut Option<std::io::Error>,
}

impl fmt::Write for IoWriter<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        match self.inner.write_all(s.as_bytes()) {
            Ok(()) => Ok(()),
            Err(error) => {
                *self.error = Some(error);
                Err(fmt::Error)
            }
        }
    }
}

/// Options for the bat engine.
#[derive(Debug, Clone, Default)]
pub struct BatOptions<'a> {
    /// Syntax language to use, or `None` to auto-detect.
    pub language: Option<&'a str>,
    /// Highlighting theme, or `None` for the default theme.
    pub theme: Option<&'a str>,
    /// Show line numbers.
    pub line_numbers: bool,
    /// Show a header with the file name.
    pub header: bool,
    /// Paint a grid around the code area.
    pub grid: bool,
    /// Paint a horizontal rule between inputs.
    pub rule: bool,
    /// Emit ANSI colours.
    pub colored: bool,
    /// Wrap long lines at the terminal width.
    pub wrap: bool,
    /// Terminal width to use, or `None` to auto-detect.
    pub term_width: Option<usize>,
}

/// Print `filenames` with the bat engine to `writer`.
/// Read `filename` (or standard input for `-`) and convert it to a string
/// for display purposes.
///
/// Invalid UTF-8 becomes U+FFFD replacement characters instead of failing
/// the whole render, like bat degrades unreadable bytes gracefully; the
/// rendered text still shows what the file contains.  Returns the base
/// directory to resolve relative resources against (the file's directory,
/// or the current directory for standard input).
fn read_input_lossy(filename: &str) -> anyhow::Result<(std::path::PathBuf, String)> {
    let cwd = std::env::current_dir()?;
    let mut bytes = Vec::new();
    if filename == "-" {
        std::io::stdin().lock().read_to_end(&mut bytes)?;
    } else {
        File::open(filename)?.read_to_end(&mut bytes)?;
    }
    let base_dir = if filename == "-" {
        cwd
    } else {
        cwd.join(filename)
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or(cwd)
    };
    Ok((base_dir, String::from_utf8_lossy(&bytes).into_owned()))
}

///
/// Render markdown for `filename` into an in-memory buffer.
///
/// This is the mdcat engine, just buffered instead of streamed, so that mdbat
/// can decorate the rendered output (line numbers need the total line count
/// upfront, like bat numbers its output).
pub fn render_markdown_to_buffer(
    filename: &str,
    settings: &Settings,
    resource_handler: &dyn ResourceUrlHandler,
) -> anyhow::Result<Vec<u8>> {
    let (base_dir, input) = read_input_lossy(filename)?;
    let parser = Parser::new_ext(
        &input,
        Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TABLES,
    );
    let env = Environment::for_local_directory(&base_dir)?;
    let mut sink = Vec::new();
    pulldown_cmark_mdcat::push_tty(settings, &env, resource_handler, &mut sink, parser)
        .context("Failed to render markdown")?;
    Ok(sink)
}

/// bat-style decorations for the markdown engine.
#[derive(Debug, Clone)]
pub struct MarkdownDecorations<'a> {
    /// Show a `File: <name>` header with this display name, if any.
    pub header: Option<&'a str>,
    /// Prefix every rendered line with its line number.
    pub line_numbers: bool,
    /// Draw bat's grid: a `│` gutter border and `┬`/`┼`/`┴` header rules.
    /// Needs `line_numbers`.
    pub grid: bool,
    /// Style decorations with ANSI escape sequences.
    pub colored: bool,
    /// Width for the grid rules.
    pub term_width: usize,
    /// The pixel size of one terminal cell, `(width, height)`, when the
    /// terminal reports it.  Inline images span as many terminal rows as
    /// their pixel height needs in cells of this size, so mdbat reserves
    /// those rows; `None` when unknown (a pipe, for instance).
    pub cell: Option<(u32, u32)>,
}

/// Width of the line-number panel, matching bat's fixed gutter.
/// Panels widen when the rendered line count needs more digits.
const LINE_NUMBER_PANEL_WIDTH: usize = 4;

/// 1-based column where bat's grid border sits for a given panel width:
/// the number panel plus the space after it (bat's panel width counts
/// each decoration plus its trailing space, so the border lands one
/// column further right).
fn grid_bar_column(panel_width: usize) -> usize {
    panel_width + 2
}

/// How many columns the number gutter takes in a rendered line: the panel
/// digits plus the space after them, and the grid border plus its space
/// when the grid is on.
fn number_gutter_width(panel_width: usize, grid: bool) -> usize {
    if grid {
        panel_width + 3
    } else {
        panel_width + 1
    }
}

/// How many columns the markdown gutter adds in front of every rendered
/// line: the number panel, plus the spaces and `│` of the grid when on.
///
/// This is the minimum estimate for callers that must size a render
/// before the line count is known; [`write_decorated_markdown`] widens
/// the panel for documents with more than 9,999 rendered lines, which
/// only ever makes the real gutter wider.
///
/// `None` means no gutter (no line numbers), so the render can use the
/// full terminal width.
pub fn markdown_gutter_width(line_numbers: bool, grid: bool) -> Option<usize> {
    if !line_numbers {
        return None;
    }
    Some(number_gutter_width(LINE_NUMBER_PANEL_WIDTH, grid))
}

/// Write a horizontal grid rule with a junction character, bat-style.
fn write_grid_rule(
    out: &mut dyn Write,
    dim: &str,
    reset: &str,
    junction: char,
    term_width: usize,
    bar_column: usize,
) -> std::io::Result<()> {
    let width = term_width.max(1);
    let mut line = String::with_capacity(width);
    if width >= bar_column {
        line.push_str(&"─".repeat(bar_column - 1));
        line.push(junction);
        line.push_str(&"─".repeat(width - bar_column));
    } else {
        line.push_str(&"─".repeat(width));
    }
    out.write_all(dim.as_bytes())?;
    out.write_all(line.as_bytes())?;
    out.write_all(reset.as_bytes())?;
    out.write_all(b"\n")
}

/// Kitty's `C=1` control-data key: place the image at the cursor, but do
/// not move the cursor afterwards.  mdbat adds this to block-level images
/// so that it can reserve the rows the image occupies itself.
const KITTY_NO_CURSOR_MOVEMENT: &str = "C=1";

/// A kitty graphics sequence (APC, `ESC _ G ... ESC \`) in a rendered line:
/// the control-data header and the base64 payload of its first chunk, plus
/// where the whole sequence sits in the line.
struct ApcSequence<'a> {
    header: &'a str,
    payload: &'a str,
    /// Byte range of the sequence within the line.
    range: std::ops::Range<usize>,
}

/// Find all kitty graphics sequences in a line, like the wrapping code
/// sees them: complete sequences only, payloads verbatim.
fn apc_sequences(line: &str) -> Vec<ApcSequence<'_>> {
    let mut sequences = Vec::new();
    let mut offset = 0;
    while let Some(found) = line[offset..].find("\u{1b}_G") {
        let start = offset + found;
        let body_start = start + 3;
        let Some(terminator) = line[body_start..].find("\u{1b}\\") else {
            // Unterminated: the wrapping code would carry the rest of the
            // line verbatim, so there is no image to reason about here.
            break;
        };
        let end = body_start + terminator + 2;
        let sequence = &line[start..end];
        let (header, payload) = match sequence.find(';') {
            Some(separator) => (
                &sequence[3..separator],
                &sequence[separator + 1..sequence.len() - 2],
            ),
            None => (&sequence[3..sequence.len() - 2], ""),
        };
        sequences.push(ApcSequence {
            header,
            payload,
            range: start..end,
        });
        offset = end;
    }
    sequences
}

/// The pixel size of a kitty image, from its control data and payload.
///
/// Raw pixel data carries the size in `s`/`v`; a PNG (`f=100`) carries it
/// in its IHDR, which mdcat forwards verbatim.
fn apc_image_pixel_size(header: &str, payload: &str) -> Option<(u32, u32)> {
    let mut width = 0;
    let mut height = 0;
    let mut format = 0;
    for key_value in header.split(',') {
        let Some((key, value)) = key_value.split_once('=') else {
            continue;
        };
        match key {
            "s" => width = value.parse().unwrap_or(0),
            "v" => height = value.parse().unwrap_or(0),
            "f" => format = value.parse().unwrap_or(0),
            _ => {}
        }
    }
    if width > 0 && height > 0 {
        return Some((width, height));
    }
    if format == 100 {
        return png_ihdr_size(payload);
    }
    None
}

/// Read the width and height from a PNG's IHDR chunk.
fn png_ihdr_size(base64_payload: &str) -> Option<(u32, u32)> {
    use base64::engine::general_purpose::STANDARD;
    use base64::Engine;
    // The signature takes 8 bytes, the chunk length and type 8 more, then
    // the width and height.
    let head = STANDARD.decode(base64_payload.as_bytes().get(..32)?).ok()?;
    let head = head.get(..24)?;
    if &head[..8] != b"\x89PNG\r\n\x1a\n" || &head[12..16] != b"IHDR" {
        return None;
    }
    Some((
        u32::from_be_bytes(head[16..20].try_into().ok()?),
        u32::from_be_bytes(head[20..24].try_into().ok()?),
    ))
}

/// How many terminal rows an image of `pixel_height` pixels occupies in
/// cells of `cell_height` pixels: kitty draws images over whole cells.
fn image_rows_in_cells(pixel_height: u32, cell_height: u32) -> usize {
    if cell_height == 0 {
        return 1;
    }
    let rows = pixel_height.div_ceil(cell_height);
    usize::try_from(rows).unwrap_or(1).max(1)
}

/// Whether a line is nothing but escape sequences, i.e. an image that
/// mdcat put on a line of its own.  Whitespace still counts as empty, to
/// tolerate margins around the image.
fn is_escapes_only(line: &str) -> bool {
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            // Consume one escape sequence, like the wrapping code does.
            match chars.peek() {
                Some('[') => {
                    chars.next();
                    for c in chars.by_ref() {
                        if ('\u{40}'..='\u{7e}').contains(&c) {
                            break;
                        }
                    }
                }
                Some(']' | 'P' | 'X' | '^' | '_') => {
                    chars.next();
                    while let Some(&next) = chars.peek() {
                        if next == '\u{7}' {
                            chars.next();
                            break;
                        }
                        if next == '\u{1b}' {
                            chars.next();
                            if chars.peek() == Some(&'\\') {
                                chars.next();
                            }
                            break;
                        }
                        chars.next();
                    }
                }
                _ => {
                    chars.next();
                }
            }
        } else if !c.is_whitespace() {
            return false;
        }
    }
    true
}

/// A rendered line, prepared for decoration: the (possibly rewritten)
/// text and the number of terminal rows its block-level image occupies.
struct PreparedLine {
    text: String,
    is_continuation: bool,
    image_rows: usize,
}

/// Prepare rendered lines for the numbered grid: block-level images get
/// kitty's `C=1` (no cursor movement) so that mdbat can reserve the rows
/// the image occupies, and the rows are counted for the gutter.
fn prepare_lines(raw_lines: &[(&str, bool)], cell: Option<(u32, u32)>) -> Vec<PreparedLine> {
    raw_lines
        .iter()
        .map(|(line, is_continuation)| {
            let mut text = line.to_string();
            let mut image_rows = 1;
            if let Some((_, cell_height)) = cell {
                if is_escapes_only(line) {
                    // Rewrite from the last sequence back, so that earlier
                    // byte ranges stay valid while inserting.
                    for sequence in apc_sequences(line).into_iter().rev() {
                        // Only the first chunk of an image carries the
                        // action key and the image data.
                        if !sequence.header.contains("a=") {
                            continue;
                        }
                        let Some((_, pixel_height)) =
                            apc_image_pixel_size(sequence.header, sequence.payload)
                        else {
                            continue;
                        };
                        let rows = image_rows_in_cells(pixel_height, cell_height);
                        image_rows = image_rows.max(rows);
                        if rows > 1 {
                            // Insert C=1 into the control data header,
                            // before its terminating semicolon.
                            let header_start = sequence.range.start + 3;
                            let Some(semicolon) =
                                line[header_start..].find(';').map(|i| header_start + i)
                            else {
                                continue;
                            };
                            text.insert_str(semicolon, &format!(",{KITTY_NO_CURSOR_MOVEMENT}"));
                        }
                    }
                }
            }
            PreparedLine {
                text,
                is_continuation: *is_continuation,
                image_rows,
            }
        })
        .collect()
}

/// Write the gutter in front of one rendered line: the line number for
/// regular lines, blanks for wrapped continuations, and the grid border.
fn write_gutter(
    numbered: &mut String,
    dim: &str,
    reset: &str,
    line_no: &mut usize,
    is_continuation: bool,
    grid: bool,
    panel_width: usize,
) {
    numbered.push_str(dim);
    if is_continuation {
        // bat keeps wrapped lines unnumbered, with just the grid border.
        numbered.push_str(" ".repeat(panel_width).as_str());
    } else {
        *line_no += 1;
        let _ = write!(numbered, "{:>width$}", line_no, width = panel_width);
    }
    numbered.push_str(reset);
    // One space after the panel, then the border, then one space before
    // the content, so the border sits in `GRID_BAR_COLUMN`.
    numbered.push(' ');
    if grid {
        numbered.push_str(dim);
        numbered.push('\u{2502}');
        numbered.push_str(reset);
        numbered.push(' ');
    }
}

/// Split `line` into chunks whose visible width never exceeds `limit`,
/// breaking at character boundaries like bat's character wrapping.
///
/// ANSI escape sequences count as zero width and are never split; the SGR
/// (colour) state active at a break is re-applied on the continuation chunk,
/// and every chunk but the last is closed with a reset so styles cannot
/// bleed across the frame's gutter.
fn hard_wrap_line(line: &str, limit: usize) -> Vec<String> {
    use unicode_width::UnicodeWidthChar as _;

    if limit == 0 {
        return vec![line.to_owned()];
    }

    let mut chunks: Vec<String> = Vec::new();
    let mut current = String::with_capacity(line.len());
    let mut width = 0usize;
    // The SGR sequences currently in effect, re-applied after a break.
    let mut active_sgr = String::new();
    // The OSC 8 link (if any) active at a break, re-opened on the
    // continuation chunk so the tail of a wrapped link stays clickable.
    let mut active_link = String::new();

    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            let char_width = c.width().unwrap_or(0);
            if width + char_width > limit {
                // Close the chunk with a reset so the style cannot bleed
                // into the gutter, and re-apply the active style on the
                // continuation chunk.
                if current.contains('\u{1b}') {
                    current.push_str("\x1b[0m");
                }
                chunks.push(std::mem::take(&mut current));
                current.push_str(&active_sgr);
                current.push_str(&active_link);
                width = 0;
            }
            current.push(c);
            width += char_width;
            continue;
        }

        // Consume one escape sequence, verbatim.
        let mut sequence = String::from("\u{1b}");
        match chars.peek() {
            Some('[') => {
                chars.next();
                sequence.push('[');
                // CSI: parameters and intermediates, then a final byte.
                for c in chars.by_ref() {
                    sequence.push(c);
                    if ('\u{40}'..='\u{7e}').contains(&c) {
                        break;
                    }
                }
            }
            Some(']') => {
                chars.next();
                sequence.push(']');
                // OSC: terminated by BEL or ST (ESC \).
                while let Some(&next) = chars.peek() {
                    sequence.push(next);
                    chars.next();
                    if next == '\u{7}' {
                        break;
                    }
                    if next == '\u{1b}' && chars.peek() == Some(&'\\') {
                        sequence.push('\\');
                        chars.next();
                        break;
                    }
                }
            }
            Some('_' | 'P' | 'X' | '^') => {
                // APC (kitty graphics), DCS, SOS and PM: string sequences
                // terminated by ST (ESC \).  Consume the payload verbatim,
                // like the OSC branch, so inline image data is never
                // measured or wrapped like visible text.
                sequence.push(chars.next().expect("peeked"));
                while let Some(&next) = chars.peek() {
                    sequence.push(next);
                    chars.next();
                    if next == '\u{1b}' && chars.peek() == Some(&'\\') {
                        sequence.push('\\');
                        chars.next();
                        break;
                    }
                }
            }
            Some(_) => {
                // Two-character escape sequence; keep it verbatim.
                sequence.push(chars.next().expect("peeked"));
            }
            None => {}
        }

        // Track SGR state so continuation chunks re-apply the colours.
        if sequence.starts_with("\u{1b}[") && sequence.ends_with('m') {
            let params = &sequence[2..sequence.len() - 1];
            if params.is_empty() || params == "0" {
                active_sgr.clear();
            } else {
                active_sgr.push_str(&sequence);
            }
        }
        // Track OSC 8 links so continuation chunks re-open them.
        if sequence.starts_with("\u{1b}]8;;") {
            let prefix_len = "\u{1b}]8;;".len();
            // The sequence ends with BEL (one char) or ST (two chars); a
            // truncated sequence has no terminator and is not a link.
            let terminator_len = if sequence.ends_with('\u{7}') {
                1
            } else if sequence.ends_with("\u{1b}\\") {
                2
            } else {
                0
            };
            if terminator_len > 0 && sequence.len() >= prefix_len + terminator_len {
                let uri = &sequence[prefix_len..sequence.len() - terminator_len];
                if uri.is_empty() {
                    active_link.clear();
                } else {
                    active_link = sequence.clone();
                }
            }
        }
        current.push_str(&sequence);
    }
    chunks.push(current);
    chunks
}

/// Write rendered markdown, decorated bat-style, to `out`.
///
/// With the grid on this mirrors bat's frame for each file:
///
/// ```text
/// ─────┬──────────────────
///      │ File: sample.md
/// ─────┼──────────────────
///    1 │ rendered line one
///      │ wrapped continuation
///    2 │ next rendered line
/// ─────┴──────────────────
/// ```
///
/// Lines that mdcat wrapped (marked with
/// [`pulldown_cmark_mdcat::Settings::WRAP_CONTINUATION_MARKER`]) keep their
/// number's slot blank, exactly like bat's own wrapped lines.
pub fn write_decorated_markdown(
    rendered: Vec<u8>,
    decorations: &MarkdownDecorations<'_>,
    out: &mut dyn Write,
) -> std::io::Result<()> {
    use pulldown_cmark_mdcat::Settings as MdSettings;

    let (dim, reset) = if decorations.colored {
        ("\x1b[2m", "\x1b[0m")
    } else {
        ("", "")
    };
    let grid = decorations.grid && decorations.line_numbers;

    // Nothing to show: skip all decorations, like bat does for empty input.
    if rendered.is_empty() {
        return out.write_all(&rendered);
    }

    // Split the render into lines, remembering which ones mdcat wrapped,
    // and strip the markers so they never reach the terminal.
    let text = String::from_utf8_lossy(&rendered);
    let had_trailing_newline = text.ends_with('\n');
    let body = text.strip_suffix('\n').unwrap_or(&text);
    let raw_lines: Vec<(&str, bool)> = body
        .split('\n')
        .map(|line| {
            if let Some(rest) = line.strip_prefix(MdSettings::WRAP_CONTINUATION_MARKER) {
                (rest, true)
            } else {
                (line, false)
            }
        })
        .collect();
    // Block-level images get kitty's no-cursor-movement policy and the
    // rows they occupy counted, so that the gutter can cover them.
    let prepared = prepare_lines(&raw_lines, decorations.cell);

    // The number panel must fit the widest line number.  Wrapping splits
    // lines, which can push the count into the next digit, which widens
    // the panel, shrinks the content area and wraps further; settle panel
    // width and wrapping together until they are stable (in practice one
    // or two passes).
    let mut panel_width = LINE_NUMBER_PANEL_WIDTH;
    let mut lines: Vec<(String, bool)> = Vec::new();
    if decorations.line_numbers {
        loop {
            let content_width = decorations
                .term_width
                .saturating_sub(number_gutter_width(panel_width, grid));
            // The frame must hold: mdcat cannot wrap highlighted code (it
            // would break the syntax state), so any line wider than the
            // content area gets character-wrapped here, like bat's
            // character wrapping does.
            lines = prepared
                .iter()
                .flat_map(|prepared_line| {
                    let chunks = if content_width > 0 {
                        hard_wrap_line(&prepared_line.text, content_width)
                    } else {
                        vec![prepared_line.text.clone()]
                    };
                    let wrapped = chunks.into_iter().enumerate().map(move |(index, chunk)| {
                        (chunk, prepared_line.is_continuation || index > 0)
                    });
                    // The rows an inline image occupies continue the
                    // gutter: no number, just the frame's border.
                    let image_rows = (1..prepared_line.image_rows).map(|_| (String::new(), true));
                    wrapped.chain(image_rows)
                })
                .collect();
            let needed = lines.len().to_string().len().max(LINE_NUMBER_PANEL_WIDTH);
            if needed == panel_width {
                break;
            }
            panel_width = needed;
        }
    }
    let bar_column = grid_bar_column(panel_width);

    if let Some(name) = decorations.header {
        if grid {
            write_grid_rule(out, dim, reset, '┬', decorations.term_width, bar_column)?;
            out.write_all(" ".repeat(bar_column - 1).as_bytes())?;
            out.write_all(dim.as_bytes())?;
            out.write_all("\u{2502}".as_bytes())?;
            out.write_all(reset.as_bytes())?;
            out.write_all(b" File: ")?;
            out.write_all(name.as_bytes())?;
            out.write_all(b"\n")?;
            write_grid_rule(
                out,
                dim,
                reset,
                '\u{253c}',
                decorations.term_width,
                bar_column,
            )?;
        } else {
            let rule = "─".repeat(decorations.term_width.max(1));
            let indent = if decorations.line_numbers {
                " ".repeat(bar_column - 1)
            } else {
                String::new()
            };
            out.write_all(dim.as_bytes())?;
            out.write_all(rule.as_bytes())?;
            out.write_all(reset.as_bytes())?;
            out.write_all(b"\n")?;
            out.write_all(indent.as_bytes())?;
            out.write_all(b"File: ")?;
            out.write_all(name.as_bytes())?;
            out.write_all(b"\n")?;
            out.write_all(dim.as_bytes())?;
            out.write_all(rule.as_bytes())?;
            out.write_all(reset.as_bytes())?;
            out.write_all(b"\n")?;
        }
    } else if grid {
        // bat draws the top rule even without a header line.
        write_grid_rule(out, dim, reset, '┬', decorations.term_width, bar_column)?;
    }

    if !decorations.line_numbers {
        // Pass the render through, without the continuation markers, but
        // keep the rows of a block-level image: the terminal draws the
        // image over the cells below its first row, so following lines
        // must start below the image.
        for (index, prepared_line) in prepared.iter().enumerate() {
            if index > 0 {
                out.write_all(b"\n")?;
            }
            out.write_all(prepared_line.text.as_bytes())?;
            for _ in 1..prepared_line.image_rows {
                out.write_all(b"\n")?;
            }
        }
        if had_trailing_newline {
            out.write_all(b"\n")?;
        }
        return Ok(());
    }

    // Note on memory: the input bytes, the rendered buffer and this
    // numbered output coexist, so peak use is a few times the input size;
    // that is the accepted cost of numbering after rendering.
    let mut numbered = String::with_capacity(text.len() + (bar_column + 4) * lines.len());
    let mut line_no = 0usize;
    for (line, is_continuation) in lines {
        write_gutter(
            &mut numbered,
            dim,
            reset,
            &mut line_no,
            is_continuation,
            grid,
            panel_width,
        );
        numbered.push_str(&line);
        // A line that carries ANSI styles must not bleed them into the next
        // line's gutter: close the style before the newline.
        if line.contains('\u{1b}') {
            numbered.push_str("\x1b[0m");
        }
        numbered.push('\n');
    }
    out.write_all(numbered.as_bytes())?;

    if grid {
        write_grid_rule(out, dim, reset, '┴', decorations.term_width, bar_column)?;
    }
    Ok(())
}

/// Filenames may include `-` for standard input.  All inputs print in a
/// single pass, decorated as given in `options`; mdbat handles paging itself,
/// so bat's own pager is always off.
pub fn print_with_bat(
    writer: &mut dyn Write,
    filenames: &[String],
    options: &BatOptions,
) -> anyhow::Result<()> {
    use bat::{PagingMode, PrettyPrinter, WrappingMode};

    let mut printer = PrettyPrinter::new();
    printer
        .paging_mode(PagingMode::Never)
        .colored_output(options.colored)
        .line_numbers(options.line_numbers)
        .header(options.header)
        .grid(options.grid)
        .rule(options.rule)
        .wrapping_mode(if options.wrap {
            WrappingMode::Character
        } else {
            // The flag means whether the user explicitly disabled wrapping;
            // mdbat derives the mode itself, so pass `false` (the default).
            WrappingMode::NoWrapping(false)
        });
    if let Some(language) = options.language {
        printer.language(language);
    }
    if let Some(theme) = options.theme {
        printer.theme(theme);
    }
    if let Some(width) = options.term_width {
        printer.term_width(width);
    }
    for filename in filenames {
        if filename == "-" {
            printer.input_stdin();
        } else {
            printer.input_file(filename);
        }
    }
    let mut io_error: Option<std::io::Error> = None;
    let result = printer.print_with_writer(Some(IoWriter {
        inner: writer,
        error: &mut io_error,
    }));
    match result {
        // The `bool` says whether anything was printed; we don't care here.
        Ok(_) => Ok(()),
        Err(error) => {
            // Ignore broken pipes, like the mdcat engine does: the pager may
            // quit early (e.g. `less` exited with q), or `head` cut us off.
            if let Some(io_error) = io_error {
                if io_error.kind() == std::io::ErrorKind::BrokenPipe {
                    return Ok(());
                }
                return Err(anyhow::Error::from(io_error))
                    .context("Failed to print with the bat engine");
            }
            Err(error).context("Failed to print with the bat engine")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{engine_for, is_markdown_file, Engine, IoWriter};

    #[test]
    fn detects_markdown_extensions() {
        for name in [
            "a.md",
            "b.MD",
            "c.markdown",
            "d.mdown",
            "e.mkdn",
            "f.mkd",
            "g.mdx",
        ] {
            assert!(is_markdown_file(name), "{name} should be markdown");
        }
        for name in ["a.txt", "b.rs", "c.py", "d.json", "e", "f.md.txt", ".md"] {
            assert!(!is_markdown_file(name), "{name} should not be markdown");
        }
    }

    #[test]
    fn engine_for_respects_forced_engines() {
        assert_eq!(engine_for("a.rs", true, false), Engine::Markdown);
        assert_eq!(engine_for("a.md", false, true), Engine::Bat);
        assert_eq!(engine_for("-", true, false), Engine::Markdown);
    }

    #[test]
    fn engine_for_defaults() {
        assert_eq!(engine_for("-", false, false), Engine::Markdown);
        assert_eq!(engine_for("README.md", false, false), Engine::Markdown);
        assert_eq!(engine_for("main.rs", false, false), Engine::Bat);
        assert_eq!(engine_for("main", false, false), Engine::Bat);
    }

    #[test]
    fn io_writer_passes_through() {
        let mut buffer = std::io::Cursor::new(Vec::new());
        let mut error = None;
        {
            let mut writer = IoWriter {
                inner: &mut buffer,
                error: &mut error,
            };
            use std::fmt::Write as _;
            writer.write_str("hello ").unwrap();
            writer.write_str("world").unwrap();
        }
        assert_eq!(buffer.into_inner(), b"hello world");
    }

    #[test]
    fn print_with_bat_prints_to_writer() {
        let mut buffer: Vec<u8> = Vec::new();
        let options = super::BatOptions {
            line_numbers: true,
            ..Default::default()
        };
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sample.py");
        std::fs::write(&file, "print('hello')\n").unwrap();
        super::print_with_bat(&mut buffer, &[file.display().to_string()], &options).unwrap();
        let output = String::from_utf8(buffer).unwrap();
        assert!(output.contains("print"), "got: {output}");
        assert!(
            output.contains('1'),
            "expected a line number, got: {output}"
        );
    }

    #[test]
    fn decorated_markdown_numbers_lines() {
        let mut out: Vec<u8> = Vec::new();
        let decorations = super::MarkdownDecorations {
            header: None,
            line_numbers: true,
            grid: false,
            colored: false,
            term_width: 40,
            cell: None,
        };
        super::write_decorated_markdown(b"a\n\nb\n".to_vec(), &decorations, &mut out).unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), "   1 a\n   2 \n   3 b\n");
    }

    #[test]
    fn decorated_markdown_header() {
        let mut out: Vec<u8> = Vec::new();
        let decorations = super::MarkdownDecorations {
            header: Some("x.md"),
            line_numbers: false,
            grid: false,
            colored: false,
            term_width: 8,
            cell: None,
        };
        super::write_decorated_markdown(b"hi\n".to_vec(), &decorations, &mut out).unwrap();
        let output = String::from_utf8(out).unwrap();
        assert!(
            output.starts_with("────────\nFile: x.md\n────────\n"),
            "got: {output}"
        );
        assert!(output.ends_with("hi\n"));
    }

    #[test]
    fn decorated_markdown_colored_numbers() {
        let mut out: Vec<u8> = Vec::new();
        let decorations = super::MarkdownDecorations {
            header: None,
            line_numbers: true,
            grid: false,
            colored: true,
            term_width: 40,
            cell: None,
        };
        super::write_decorated_markdown(b"x\n".to_vec(), &decorations, &mut out).unwrap();
        let output = String::from_utf8(out).unwrap();
        assert!(output.contains("\x1b[2m   1\x1b[0m x"), "got: {output}");
    }

    #[test]
    fn decorated_markdown_empty() {
        let mut out: Vec<u8> = Vec::new();
        let decorations = super::MarkdownDecorations {
            header: None,
            line_numbers: true,
            grid: true,
            colored: false,
            term_width: 40,
            cell: None,
        };
        super::write_decorated_markdown(Vec::new(), &decorations, &mut out).unwrap();
        assert!(out.is_empty());
    }

    #[test]
    fn decorated_markdown_grid_matches_bat() {
        let mut out: Vec<u8> = Vec::new();
        let decorations = super::MarkdownDecorations {
            header: Some("x.md"),
            line_numbers: true,
            grid: true,
            colored: false,
            term_width: 20,
            cell: None,
        };
        // \u{16} marks a line that mdcat wrapped.
        super::write_decorated_markdown(b"a\n\x16b\n".to_vec(), &decorations, &mut out).unwrap();
        let output = String::from_utf8(out).unwrap();
        // bat's grid: the border sits in column 6, rules carry `┬`/`┼`/`┴`
        // junctions there, and wrapped lines keep the border but no number.
        let rule = |junction: char| format!("─────{junction}{}", "─".repeat(14));
        let expected = format!(
            "{}\n     │ File: x.md\n{}\n   1 │ a\n     │ b\n{}\n",
            rule('┬'),
            rule('┼'),
            rule('┴'),
        );
        assert_eq!(output, expected);
    }

    #[test]
    fn decorated_markdown_continuations_without_grid() {
        let mut out: Vec<u8> = Vec::new();
        let decorations = super::MarkdownDecorations {
            header: None,
            line_numbers: true,
            grid: false,
            colored: false,
            term_width: 40,
            cell: None,
        };
        super::write_decorated_markdown(b"x\n\x16y\n".to_vec(), &decorations, &mut out).unwrap();
        // No grid: continuations still show no number, just the blank slot.
        assert_eq!(String::from_utf8(out).unwrap(), "   1 x\n     y\n");
    }

    #[test]
    fn decorated_markdown_strips_markers_without_numbers() {
        let mut out: Vec<u8> = Vec::new();
        let decorations = super::MarkdownDecorations {
            header: None,
            line_numbers: false,
            grid: false,
            colored: false,
            term_width: 40,
            cell: None,
        };
        super::write_decorated_markdown(b"x\n\x16y\n".to_vec(), &decorations, &mut out).unwrap();
        // Markers must never leak into the output.
        assert_eq!(String::from_utf8(out).unwrap(), "x\ny\n");
    }

    #[test]
    fn hard_wrap_breaks_plain_lines() {
        assert_eq!(
            super::hard_wrap_line("abcdef", 3),
            vec!["abc".to_owned(), "def".to_owned()]
        );
        // Nothing to do.
        assert_eq!(super::hard_wrap_line("ab", 3), vec!["ab".to_owned()]);
    }

    #[test]
    fn hard_wrap_counts_wide_characters() {
        // CJK characters are two cells wide, so "你好" does not fit into 3.
        assert_eq!(
            super::hard_wrap_line("你好", 3),
            vec!["你".to_owned(), "好".to_owned()]
        );
    }

    #[test]
    fn hard_wrap_never_splits_escapes_and_reapplies_styles() {
        use unicode_width::UnicodeWidthStr as _;
        let chunks = super::hard_wrap_line("\u{1b}[31mredred\u{1b}[0m", 4);
        assert_eq!(chunks.len(), 2, "got: {chunks:?}");
        for chunk in &chunks {
            // Escape sequences count as zero width.
            let width: usize = chunk
                .split('\u{1b}')
                .map(|part| {
                    if part.starts_with('[') {
                        0
                    } else {
                        part.width()
                    }
                })
                .sum();
            assert!(width <= 4, "chunk {chunk:?} is {width} cells wide");
        }
        // The style is re-applied on the continuation chunk.
        assert!(chunks[1].starts_with("\u{1b}[31m"), "got: {chunks:?}");
        // Every chunk but the last closes with a reset.
        assert!(chunks[0].ends_with("\x1b[0m"), "got: {chunks:?}");
    }

    #[test]
    fn hard_wrap_never_splits_string_sequences() {
        // Kitty graphics (APC, ESC _ ... ESC \) and DCS (ESC P ... ESC \):
        // the payload must survive verbatim, counting zero width, so
        // inline images are never torn apart by wrapping.
        let apc = "\u{1b}_Gf=100,s=10,v=10,a=T,f=38;AAAAAAAAAAAAAAAAAAAA\u{1b}\\";
        let dcs = "\u{1b}P$t1;1q#0;2;0;0;0#0~~\u{1b}\\";
        for sequence in [apc, dcs] {
            // Zero width: "hi" + "ab" fit within 4 cells, so the whole
            // line comes out as one chunk with the sequence untouched.
            assert_eq!(
                super::hard_wrap_line(&format!("hi{sequence}ab"), 4),
                vec![format!("hi{sequence}ab")]
            );
            // Wrapping never cuts through the sequence, and the payload
            // does not push the break point: only "hi" + "cd" fill the
            // limit of 4 cells, so the wrap lands before "ef", never
            // inside the payload.
            let chunks = super::hard_wrap_line(&format!("hi{sequence}cdef"), 4);
            assert_eq!(chunks.len(), 2, "got: {chunks:?}");
            assert!(chunks[0].contains(sequence), "got: {chunks:?}");
            assert_eq!(
                chunks[0],
                format!("hi{sequence}cd\x1b[0m"),
                "got: {chunks:?}"
            );
            assert_eq!(chunks[1], "ef", "got: {chunks:?}");
        }
    }

    #[test]
    fn hard_wrap_reopens_osc8_links_on_continuations() {
        // mdcat emits OSC 8 links terminated by ST (ESC \); when a link
        // wraps, the continuation chunk must re-open the link, or the tail
        // of the link text stops being clickable.  An empty OSC 8 (close)
        // must not be re-opened.
        let open = "\u{1b}]8;;https://example.com/a\u{1b}\\";
        let close = "\u{1b}]8;;\u{1b}\\";
        let line = format!("{open}wordwordword{close}plain");
        let chunks = super::hard_wrap_line(&line, 5);
        assert_eq!(chunks.len(), 4, "got: {chunks:?}");
        // Every continuation inside the link re-opens it.
        assert!(chunks[1].starts_with(open), "got: {chunks:?}");
        assert!(chunks[2].starts_with(open), "got: {chunks:?}");
        // After the link is closed, continuations stay plain.
        assert!(!chunks[3].contains(open), "got: {chunks:?}");
    }

    #[test]
    fn hard_wrap_survives_malformed_osc8_sequences() {
        // A truncated OSC 8 sequence (no terminator) must not panic and
        // must not be mistaken for a link.
        for line in ["\u{1b}]8;;", "\u{1b}]8;;h", "\u{1b}]8;;https://example.com"] {
            let chunks = super::hard_wrap_line(line, 80);
            assert_eq!(chunks, vec![line.to_owned()], "got: {chunks:?}");
        }
    }

    /// A kitty graphics escape sequence for a PNG of `width`x`height`
    /// pixels, structured like mdcat writes it for a passthrough PNG:
    /// `f=100` with the original size only in the PNG's IHDR (`s`/`v` 0).
    fn kitty_png_apc(width: u32, height: u32) -> String {
        use base64::engine::general_purpose::STANDARD;
        use base64::Engine;
        let mut png = Vec::new();
        png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        png.extend_from_slice(&13u32.to_be_bytes()); // IHDR chunk length
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&width.to_be_bytes());
        png.extend_from_slice(&height.to_be_bytes());
        png.extend_from_slice(&[8, 2, 0, 0, 0]); // 8 bit RGB, no interlace
                                                 // A small PNG fits into mdcat's 4096 byte chunk, so m=0 already.
        format!(
            "\u{1b}_Ga=T,t=d,I=1,f=100,s=0,v=0,m=0,q=2;{}\u{1b}\\",
            STANDARD.encode(&png)
        )
    }

    #[test]
    fn decorated_markdown_extends_gutter_through_inline_image() {
        let mut out: Vec<u8> = Vec::new();
        let decorations = super::MarkdownDecorations {
            header: None,
            line_numbers: true,
            grid: true,
            colored: false,
            term_width: 40,
            cell: Some((10, 21)),
        };
        // A 10x42 pixel image is two rows of 21 pixel cells.
        let apc = kitty_png_apc(10, 42);
        let rendered = format!("before\n{apc}\nafter\n");
        super::write_decorated_markdown(rendered.into_bytes(), &decorations, &mut out).unwrap();
        let output = String::from_utf8(out).unwrap();
        assert_eq!(
            output,
            format!(
                "{}\n   1 │ before\n   2 │ {apc}\u{1b}[0m\n     │ \n   3 │ after\n{}\n",
                "─".repeat(5) + "┬" + &"─".repeat(34),
                "─".repeat(5) + "┴" + &"─".repeat(34),
                apc = apc.replace("q=2;", "q=2,C=1;"),
            ),
            "got: {output}"
        );
    }

    #[test]
    fn decorated_markdown_extends_gutter_through_tall_image() {
        let mut out: Vec<u8> = Vec::new();
        let decorations = super::MarkdownDecorations {
            header: None,
            line_numbers: true,
            grid: true,
            colored: false,
            term_width: 40,
            cell: Some((10, 21)),
        };
        // Four rows of 21 pixel cells (64 px overflows the third row): three
        // continuation rows below the image row.
        let apc = kitty_png_apc(10, 64);
        let rendered = format!("before\n{apc}\nafter\n");
        super::write_decorated_markdown(rendered.into_bytes(), &decorations, &mut out).unwrap();
        let output = String::from_utf8(out).unwrap();
        assert_eq!(
            output,
            format!(
                "{}\n   1 │ before\n   2 │ {apc}\u{1b}[0m\n     │ \n     │ \n     │ \n   3 │ after\n{}\n",
                "─".repeat(5) + "┬" + &"─".repeat(34),
                "─".repeat(5) + "┴" + &"─".repeat(34),
                apc = apc.replace("q=2;", "q=2,C=1;"),
            ),
            "got: {output}"
        );
    }

    #[test]
    fn decorated_markdown_reserves_image_rows_without_line_numbers() {
        let mut out: Vec<u8> = Vec::new();
        let decorations = super::MarkdownDecorations {
            header: None,
            line_numbers: false,
            grid: false,
            colored: false,
            term_width: 40,
            cell: Some((10, 21)),
        };
        // Without numbers the image still needs its rows reserved, or the
        // terminal draws the following lines over the image.
        let apc = kitty_png_apc(10, 42);
        let rendered = format!("before\n{apc}\nafter\n");
        super::write_decorated_markdown(rendered.into_bytes(), &decorations, &mut out).unwrap();
        let output = String::from_utf8(out).unwrap();
        assert_eq!(
            output,
            format!(
                "before\n{apc}\n\nafter\n",
                apc = apc.replace("q=2;", "q=2,C=1;")
            ),
            "got: {output}"
        );
    }

    #[test]
    fn decorated_markdown_keeps_single_row_image_flush() {
        let mut out: Vec<u8> = Vec::new();
        let decorations = super::MarkdownDecorations {
            header: None,
            line_numbers: true,
            grid: true,
            colored: false,
            term_width: 40,
            cell: Some((10, 21)),
        };
        // Exactly one cell tall: no continuation rows and no C=1.
        let apc = kitty_png_apc(10, 21);
        let rendered = format!("before\n{apc}\nafter\n");
        super::write_decorated_markdown(rendered.into_bytes(), &decorations, &mut out).unwrap();
        let output = String::from_utf8(out).unwrap();
        assert_eq!(
            output,
            format!(
                "{}\n   1 │ before\n   2 │ {apc}\u{1b}[0m\n   3 │ after\n{}\n",
                "─".repeat(5) + "┬" + &"─".repeat(34),
                "─".repeat(5) + "┴" + &"─".repeat(34),
            ),
            "got: {output}"
        );
    }

    #[test]
    fn decorated_markdown_leaves_images_alone_without_cell_size() {
        let mut out: Vec<u8> = Vec::new();
        let decorations = super::MarkdownDecorations {
            header: None,
            line_numbers: true,
            grid: true,
            colored: false,
            term_width: 40,
            cell: None,
        };
        // No cell size (a pipe, say): mdbat cannot know how many rows the
        // image takes, so the terminal's default cursor policy stays.
        let apc = kitty_png_apc(10, 420);
        let rendered = format!("before\n{apc}\nafter\n");
        super::write_decorated_markdown(rendered.into_bytes(), &decorations, &mut out).unwrap();
        let output = String::from_utf8(out).unwrap();
        assert_eq!(
            output,
            format!(
                "{}\n   1 │ before\n   2 │ {apc}\u{1b}[0m\n   3 │ after\n{}\n",
                "─".repeat(5) + "┬" + &"─".repeat(34),
                "─".repeat(5) + "┴" + &"─".repeat(34),
            ),
            "got: {output}"
        );
        assert!(!output.contains("C=1"), "got: {output}");
    }

    #[test]
    fn decorated_markdown_leaves_inline_images_to_the_terminal() {
        let mut out: Vec<u8> = Vec::new();
        let decorations = super::MarkdownDecorations {
            header: None,
            line_numbers: true,
            grid: true,
            colored: false,
            term_width: 40,
            cell: Some((10, 21)),
        };
        // An image with text around it is the terminal's business: the
        // default cursor policy advances past the image columns.
        let apc = kitty_png_apc(10, 42);
        let rendered = format!("text {apc} more\n");
        super::write_decorated_markdown(rendered.into_bytes(), &decorations, &mut out).unwrap();
        let output = String::from_utf8(out).unwrap();
        assert_eq!(
            output,
            format!(
                "{}\n   1 │ text {apc} more\u{1b}[0m\n{}\n",
                "─".repeat(5) + "┬" + &"─".repeat(34),
                "─".repeat(5) + "┴" + &"─".repeat(34),
            ),
            "got: {output}"
        );
        assert!(!output.contains("C=1"), "got: {output}");
    }

    #[test]
    fn decorated_markdown_widens_panel_for_large_line_numbers() {
        let mut out: Vec<u8> = Vec::new();
        let decorations = super::MarkdownDecorations {
            header: None,
            line_numbers: true,
            grid: true,
            colored: false,
            term_width: 40,
            cell: None,
        };
        let body: String = (1..=10_020).map(|_| "x\n").collect();
        super::write_decorated_markdown(body.into_bytes(), &decorations, &mut out).unwrap();
        let output = String::from_utf8(out).unwrap();
        // The panel widens to five digits, so the grid junction in the
        // rules and the bar of every numbered line stay in the same
        // column, even for five-digit line numbers.
        let rule_line = output
            .lines()
            .find(|line| line.contains('┬'))
            .expect("expected a top rule");
        let number_line = output
            .lines()
            .find(|line| line.starts_with("10000"))
            .expect("expected a five-digit line number");
        assert_eq!(
            rule_line.chars().position(|c| c == '┬'),
            number_line.chars().position(|c| c == '│'),
            "rule: {rule_line:?}, number: {number_line:?}"
        );
    }
}
