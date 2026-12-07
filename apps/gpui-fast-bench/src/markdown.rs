//! Markdown as rich text. `pulldown-cmark` turns the text into events; `parse_markdown` folds them
//! into a tree of blocks (headings, paragraphs with styled runs and links, lists, tables,
//! quotes, code blocks highlighted with `syntect`, images) that `render_block` draws with
//! GPUI's `StyledText` and `InteractiveText`. GPUI 0.2.2 ships no Markdown widget.
//!
//! Parsing is streaming: the blocks are handed out in batches, so the first screen can be drawn
//! while the rest of a 1 MB document is still being parsed and highlighted.

use std::cell::Cell;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{
    AnyElement, FontStyle, FontWeight, Hsla, InteractiveText, ObjectFit, Rgba, SharedString,
    StrikethroughStyle, StyledImage as _, StyledText, TextRun, UnderlineStyle, div, img,
    prelude::*, px,
};
use pulldown_cmark::{Alignment, CodeBlockKind, Event, Options, Parser, Tag, TagEnd};

use crate::fonts::Fonts;
use crate::highlight::{DualRuns, highlight_code};
use crate::theme::Theme;

/// Top-level blocks per batch handed to the UI.
pub const BATCH_BLOCKS: usize = 200;
/// Images are drawn in a square of this size.
const IMAGE_SIZE: f32 = 128.0;

/// Style of one stretch of text.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct InlineRun {
    pub len: usize,
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    pub link: bool,
}

/// Text with styled runs; `links` are byte ranges of `text` with their target.
#[derive(Clone, Default, Debug)]
pub struct Inline {
    pub text: SharedString,
    pub runs: Vec<InlineRun>,
    pub links: Vec<(Range<usize>, String)>,
}

#[derive(Clone, Debug)]
pub struct CodeLine {
    pub text: SharedString,
    pub runs: DualRuns,
}

#[derive(Clone, Debug)]
pub struct Item {
    /// `Some(checked)` for a task list item.
    pub task: Option<bool>,
    pub blocks: Vec<Block>,
}

#[derive(Clone, Debug)]
pub enum Block {
    Heading(u8, Inline),
    Paragraph(Inline),
    Code(Vec<CodeLine>),
    Quote(Vec<Block>),
    List {
        start: Option<u64>,
        items: Vec<Item>,
    },
    Table {
        aligns: Vec<Alignment>,
        head: Vec<Inline>,
        rows: Vec<Vec<Inline>>,
    },
    Rule,
    /// A local image (`path`) or one that is not on disk (`None`: only the description shows).
    Image {
        path: Option<PathBuf>,
        alt: SharedString,
    },
}

impl Block {
    /// The text of the block without styling (tests).
    #[cfg(test)]
    pub fn plain_text(&self) -> String {
        match self {
            Block::Heading(_, inline) | Block::Paragraph(inline) => inline.text.to_string(),
            Block::Code(lines) => lines
                .iter()
                .map(|line| line.text.as_ref())
                .collect::<Vec<_>>()
                .join("\n"),
            Block::Quote(blocks) => blocks
                .iter()
                .map(Block::plain_text)
                .collect::<Vec<_>>()
                .join("\n"),
            Block::List { items, .. } => items
                .iter()
                .flat_map(|item| item.blocks.iter().map(Block::plain_text))
                .collect::<Vec<_>>()
                .join("\n"),
            Block::Table { head, rows, .. } => head
                .iter()
                .chain(rows.iter().flatten())
                .map(|cell| cell.text.to_string())
                .collect::<Vec<_>>()
                .join(" | "),
            Block::Rule => String::new(),
            Block::Image { alt, .. } => alt.to_string(),
        }
    }
}

#[derive(Default)]
struct InlineBuilder {
    text: String,
    runs: Vec<InlineRun>,
    links: Vec<(Range<usize>, String)>,
    bold: u32,
    italic: u32,
    strike: u32,
    link: Option<(usize, String)>,
    /// `(target, description)` of the image being read; its text is the description.
    image: Option<(String, String)>,
    images: Vec<(String, String)>,
}

impl InlineBuilder {
    fn push(&mut self, text: &str, code: bool) {
        if text.is_empty() {
            return;
        }
        if let Some((_, alt)) = &mut self.image {
            alt.push_str(text);
            return;
        }
        let run = InlineRun {
            len: text.len(),
            bold: self.bold > 0,
            italic: self.italic > 0,
            strike: self.strike > 0,
            code,
            link: self.link.is_some(),
        };
        match self.runs.last_mut() {
            Some(last) if InlineRun { len: 0, ..*last } == InlineRun { len: 0, ..run } => {
                last.len += run.len
            }
            _ => self.runs.push(run),
        }
        self.text.push_str(text);
    }

    fn finish(self) -> (Inline, Vec<(String, String)>) {
        (
            Inline {
                text: self.text.into(),
                runs: self.runs,
                links: self.links,
            },
            self.images,
        )
    }
}

/// Events with the end offset of the last one read (for progress).
struct Events<'a> {
    inner: std::iter::Peekable<pulldown_cmark::OffsetIter<'a>>,
    pos: usize,
}

impl<'a> Events<'a> {
    fn next(&mut self) -> Option<Event<'a>> {
        let (event, range) = self.inner.next()?;
        self.pos = range.end;
        Some(event)
    }

    fn peek(&mut self) -> Option<&Event<'a>> {
        self.inner.peek().map(|(event, _)| event)
    }
}

struct Context<'a> {
    base: &'a Path,
}

/// Events that belong to the text of a paragraph, as opposed to block starts and ends.
fn is_inline(event: &Event) -> bool {
    matches!(
        event,
        Event::Text(_)
            | Event::Code(_)
            | Event::Html(_)
            | Event::InlineHtml(_)
            | Event::SoftBreak
            | Event::HardBreak
            | Event::FootnoteReference(_)
            | Event::InlineMath(_)
            | Event::DisplayMath(_)
            | Event::Start(
                Tag::Emphasis
                    | Tag::Strong
                    | Tag::Strikethrough
                    | Tag::Link { .. }
                    | Tag::Image { .. }
            )
            | Event::End(
                TagEnd::Emphasis
                    | TagEnd::Strong
                    | TagEnd::Strikethrough
                    | TagEnd::Link
                    | TagEnd::Image
            )
    )
}

/// Reads inline events up to the first one that is not inline text (a block start or end).
fn inline(events: &mut Events) -> (Inline, Vec<(String, String)>) {
    let mut out = InlineBuilder::default();
    while events.peek().is_some_and(is_inline) {
        match events.next() {
            Some(Event::Text(text)) => out.push(&text, false),
            Some(Event::Code(text)) => out.push(&text, true),
            Some(Event::Html(text) | Event::InlineHtml(text)) => out.push(&text, false),
            Some(Event::InlineMath(text) | Event::DisplayMath(text)) => out.push(&text, true),
            Some(Event::FootnoteReference(label)) => out.push(&format!("[{label}]"), false),
            Some(Event::SoftBreak) => out.push(" ", false),
            Some(Event::HardBreak) => out.push("\n", false),
            Some(Event::Start(Tag::Emphasis)) => out.italic += 1,
            Some(Event::Start(Tag::Strong)) => out.bold += 1,
            Some(Event::Start(Tag::Strikethrough)) => out.strike += 1,
            Some(Event::Start(Tag::Link { dest_url, .. })) => {
                out.link = Some((out.text.len(), dest_url.to_string()))
            }
            Some(Event::Start(Tag::Image { dest_url, .. })) => {
                out.image = Some((dest_url.to_string(), String::new()))
            }
            Some(Event::End(TagEnd::Emphasis)) => out.italic = out.italic.saturating_sub(1),
            Some(Event::End(TagEnd::Strong)) => out.bold = out.bold.saturating_sub(1),
            Some(Event::End(TagEnd::Strikethrough)) => out.strike = out.strike.saturating_sub(1),
            Some(Event::End(TagEnd::Link)) => {
                if let Some((start, url)) = out.link.take()
                    && start < out.text.len()
                {
                    out.links.push((start..out.text.len(), url));
                }
            }
            Some(Event::End(TagEnd::Image)) => {
                if let Some(image) = out.image.take() {
                    out.images.push(image);
                }
            }
            _ => {}
        }
    }
    out.finish()
}

fn image_block(target: &str, alt: String, context: &Context) -> Block {
    let remote = target.contains("://");
    Block::Image {
        path: (!remote).then(|| context.base.join(target)),
        alt: alt.into(),
    }
}

/// Pushes the paragraph and the images that were inside it.
fn push_paragraph(
    out: &mut Vec<Block>,
    heading: Option<u8>,
    text: Inline,
    images: Vec<(String, String)>,
    context: &Context,
) {
    if !text.text.is_empty() {
        out.push(match heading {
            Some(level) => Block::Heading(level, text),
            None => Block::Paragraph(text),
        });
    }
    for (target, alt) in images {
        out.push(image_block(&target, alt, context));
    }
}

fn table_cells(events: &mut Events, end: TagEnd) -> Vec<Inline> {
    let mut cells = Vec::new();
    while let Some(event) = events.next() {
        match event {
            Event::Start(Tag::TableCell) => {
                cells.push(inline(events).0);
                events.next(); // End(TableCell)
            }
            Event::End(tag) if tag == end => break,
            _ => {}
        }
    }
    cells
}

/// One block, or the end of the enclosing container. Returns false at an `End` event or at the
/// end of the text (the `End` is left for the caller).
fn block(events: &mut Events, context: &Context, out: &mut Vec<Block>) -> bool {
    match events.peek() {
        None | Some(Event::End(_)) => return false,
        Some(Event::Rule) => {
            events.next();
            out.push(Block::Rule);
        }
        Some(Event::Start(_)) => {
            let Some(Event::Start(tag)) = events.next() else {
                return true;
            };
            match tag {
                Tag::Paragraph => {
                    let (text, images) = inline(events);
                    events.next();
                    push_paragraph(out, None, text, images, context);
                }
                Tag::Heading { level, .. } => {
                    let (text, images) = inline(events);
                    events.next();
                    push_paragraph(out, Some(level as u8), text, images, context);
                }
                Tag::BlockQuote(_) => {
                    let mut children = Vec::new();
                    while block(events, context, &mut children) {}
                    events.next();
                    out.push(Block::Quote(children));
                }
                Tag::CodeBlock(kind) => {
                    let language = match kind {
                        CodeBlockKind::Fenced(info) => info
                            .split(|c: char| c.is_whitespace() || c == ',')
                            .next()
                            .unwrap_or("")
                            .to_string(),
                        CodeBlockKind::Indented => String::new(),
                    };
                    let mut code = String::new();
                    while let Some(Event::Text(text)) = events.peek().cloned() {
                        events.next();
                        code.push_str(&text);
                    }
                    events.next(); // End(CodeBlock)
                    out.push(Block::Code(
                        highlight_code(&language, code.trim_end_matches('\n'))
                            .into_iter()
                            .map(|(text, runs)| CodeLine {
                                text: text.into(),
                                runs,
                            })
                            .collect(),
                    ));
                }
                Tag::List(start) => {
                    let mut items = Vec::new();
                    while let Some(Event::Start(Tag::Item)) = events.peek() {
                        events.next();
                        let task = match events.peek() {
                            Some(Event::TaskListMarker(checked)) => {
                                let checked = *checked;
                                events.next();
                                Some(checked)
                            }
                            _ => None,
                        };
                        let mut blocks = Vec::new();
                        while block(events, context, &mut blocks) {}
                        events.next(); // End(Item)
                        items.push(Item { task, blocks });
                    }
                    events.next(); // End(List)
                    out.push(Block::List { start, items });
                }
                Tag::Table(aligns) => {
                    let mut head = Vec::new();
                    let mut rows = Vec::new();
                    while let Some(event) = events.next() {
                        match event {
                            Event::Start(Tag::TableHead) => {
                                head = table_cells(events, TagEnd::TableHead)
                            }
                            Event::Start(Tag::TableRow) => {
                                rows.push(table_cells(events, TagEnd::TableRow))
                            }
                            Event::End(TagEnd::Table) => break,
                            _ => {}
                        }
                    }
                    out.push(Block::Table { aligns, head, rows });
                }
                Tag::HtmlBlock => {
                    let mut html = String::new();
                    while let Some(event) = events.next() {
                        match event {
                            Event::Html(text) | Event::Text(text) => html.push_str(&text),
                            Event::End(TagEnd::HtmlBlock) => break,
                            _ => {}
                        }
                    }
                    let html = html.trim();
                    if !html.is_empty() {
                        out.push(Block::Paragraph(Inline {
                            text: html.to_string().into(),
                            runs: vec![InlineRun {
                                len: html.len(),
                                code: true,
                                ..Default::default()
                            }],
                            links: Vec::new(),
                        }));
                    }
                }
                // Anything else (metadata, definitions, footnotes) is skipped with its content.
                _ => skip_container(events),
            }
        }
        // Text outside a paragraph: the content of a tight list item.
        Some(_) => {
            let (text, images) = inline(events);
            if text.text.is_empty() && images.is_empty() {
                events.next(); // an event with no block meaning
            }
            push_paragraph(out, None, text, images, context);
        }
    }
    true
}

fn skip_container(events: &mut Events) {
    let mut depth = 1;
    while let Some(event) = events.next() {
        match event {
            Event::Start(_) => depth += 1,
            Event::End(_) => {
                depth -= 1;
                if depth == 0 {
                    return;
                }
            }
            _ => {}
        }
    }
}

/// Parses `text` and calls `emit(blocks, progress)` with every `BATCH_BLOCKS` top-level blocks
/// and once more for the rest. Relative image paths resolve against `base`. Returns false when
/// `cancel` was set.
pub fn parse_markdown(
    text: &str,
    base: &Path,
    cancel: &AtomicBool,
    emit: &mut dyn FnMut(Vec<Block>, f32),
) -> bool {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES;
    let mut events = Events {
        inner: Parser::new_ext(text, options).into_offset_iter().peekable(),
        pos: 0,
    };
    let context = Context { base };
    let mut batch = Vec::new();
    loop {
        if cancel.load(Ordering::Relaxed) {
            return false;
        }
        // A stray `End` at the top level cannot happen in well-formed events; skip it anyway.
        if matches!(events.peek(), Some(Event::End(_))) {
            events.next();
            continue;
        }
        if !block(&mut events, &context, &mut batch) {
            break;
        }
        if batch.len() >= BATCH_BLOCKS {
            let progress = events.pos as f32 / text.len().max(1) as f32;
            emit(std::mem::take(&mut batch), progress);
        }
    }
    emit(batch, 1.0);
    true
}

/// What the renderer needs besides the block.
#[derive(Clone)]
pub struct Style {
    pub theme: Theme,
    pub fonts: Fonts,
    pub dark: bool,
}

fn hsla(color: Rgba) -> Hsla {
    color.into()
}

fn inline_element(
    inline: &Inline,
    style: &Style,
    weight: FontWeight,
    id: &Cell<usize>,
) -> AnyElement {
    let theme = style.theme;
    let runs: Vec<TextRun> = inline
        .runs
        .iter()
        .map(|run| TextRun {
            len: run.len,
            font: gpui::Font {
                family: if run.code {
                    style.fonts.mono.clone()
                } else {
                    style.fonts.sans.clone()
                },
                features: Default::default(),
                fallbacks: None,
                weight: if run.bold { FontWeight::BOLD } else { weight },
                style: if run.italic {
                    FontStyle::Italic
                } else {
                    FontStyle::Normal
                },
            },
            color: hsla(if run.link { theme.accent } else { theme.text }),
            background_color: run.code.then(|| hsla(theme.surface_alt)),
            underline: run.link.then(|| UnderlineStyle {
                thickness: px(1.0),
                color: None,
                wavy: false,
            }),
            strikethrough: run.strike.then(|| StrikethroughStyle {
                thickness: px(1.0),
                color: None,
            }),
        })
        .collect();
    let text = StyledText::new(inline.text.clone()).with_runs(runs);
    if inline.links.is_empty() {
        return text.into_any_element();
    }
    let ranges: Vec<Range<usize>> = inline
        .links
        .iter()
        .map(|(range, _)| range.clone())
        .collect();
    let urls: Vec<String> = inline.links.iter().map(|(_, url)| url.clone()).collect();
    id.set(id.get() + 1);
    InteractiveText::new(("md-text", id.get()), text)
        .on_click(ranges, move |index, _, cx| cx.open_url(&urls[index]))
        .into_any_element()
}

fn code_line_element(line: &CodeLine, style: &Style) -> AnyElement {
    let theme = style.theme;
    if line.text.is_empty() {
        return div().h(px(theme.font_sm * 1.5)).into_any_element();
    }
    let font = gpui::Font {
        family: style.fonts.mono.clone(),
        features: Default::default(),
        fallbacks: None,
        weight: FontWeight::NORMAL,
        style: FontStyle::Normal,
    };
    let mut runs = Vec::new();
    let mut at = 0;
    let mut push = |len: usize, color: Rgba| {
        if len > 0 {
            runs.push(TextRun {
                len,
                font: font.clone(),
                color: hsla(color),
                background_color: None,
                underline: None,
                strikethrough: None,
            });
        }
    };
    for (range, dark, light) in &line.runs {
        push(range.start.saturating_sub(at), theme.text);
        push(
            range.end.saturating_sub(range.start.max(at)),
            if style.dark { *dark } else { *light },
        );
        at = at.max(range.end);
    }
    push(line.text.len().saturating_sub(at), theme.text);
    div()
        .h(px(theme.font_sm * 1.5))
        .whitespace_nowrap()
        .child(StyledText::new(line.text.clone()).with_runs(runs))
        .into_any_element()
}

/// Draws one block. `id` numbers the clickable texts inside the block.
pub fn render_block(block: &Block, style: &Style, id: &Cell<usize>) -> AnyElement {
    let theme = style.theme;
    let base = theme.font_md;
    match block {
        Block::Heading(level, text) => {
            let scale = match level {
                1 => 1.7,
                2 => 1.4,
                3 => 1.2,
                _ => 1.05,
            };
            div()
                .text_size(px(base * scale))
                .line_height(px(base * scale * 1.35))
                .child(inline_element(text, style, FontWeight::BOLD, id))
                .into_any_element()
        }
        Block::Paragraph(text) => div()
            .line_height(px(base * 1.5))
            .child(inline_element(text, style, FontWeight::NORMAL, id))
            .into_any_element(),
        Block::Code(lines) => div()
            .flex()
            .flex_col()
            .p(px(theme.spacing_sm))
            .rounded(px(theme.radius_md))
            .bg(theme.surface_alt)
            .overflow_hidden()
            .text_size(px(theme.font_sm))
            .children(lines.iter().map(|line| code_line_element(line, style)))
            .into_any_element(),
        Block::Quote(blocks) => div()
            .flex()
            .flex_col()
            .gap(px(theme.spacing_sm))
            .pl(px(theme.spacing_md))
            .border_l_2()
            .border_color(theme.border)
            .text_color(theme.text_muted)
            .children(blocks.iter().map(|block| render_block(block, style, id)))
            .into_any_element(),
        Block::List { start, items } => div()
            .flex()
            .flex_col()
            .gap(px(theme.spacing_xs))
            .children(items.iter().enumerate().map(|(index, item)| {
                let marker: SharedString = match (item.task, start) {
                    (Some(true), _) => "\u{2611}".into(),
                    (Some(false), _) => "\u{2610}".into(),
                    (None, Some(first)) => format!("{}.", first + index as u64).into(),
                    (None, None) => "\u{2022}".into(),
                };
                div()
                    .flex()
                    .gap(px(theme.spacing_sm))
                    .child(
                        div()
                            .w(px(24.0))
                            .flex_none()
                            .flex()
                            .justify_end()
                            .text_color(theme.text_muted)
                            .child(marker),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(theme.spacing_xs))
                            .children(
                                item.blocks
                                    .iter()
                                    .map(|block| render_block(block, style, id)),
                            ),
                    )
            }))
            .into_any_element(),
        Block::Table { aligns, head, rows } => {
            let row = |cells: &Vec<Inline>, header: bool, odd: bool, id: &Cell<usize>| {
                div()
                    .flex()
                    .border_b_1()
                    .border_color(theme.border)
                    .bg(if header {
                        theme.surface_alt
                    } else if odd {
                        theme.surface
                    } else {
                        theme.background
                    })
                    .children(cells.iter().enumerate().map(|(column, cell)| {
                        let cell_div = div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .px(px(theme.spacing_sm))
                            .py(px(theme.spacing_xs))
                            .child(inline_element(
                                cell,
                                style,
                                if header {
                                    FontWeight::BOLD
                                } else {
                                    FontWeight::NORMAL
                                },
                                id,
                            ));
                        match aligns.get(column) {
                            Some(Alignment::Right) => cell_div.justify_end(),
                            Some(Alignment::Center) => cell_div.justify_center(),
                            _ => cell_div,
                        }
                    }))
            };
            div()
                .flex()
                .flex_col()
                .border_1()
                .border_color(theme.border)
                .rounded(px(theme.radius_md))
                .overflow_hidden()
                .child(row(head, true, false, id))
                .children(
                    rows.iter()
                        .enumerate()
                        .map(|(index, cells)| row(cells, false, index % 2 == 1, id)),
                )
                .into_any_element()
        }
        Block::Rule => div()
            .h(px(1.0))
            .my(px(theme.spacing_sm))
            .bg(theme.border)
            .into_any_element(),
        Block::Image { path, alt } => {
            let picture = match path {
                Some(path) => div()
                    .size(px(IMAGE_SIZE))
                    .rounded(px(theme.radius_md))
                    .overflow_hidden()
                    .bg(theme.surface_alt)
                    .child(img(path.clone()).size_full().object_fit(ObjectFit::Contain))
                    .into_any_element(),
                None => div().into_any_element(),
            };
            div()
                .flex()
                .flex_col()
                .gap(px(theme.spacing_xs))
                .child(picture)
                .child(
                    div()
                        .text_size(px(theme.font_sm))
                        .text_color(theme.text_muted)
                        .child(alt.clone()),
                )
                .into_any_element()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Vec<Block> {
        let mut all = Vec::new();
        let cancel = AtomicBool::new(false);
        assert!(parse_markdown(
            text,
            Path::new("/docs"),
            &cancel,
            &mut |blocks, _| all.extend(blocks)
        ));
        all
    }

    #[test]
    fn headings_paragraphs_and_inline_styles() {
        let blocks =
            parse("# Title\n\nSome **bold** and *it* and `code` and [a link](https://x.test/p).\n");
        assert!(matches!(&blocks[0], Block::Heading(1, text) if text.text == "Title"));
        let Block::Paragraph(text) = &blocks[1] else {
            panic!("paragraph expected");
        };
        assert_eq!(text.text, "Some bold and it and code and a link.");
        assert!(text.runs.iter().any(|run| run.bold));
        assert!(text.runs.iter().any(|run| run.italic));
        assert!(text.runs.iter().any(|run| run.code));
        assert_eq!(
            text.runs.iter().map(|run| run.len).sum::<usize>(),
            text.text.len()
        );
        let (range, url) = &text.links[0];
        assert_eq!(&text.text[range.clone()], "a link");
        assert_eq!(url, "https://x.test/p");
    }

    #[test]
    fn nested_lists_tasks_and_ordered_starts() {
        let blocks = parse("- one\n  - inner\n- [x] done\n- [ ] todo\n\n3. a\n4. b\n");
        let Block::List { start, items } = &blocks[0] else {
            panic!("list expected");
        };
        assert_eq!((*start, items.len()), (None, 3));
        assert!(matches!(items[0].blocks[1], Block::List { .. }));
        assert_eq!((items[1].task, items[2].task), (Some(true), Some(false)));
        assert!(matches!(&blocks[1], Block::List { start: Some(3), items } if items.len() == 2));
    }

    #[test]
    fn tables_keep_alignment_and_cells() {
        let blocks = parse("| A | B |\n| :-- | --: |\n| 1 | 2 |\n| 3 | 4 |\n");
        let Block::Table { aligns, head, rows } = &blocks[0] else {
            panic!("table expected");
        };
        assert_eq!(aligns, &[Alignment::Left, Alignment::Right]);
        assert_eq!(head.len(), 2);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1][1].text, "4");
    }

    #[test]
    fn code_blocks_are_highlighted_and_images_resolve_against_the_document() {
        let blocks = parse(
            "```rust\nfn a() {}\n```\n\n![Fig](pic.png) text\n\n![Far](https://x.test/a.png)\n",
        );
        let Block::Code(lines) = &blocks[0] else {
            panic!("code expected");
        };
        assert_eq!(lines[0].text, "fn a() {}");
        assert!(!lines[0].runs.is_empty());
        let images: Vec<_> = blocks
            .iter()
            .filter_map(|block| match block {
                Block::Image { path, alt } => Some((path.clone(), alt.to_string())),
                _ => None,
            })
            .collect();
        assert_eq!(
            images[0],
            (Some(PathBuf::from("/docs/pic.png")), "Fig".into())
        );
        assert_eq!(images[1], (None, "Far".into()));
    }

    #[test]
    fn batches_are_emitted_and_a_cancel_stops_the_parse() {
        let text = "para\n\n".repeat(BATCH_BLOCKS * 2 + 5);
        let mut batches = Vec::new();
        let cancel = AtomicBool::new(false);
        parse_markdown(&text, Path::new("."), &cancel, &mut |blocks, progress| {
            batches.push((blocks.len(), progress))
        });
        assert_eq!(batches.len(), 3);
        assert_eq!(batches[0].0, BATCH_BLOCKS);
        assert_eq!(batches.last().map(|batch| batch.1), Some(1.0));
        assert!(batches[0].1 < batches[1].1);
        let cancelled = AtomicBool::new(true);
        assert!(!parse_markdown(
            &text,
            Path::new("."),
            &cancelled,
            &mut |_, _| {}
        ));
    }

    /// The fixture of scripts/file-fixtures.sh, when it was generated.
    #[test]
    fn the_fixture_document_has_images_tables_and_highlighted_code() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../results/tmp/files/doc.md");
        let Ok(text) = std::fs::read_to_string(&path) else {
            eprintln!("skipped: {} not generated", path.display());
            return;
        };
        let blocks = parse(&text);
        let first_image = blocks
            .iter()
            .position(|block| matches!(block, Block::Image { path: Some(_), .. }));
        eprintln!("blocks: {}, first image at {first_image:?}", blocks.len());
        assert!(first_image.is_some());
        assert!(
            blocks
                .iter()
                .any(|block| matches!(block, Block::Table { .. }))
        );
        assert!(blocks.iter().any(|block| matches!(block, Block::Code(lines) if lines.iter().any(|line| !line.runs.is_empty()))));
    }
}
