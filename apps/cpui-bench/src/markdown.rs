//! Markdown for the Files window: `pulldown-cmark` turns the text into blocks (headings,
//! paragraphs, list items, quotes, code, tables, images), and `layout` turns the blocks into rows
//! of one fixed height for a width. cpui has no Markdown widget and its virtual list needs equal
//! rows, so a paragraph is wrapped by hand into one row per line; `ui.rich_text` draws a row.
//!
//! No cpui widget types here except `Bitmap`, so the parser and the layout are testable without a
//! window. Everything that can be slow (parsing, syntax highlighting, image decoding) runs on the
//! worker thread; the layout is arithmetic over a table of glyph advances and runs on a width
//! change.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use cpui::Bitmap;
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use syntect::highlighting::{
    HighlightIterator, HighlightState, Highlighter as ThemeHighlighter, ThemeSet,
};
use syntect::parsing::{ParseState, ScopeStack, SyntaxSet};

/// Height of every row, in logical pixels.
pub const ROW_H: f32 = 24.0;
/// Text sizes in logical pixels.
pub const BODY: f32 = 14.0;
pub const CODE: f32 = 13.0;
/// Images wider than this are scaled down.
const IMAGE_MAX_W: u32 = 480;
/// Room left and right of the text in a row.
pub const PAD: f32 = 24.0;
/// Fraction of the row width a wrapped line may fill. Advances are summed per character and the
/// shaper kerns, so lines stop a little short instead of overflowing.
const FILL: f32 = 0.96;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub strike: bool,
}

/// A piece of inline text in one style, possibly a link (index into `Doc::links`).
#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub text: String,
    pub style: Style,
    pub link: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// One highlighted piece of a code line: the text and its color in the light and dark themes.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub text: String,
    pub light: u32,
    pub dark: u32,
}

pub enum Block {
    Heading(u8, Vec<Span>),
    Paragraph(Vec<Span>),
    Item {
        depth: u8,
        marker: String,
        spans: Vec<Span>,
    },
    Quote(u8, Vec<Span>),
    Code {
        lines: Vec<Vec<Piece>>,
    },
    Table {
        aligns: Vec<Align>,
        header: Vec<Vec<Span>>,
        rows: Vec<Vec<Vec<Span>>>,
    },
    Rule,
    /// A local PNG, cut into strips one row high.
    Image {
        strips: Vec<Bitmap>,
    },
}

pub struct Doc {
    /// What the view lays out: list items and quotes one by one.
    pub blocks: Vec<Block>,
    /// Top-level Markdown blocks (a whole list is one), the count every app reports.
    pub top_level: usize,
    pub links: Vec<String>,
    /// Local images that were shown (not a remote or missing one).
    pub images: usize,
    /// Languages of fenced blocks that syntect has no grammar for (shown as plain text).
    pub plain_langs: Vec<String>,
}

/// Why `parse` stopped early.
#[derive(Debug, PartialEq, Eq)]
pub struct Cancelled;

// ---- syntax highlighting --------------------------------------------------------------------

/// syntect's bundled grammars and both themes; loading takes tens of milliseconds, so it happens
/// once per document, on the worker.
pub struct Highlighter {
    syntaxes: SyntaxSet,
    themes: ThemeSet,
}

impl Highlighter {
    pub fn new() -> Highlighter {
        Highlighter {
            syntaxes: SyntaxSet::load_defaults_nonewlines(),
            themes: ThemeSet::load_defaults(),
        }
    }

    /// True when syntect has a grammar for the fence's language word.
    pub fn knows(&self, lang: &str) -> bool {
        self.syntaxes.find_syntax_by_token(lang).is_some()
    }

    /// The lines of `code`, colored for the light and the dark theme at once, so switching the
    /// appearance needs no second pass. Unknown languages come back as one piece per line.
    pub fn lines(&self, lang: &str, code: &str) -> Vec<Vec<Piece>> {
        let plain = |line: &str| {
            vec![Piece {
                text: line.to_string(),
                light: 0x24292f,
                dark: 0xc0c5ce,
            }]
        };
        let syntax = (!lang.is_empty())
            .then(|| self.syntaxes.find_syntax_by_token(lang))
            .flatten();
        let (Some(syntax), Some(light), Some(dark)) = (
            syntax,
            self.themes.themes.get(crate::editor::LIGHT_THEME),
            self.themes.themes.get(crate::editor::DARK_THEME),
        ) else {
            return code.lines().map(plain).collect();
        };
        let (light_hl, dark_hl) = (ThemeHighlighter::new(light), ThemeHighlighter::new(dark));
        let mut parse = ParseState::new(syntax);
        let mut light_state = HighlightState::new(&light_hl, ScopeStack::new());
        let mut dark_state = HighlightState::new(&dark_hl, ScopeStack::new());
        let mut out = Vec::new();
        for line in code.lines() {
            let Ok(ops) = parse.parse_line(line, &self.syntaxes) else {
                out.push(plain(line));
                continue;
            };
            let a: Vec<_> =
                HighlightIterator::new(&mut light_state, &ops, line, &light_hl).collect();
            let b: Vec<_> = HighlightIterator::new(&mut dark_state, &ops, line, &dark_hl).collect();
            let pieces = a
                .into_iter()
                .zip(b)
                .map(|((l, text), (d, _))| Piece {
                    text: text.to_string(),
                    light: rgb(l.foreground),
                    dark: rgb(d.foreground),
                })
                .collect();
            out.push(pieces);
        }
        out
    }
}

fn rgb(c: syntect::highlighting::Color) -> u32 {
    u32::from(c.r) << 16 | u32::from(c.g) << 8 | u32::from(c.b)
}

// ---- images ---------------------------------------------------------------------------------

/// Decodes a local PNG with the `png` crate (cpui's `Bitmap::from_png` keeps the pixels private)
/// and cuts it into strips `ROW_H` high, scaled down to at most `IMAGE_MAX_W` wide.
pub fn image_strips(path: &Path) -> Result<Vec<Bitmap>, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let size = reader
        .output_buffer_size()
        .ok_or("the image is too large")?;
    let mut buffer = vec![0; size];
    let info = reader.next_frame(&mut buffer).map_err(|e| e.to_string())?;
    let (w, h) = (info.width as usize, info.height as usize);
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => buffer[..info.buffer_size()].to_vec(),
        png::ColorType::Rgb => buffer[..info.buffer_size()]
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::Grayscale => buffer[..info.buffer_size()]
            .iter()
            .flat_map(|&g| [g, g, g, 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => buffer[..info.buffer_size()]
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Indexed => return Err("unexpanded palette image".into()),
    };
    if w == 0 || h == 0 || rgba.len() != w * h * 4 {
        return Err("the image has no pixels".into());
    }
    // Nearest-neighbor scale when wider than the cap.
    let (out_w, out_h) = if w as u32 > IMAGE_MAX_W {
        let scale = IMAGE_MAX_W as f32 / w as f32;
        (IMAGE_MAX_W as usize, ((h as f32 * scale) as usize).max(1))
    } else {
        (w, h)
    };
    let row_h = ROW_H as usize;
    let mut strips = Vec::new();
    for y0 in (0..out_h).step_by(row_h) {
        let mut strip = vec![0u8; out_w * row_h * 4];
        for dy in 0..row_h.min(out_h - y0) {
            let sy = ((y0 + dy) * h / out_h).min(h - 1);
            for x in 0..out_w {
                let sx = (x * w / out_w).min(w - 1);
                let from = (sy * w + sx) * 4;
                let to = (dy * out_w + x) * 4;
                strip[to..to + 4].copy_from_slice(&rgba[from..from + 4]);
            }
        }
        strips.push(Bitmap::from_rgba(out_w as u32, row_h as u32, strip).ok_or("bad strip")?);
    }
    Ok(strips)
}

// ---- parsing --------------------------------------------------------------------------------

struct Builder<'a> {
    blocks: Vec<Block>,
    links: Vec<String>,
    inline: Vec<Span>,
    style: Style,
    link: Option<u32>,
    lists: Vec<Option<u64>>,
    marker: Option<String>,
    task: Option<bool>,
    quote: u8,
    code: Option<(String, String)>,
    image: Option<(String, String)>,
    table: Option<TableBuilder>,
    dir: &'a Path,
    images: usize,
    plain_langs: Vec<String>,
    highlighter: &'a Highlighter,
    /// Decoded images by path: a document that repeats a figure decodes it once.
    decoded: std::collections::HashMap<std::path::PathBuf, Option<Vec<Bitmap>>>,
}

struct TableBuilder {
    aligns: Vec<Align>,
    header: Vec<Vec<Span>>,
    rows: Vec<Vec<Vec<Span>>>,
    row: Vec<Vec<Span>>,
}

impl Builder<'_> {
    fn push_text(&mut self, text: &str, code: bool) {
        if text.is_empty() {
            return;
        }
        let style = Style { code, ..self.style };
        if let Some(last) = self.inline.last_mut()
            && last.style == style
            && last.link == self.link
        {
            last.text.push_str(text);
            return;
        }
        self.inline.push(Span {
            text: text.to_string(),
            style,
            link: self.link,
        });
    }

    /// Turns the pending inline text into the block the context asks for.
    fn flush(&mut self) {
        let spans = std::mem::take(&mut self.inline);
        if spans.is_empty() {
            return;
        }
        if let Some(mut marker) = self.marker.take() {
            if let Some(done) = self.task.take() {
                marker = if done { "\u{2611}" } else { "\u{2610}" }.into();
            }
            let depth = self.lists.len().saturating_sub(1) as u8;
            self.blocks.push(Block::Item {
                depth,
                marker,
                spans,
            });
        } else if self.quote > 0 {
            self.blocks.push(Block::Quote(self.quote - 1, spans));
        } else {
            self.blocks.push(Block::Paragraph(spans));
        }
    }

    fn start_item(&mut self) {
        let depth = self.lists.len().saturating_sub(1);
        let marker = match self.lists.last_mut() {
            Some(Some(n)) => {
                let text = format!("{n}.");
                *n += 1;
                text
            }
            _ => ["\u{2022}", "\u{25e6}", "\u{25aa}"][depth % 3].to_string(),
        };
        self.marker = Some(marker);
        self.task = None;
    }

    fn image(&mut self, alt: String, src: String) {
        let local = !src.contains("://") && !src.starts_with("data:");
        let strips = if local {
            let path = self.dir.join(&src);
            self.decoded
                .entry(path.clone())
                .or_insert_with(|| image_strips(&path).ok())
                .clone()
        } else {
            None
        };
        match strips {
            Some(strips) if !strips.is_empty() => {
                self.images += 1;
                self.blocks.push(Block::Image { strips });
            }
            _ => {
                let label = if alt.is_empty() { src } else { alt };
                self.blocks.push(Block::Paragraph(vec![Span {
                    text: format!("[image: {label}]"),
                    style: Style {
                        italic: true,
                        ..Style::default()
                    },
                    link: None,
                }]));
            }
        }
    }
}

/// Parses `text` (links and images resolve against `dir`). `progress` receives the fraction of
/// the text consumed; `cancel` is polled every few hundred events.
pub fn parse(
    text: &str,
    dir: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(f32),
) -> Result<Doc, Cancelled> {
    let highlighter = Highlighter::new();
    let mut b = Builder {
        blocks: Vec::new(),
        links: Vec::new(),
        inline: Vec::new(),
        style: Style::default(),
        link: None,
        lists: Vec::new(),
        marker: None,
        task: None,
        quote: 0,
        code: None,
        image: None,
        table: None,
        dir,
        images: 0,
        plain_langs: Vec::new(),
        highlighter: &highlighter,
        decoded: std::collections::HashMap::new(),
    };
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let total = text.len().max(1) as f32;
    let (mut depth, mut top_level) = (0, 0);
    for (n, (event, range)) in Parser::new_ext(text, options)
        .into_offset_iter()
        .enumerate()
    {
        if n % 256 == 0 {
            if cancel.load(Ordering::Relaxed) {
                return Err(Cancelled);
            }
            progress(range.start as f32 / total);
        }
        match &event {
            Event::Start(_) => {
                top_level += usize::from(depth == 0);
                depth += 1;
            }
            Event::End(_) => depth -= 1,
            Event::Rule => top_level += usize::from(depth == 0),
            _ => {}
        }
        handle(&mut b, event);
    }
    b.flush();
    progress(1.0);
    Ok(Doc {
        blocks: b.blocks,
        top_level,
        links: b.links,
        images: b.images,
        plain_langs: b.plain_langs,
    })
}

fn handle(b: &mut Builder<'_>, event: Event<'_>) {
    match event {
        Event::Start(tag) => match tag {
            Tag::Heading { .. } | Tag::Paragraph => b.flush(),
            Tag::BlockQuote(_) => {
                b.flush();
                b.quote += 1;
            }
            Tag::List(start) => {
                b.flush();
                b.lists.push(start);
            }
            Tag::Item => {
                b.flush();
                b.start_item();
            }
            Tag::Emphasis => b.style.italic = true,
            Tag::Strong => b.style.bold = true,
            Tag::Strikethrough => b.style.strike = true,
            Tag::Link { dest_url, .. } => {
                b.links.push(dest_url.to_string());
                b.link = Some(b.links.len() as u32 - 1);
            }
            Tag::Image { dest_url, .. } => {
                b.flush();
                b.image = Some((String::new(), dest_url.to_string()));
            }
            Tag::CodeBlock(kind) => {
                b.flush();
                let lang = match kind {
                    CodeBlockKind::Fenced(info) => {
                        info.split([' ', ',', '{']).next().unwrap_or("").to_string()
                    }
                    CodeBlockKind::Indented => String::new(),
                };
                b.code = Some((lang, String::new()));
            }
            Tag::Table(aligns) => {
                b.flush();
                b.table = Some(TableBuilder {
                    aligns: aligns
                        .iter()
                        .map(|a| match a {
                            pulldown_cmark::Alignment::Right => Align::Right,
                            pulldown_cmark::Alignment::Center => Align::Center,
                            _ => Align::Left,
                        })
                        .collect(),
                    header: Vec::new(),
                    rows: Vec::new(),
                    row: Vec::new(),
                });
            }
            Tag::TableHead | Tag::TableRow => {
                if let Some(t) = &mut b.table {
                    t.row.clear();
                }
            }
            Tag::TableCell => b.inline.clear(),
            _ => {}
        },
        Event::End(tag) => match tag {
            TagEnd::Heading(level) => {
                let spans = std::mem::take(&mut b.inline);
                let level = match level {
                    HeadingLevel::H1 => 1,
                    HeadingLevel::H2 => 2,
                    HeadingLevel::H3 => 3,
                    _ => 4,
                };
                b.blocks.push(Block::Heading(level, spans));
            }
            TagEnd::Paragraph | TagEnd::Item => b.flush(),
            TagEnd::BlockQuote(_) => {
                b.flush();
                b.quote = b.quote.saturating_sub(1);
            }
            TagEnd::List(_) => {
                b.flush();
                b.lists.pop();
            }
            TagEnd::Emphasis => b.style.italic = false,
            TagEnd::Strong => b.style.bold = false,
            TagEnd::Strikethrough => b.style.strike = false,
            TagEnd::Link => b.link = None,
            TagEnd::Image => {
                if let Some((alt, src)) = b.image.take() {
                    b.image(alt, src);
                }
            }
            TagEnd::CodeBlock => {
                if let Some((lang, code)) = b.code.take() {
                    if !lang.is_empty()
                        && !b.highlighter.knows(&lang)
                        && !b.plain_langs.contains(&lang)
                    {
                        b.plain_langs.push(lang.clone());
                    }
                    let lines = b.highlighter.lines(&lang, &code);
                    b.blocks.push(Block::Code { lines });
                }
            }
            TagEnd::TableCell => {
                let cell = std::mem::take(&mut b.inline);
                if let Some(t) = &mut b.table {
                    t.row.push(cell);
                }
            }
            TagEnd::TableHead => {
                if let Some(t) = &mut b.table {
                    t.header = std::mem::take(&mut t.row);
                }
            }
            TagEnd::TableRow => {
                if let Some(t) = &mut b.table {
                    let row = std::mem::take(&mut t.row);
                    t.rows.push(row);
                }
            }
            TagEnd::Table => {
                if let Some(t) = b.table.take() {
                    b.blocks.push(Block::Table {
                        aligns: t.aligns,
                        header: t.header,
                        rows: t.rows,
                    });
                }
            }
            _ => {}
        },
        Event::Text(text) => {
            if let Some((_, code)) = &mut b.code {
                code.push_str(&text);
            } else if let Some((alt, _)) = &mut b.image {
                alt.push_str(&text);
            } else {
                b.push_text(&text, false);
            }
        }
        Event::Code(text) => b.push_text(&text, true),
        Event::SoftBreak | Event::HardBreak => b.push_text(" ", false),
        Event::Rule => {
            b.flush();
            b.blocks.push(Block::Rule);
        }
        Event::TaskListMarker(done) => b.task = Some(done),
        _ => {}
    }
}

// ---- layout ---------------------------------------------------------------------------------

/// One piece of a laid-out line.
#[derive(Debug, Clone, PartialEq)]
pub struct Seg {
    pub text: String,
    pub style: Style,
    pub link: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Only,
    First,
    Middle,
    Last,
}

pub enum Row {
    Gap,
    Text {
        /// Left indent in logical pixels, the marker in front of the first line.
        indent: f32,
        size: f32,
        heading: bool,
        quote: bool,
        marker: Option<String>,
        segs: Vec<Seg>,
    },
    Code {
        pieces: Vec<Piece>,
        edge: Edge,
    },
    Table {
        cells: Vec<Vec<Seg>>,
        widths: Vec<f32>,
        aligns: Vec<Align>,
        header: bool,
    },
    Image(Bitmap),
    Rule,
}

/// Advance of each ASCII character at `BODY` px in the regular and the bold UI font, and of the
/// monospace font at `CODE` px. Measured once on the UI thread by `Metrics::measure`.
#[derive(Clone)]
pub struct Metrics {
    pub regular: [f32; 128],
    pub bold: [f32; 128],
    pub mono: f32,
}

impl Metrics {
    pub fn measure(mut measure: impl FnMut(bool, bool, &str) -> f32) -> Metrics {
        let mut regular = [0.0; 128];
        let mut bold = [0.0; 128];
        for c in 32u8..127 {
            let s = (c as char).to_string();
            regular[c as usize] = measure(false, false, &s);
            bold[c as usize] = measure(true, false, &s);
        }
        Metrics {
            regular,
            bold,
            mono: measure(false, true, "M"),
        }
    }

    /// A fixed table for tests: every glyph is half the size wide.
    #[cfg(test)]
    pub fn flat() -> Metrics {
        Metrics {
            regular: [BODY * 0.5; 128],
            bold: [BODY * 0.5; 128],
            mono: CODE * 0.6,
        }
    }

    fn char_width(&self, c: char, style: Style, size: f32) -> f32 {
        if style.code {
            return self.mono * (size / CODE) * if c as u32 >= 0x2e80 { 2.0 } else { 1.0 };
        }
        let table = if style.bold {
            &self.bold
        } else {
            &self.regular
        };
        let scale = size / BODY;
        match c as u32 {
            0..=127 => table[c as usize] * scale,
            0x2e80.. => size,
            _ => 0.6 * size,
        }
    }

    fn text_width(&self, text: &str, style: Style, size: f32) -> f32 {
        text.chars().map(|c| self.char_width(c, style, size)).sum()
    }
}

/// Adds `text` to the last segment when the style matches, else starts a new one.
fn push_seg(line: &mut Vec<Seg>, text: &str, style: Style, link: Option<u32>) {
    if let Some(last) = line.last_mut()
        && last.style == style
        && last.link == link
    {
        last.text.push_str(text);
        return;
    }
    line.push(Seg {
        text: text.to_string(),
        style,
        link,
    });
}

/// Greedy word wrap of `spans` into lines at most `width` wide.
pub fn wrap(spans: &[Span], width: f32, size: f32, metrics: &Metrics) -> Vec<Vec<Seg>> {
    let mut lines: Vec<Vec<Seg>> = Vec::new();
    let mut line: Vec<Seg> = Vec::new();
    let mut used = 0.0f32;
    for span in spans {
        let style = span.style;
        let mut rest = span.text.as_str();
        while !rest.is_empty() {
            // A token is a run of spaces or a run of other characters.
            let space = rest.starts_with(' ');
            let end = rest
                .find(|c: char| (c == ' ') != space)
                .unwrap_or(rest.len());
            let (token, tail) = rest.split_at(end);
            rest = tail;
            let token_width = if space {
                metrics.char_width(' ', style, size)
            } else {
                metrics.text_width(token, style, size)
            };
            if space {
                if !line.is_empty() {
                    push_seg(&mut line, " ", style, span.link);
                    used += token_width;
                }
                continue;
            }
            if used + token_width > width && !line.is_empty() {
                trim_end(&mut line);
                lines.push(std::mem::take(&mut line));
                used = 0.0;
            }
            push_seg(&mut line, token, style, span.link);
            used += token_width;
        }
    }
    trim_end(&mut line);
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

fn trim_end(line: &mut Vec<Seg>) {
    while let Some(last) = line.last_mut() {
        let trimmed = last.text.trim_end_matches(' ').len();
        last.text.truncate(trimmed);
        if last.text.is_empty() {
            line.pop();
        } else {
            break;
        }
    }
}

fn heading_size(level: u8) -> f32 {
    match level {
        1 => 22.0,
        2 => 19.0,
        3 => 16.0,
        _ => BODY,
    }
}

/// Lays `doc` out for rows `width` px wide.
pub fn layout(doc: &Doc, width: f32, metrics: &Metrics) -> Vec<Row> {
    let avail = ((width - 2.0 * PAD) * FILL).max(120.0);
    let mut rows: Vec<Row> = Vec::new();
    let mut previous_item = false;
    for block in &doc.blocks {
        let is_item = matches!(block, Block::Item { .. });
        if !rows.is_empty() && !(is_item && previous_item) {
            rows.push(Row::Gap);
        }
        previous_item = is_item;
        match block {
            Block::Heading(level, spans) => {
                let size = heading_size(*level);
                let spans: Vec<Span> = spans
                    .iter()
                    .map(|s| Span {
                        style: Style {
                            bold: true,
                            ..s.style
                        },
                        ..s.clone()
                    })
                    .collect();
                for segs in wrap(&spans, avail, size, metrics) {
                    rows.push(Row::Text {
                        indent: 0.0,
                        size,
                        heading: true,
                        quote: false,
                        marker: None,
                        segs,
                    });
                }
            }
            Block::Paragraph(spans) => {
                for segs in wrap(spans, avail, BODY, metrics) {
                    rows.push(text_row(0.0, false, None, segs));
                }
            }
            Block::Item {
                depth,
                marker,
                spans,
            } => {
                let indent = 12.0 + f32::from(*depth) * 24.0;
                let text_w = (avail - indent - 22.0).max(80.0);
                for (n, segs) in wrap(spans, text_w, BODY, metrics).into_iter().enumerate() {
                    let marker = (n == 0).then(|| marker.clone());
                    rows.push(text_row(indent, false, marker, segs));
                }
            }
            Block::Quote(depth, spans) => {
                let indent = 12.0 + f32::from(*depth) * 16.0;
                for segs in wrap(spans, (avail - indent - 8.0).max(80.0), BODY, metrics) {
                    rows.push(text_row(indent, true, None, segs));
                }
            }
            Block::Code { lines, .. } => {
                let count = lines.len().max(1);
                for (n, pieces) in lines.iter().enumerate() {
                    let edge = match (n == 0, n + 1 == count) {
                        (true, true) => Edge::Only,
                        (true, false) => Edge::First,
                        (false, true) => Edge::Last,
                        _ => Edge::Middle,
                    };
                    rows.push(Row::Code {
                        pieces: pieces.clone(),
                        edge,
                    });
                }
                if lines.is_empty() {
                    rows.push(Row::Code {
                        pieces: Vec::new(),
                        edge: Edge::Only,
                    });
                }
            }
            Block::Table {
                aligns,
                header,
                rows: body,
            } => {
                let mut widths = vec![0.0f32; header.len()];
                let cell_segs = |cell: &Vec<Span>, bold: bool| -> Vec<Seg> {
                    cell.iter()
                        .map(|s| Seg {
                            text: s.text.clone(),
                            style: Style {
                                bold: bold || s.style.bold,
                                ..s.style
                            },
                            link: s.link,
                        })
                        .collect()
                };
                let width_of = |segs: &[Seg]| -> f32 {
                    segs.iter()
                        .map(|s| metrics.text_width(&s.text, s.style, BODY))
                        .sum()
                };
                let head: Vec<Vec<Seg>> = header.iter().map(|c| cell_segs(c, true)).collect();
                let body: Vec<Vec<Vec<Seg>>> = body
                    .iter()
                    .map(|r| r.iter().map(|c| cell_segs(c, false)).collect())
                    .collect();
                for (n, w) in widths.iter_mut().enumerate() {
                    let widest = std::iter::once(head.get(n))
                        .chain(body.iter().map(|r| r.get(n)))
                        .flatten()
                        .map(|c| width_of(c))
                        .fold(0.0, f32::max);
                    *w = (widest + 24.0).clamp(56.0, 280.0);
                }
                rows.push(Row::Table {
                    cells: head,
                    widths: widths.clone(),
                    aligns: aligns.clone(),
                    header: true,
                });
                for cells in body {
                    rows.push(Row::Table {
                        cells,
                        widths: widths.clone(),
                        aligns: aligns.clone(),
                        header: false,
                    });
                }
            }
            Block::Rule => rows.push(Row::Rule),
            Block::Image { strips } => {
                rows.extend(strips.iter().cloned().map(Row::Image));
            }
        }
    }
    rows
}

fn text_row(indent: f32, quote: bool, marker: Option<String>, segs: Vec<Seg>) -> Row {
    Row::Text {
        indent,
        size: BODY,
        heading: false,
        quote,
        marker,
        segs,
    }
}

/// The plain text of a row: what the `file-watch` scenario looks for on screen.
pub fn row_text(row: &Row) -> String {
    match row {
        Row::Text { segs, .. } => segs.iter().map(|s| s.text.as_str()).collect(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(text: &str) -> Doc {
        parse(text, Path::new("."), &AtomicBool::new(false), |_| {}).unwrap()
    }

    fn plain(text: &str) -> Vec<Span> {
        vec![Span {
            text: text.into(),
            style: Style::default(),
            link: None,
        }]
    }

    #[test]
    fn blocks_of_every_kind() {
        let d = doc(
            "# Title\n\nA **bold** and `code` and [a link](https://example.com).\n\n\
             - one\n  - nested\n- [x] done\n\n1. first\n2. second\n\n> quoted\n\n\
             | A | B |\n|:--|--:|\n| 1 | 2 |\n\n```rust\nlet x = 1;\n```\n\n---\n",
        );
        let kinds: Vec<&str> = d
            .blocks
            .iter()
            .map(|b| match b {
                Block::Heading(..) => "h",
                Block::Paragraph(_) => "p",
                Block::Item { .. } => "i",
                Block::Quote(..) => "q",
                Block::Code { .. } => "c",
                Block::Table { .. } => "t",
                Block::Rule => "r",
                Block::Image { .. } => "img",
            })
            .collect();
        assert_eq!(
            kinds,
            ["h", "p", "i", "i", "i", "i", "i", "q", "t", "c", "r"]
        );
        assert_eq!(d.links, ["https://example.com"]);
        let Block::Item { depth, marker, .. } = &d.blocks[3] else {
            panic!("nested item")
        };
        assert_eq!((*depth, marker.as_str()), (1, "\u{25e6}"));
        let Block::Item { marker, .. } = &d.blocks[4] else {
            panic!("task item")
        };
        assert_eq!(marker, "\u{2611}");
        let Block::Item { marker, .. } = &d.blocks[6] else {
            panic!("ordered item")
        };
        assert_eq!(marker, "2.");
    }

    #[test]
    fn code_is_colored_for_both_themes() {
        let d = doc("```rust\nfn main() {}\n```\n```nolang\nx\n```\n");
        let Block::Code { lines, .. } = &d.blocks[0] else {
            panic!("code")
        };
        assert!(
            lines[0].len() > 1,
            "keywords and punctuation are separate pieces"
        );
        assert!(lines[0].iter().any(|p| p.light != p.dark));
        assert_eq!(d.plain_langs, ["nolang"]);
    }

    #[test]
    fn missing_and_remote_images_become_text() {
        let d = doc("![gone](nope.png)\n\n![far](https://example.com/a.png)\n");
        assert_eq!(d.images, 0);
        let Block::Paragraph(spans) = &d.blocks[0] else {
            panic!("paragraph")
        };
        assert_eq!(spans[0].text, "[image: gone]");
    }

    #[test]
    fn wrapping_breaks_at_spaces_and_never_exceeds_the_width() {
        let m = Metrics::flat();
        let spans = plain("one two three four five six seven eight nine ten");
        // 14 * 0.5 = 7 px per character; 100 px is 14 characters.
        let lines = wrap(&spans, 100.0, BODY, &m);
        assert!(lines.len() > 2);
        for line in &lines {
            let text: String = line.iter().map(|s| s.text.as_str()).collect();
            assert!(text.chars().count() <= 14, "{text:?}");
            assert!(!text.ends_with(' ') && !text.starts_with(' '));
        }
        let joined: Vec<String> = lines
            .iter()
            .map(|l| l.iter().map(|s| s.text.as_str()).collect())
            .collect();
        assert_eq!(
            joined.join(" "),
            "one two three four five six seven eight nine ten"
        );
        // A word wider than the line stays whole on a line of its own.
        let long = wrap(&plain("a veryveryverylongword b"), 50.0, BODY, &m);
        assert_eq!(long.len(), 3);
    }

    #[test]
    fn wrapping_keeps_styles_and_links_across_lines() {
        let m = Metrics::flat();
        let spans = vec![
            Span {
                text: "plain ".into(),
                style: Style::default(),
                link: None,
            },
            Span {
                text: "linked words that wrap".into(),
                style: Style::default(),
                link: Some(0),
            },
        ];
        let lines = wrap(&spans, 90.0, BODY, &m);
        assert!(lines.len() >= 2);
        assert!(lines.iter().flatten().any(|s| s.link == Some(0)));
        assert!(lines[0].iter().any(|s| s.link.is_none()));
    }

    #[test]
    fn layout_gives_one_row_per_line_with_gaps_between_blocks() {
        let m = Metrics::flat();
        let d = doc("# H\n\npara\n\n- a\n- b\n\n```\nx\ny\n```\n");
        let rows = layout(&d, 600.0, &m);
        // heading, gap, paragraph, gap, item, item, gap, code, code
        let kinds: Vec<char> = rows
            .iter()
            .map(|r| match r {
                Row::Gap => 'g',
                Row::Text { heading: true, .. } => 'h',
                Row::Text {
                    marker: Some(_), ..
                } => 'i',
                Row::Text { .. } => 'p',
                Row::Code { .. } => 'c',
                _ => '?',
            })
            .collect();
        assert_eq!(kinds.iter().collect::<String>(), "hgpgiigcc");
        // Narrower text needs more rows.
        let narrow = layout(&doc(&"word ".repeat(200)), 200.0, &m);
        let wide = layout(&doc(&"word ".repeat(200)), 1200.0, &m);
        assert!(narrow.len() > wide.len());
    }

    #[test]
    fn top_level_counts_a_list_once() {
        let text = "# a\n\n- b\n  - c\n- d\n\n---\n\n> e\n\nf\n";
        let d = parse(text, Path::new("."), &AtomicBool::new(false), |_| {}).unwrap();
        assert_eq!(d.top_level, 5);
    }

    #[test]
    fn cancel_stops_the_parse() {
        let cancel = AtomicBool::new(true);
        assert!(parse("# a\n", Path::new("."), &cancel, |_| {}).is_err());
    }

    #[test]
    fn fixture_parses_with_images_when_present() {
        let Some(dir) = crate::editor::find_fixture(None, "files", "doc.md") else {
            return;
        };
        let text = std::fs::read_to_string(dir.join("doc.md")).unwrap();
        let d = parse(&text, &dir, &AtomicBool::new(false), |_| {}).unwrap();
        assert_eq!(d.top_level, 6430, "the count the other apps report");
        assert!(d.images > 0, "the three doc-img PNGs load");
        let rows = layout(&d, 900.0, &Metrics::flat());
        assert!(rows.len() > d.blocks.len());
    }
}
