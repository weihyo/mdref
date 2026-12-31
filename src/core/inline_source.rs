use comrak::nodes::{AstNode, LineColumn, NodeValue};

/// Reconstruct just the parser-reported node, with byte columns and checked
/// UTF-8 boundaries. Newlines are normalized only in this read-only view; edits
/// themselves remain within one original line.
pub(super) fn inline_source_text(
    lines: &[&str],
    sourcepos: &comrak::nodes::Sourcepos,
) -> Option<String> {
    let start = sourcepos.start.line.checked_sub(1)?;
    let start_col = sourcepos.start.column.checked_sub(1)?;
    let end_col = sourcepos.end.column;
    let covered = lines.get(start..sourcepos.end.line)?;
    let mut text = String::new();
    for (index, line) in covered.iter().enumerate() {
        let first = if index == 0 { start_col } else { 0 };
        let last = if index + 1 == covered.len() {
            end_col
        } else {
            line.len()
        };
        if index > 0 {
            text.push('\n');
        }
        text.push_str(line.get(first..last)?);
    }
    (!text.is_empty()).then_some(text)
}

/// A destination must match the parser's URL and extend to the end of this
/// particular link node (including its optional title). This excludes an
/// identical nested link, code span, or a different link on the next line.
#[derive(Debug, Clone, Copy)]
pub(super) enum DestinationStyle {
    Plain,
    Parenthesized,
    Angle,
}

#[derive(Debug)]
pub(super) struct InlineDestination<'a> {
    pub(super) marker: usize,
    pub(super) offset: usize,
    pub(super) old_pattern: &'a str,
    pub(super) style: DestinationStyle,
}

pub(super) fn inline_destination<'a>(
    node: &'a str,
    url: &str,
    title: &str,
) -> Option<InlineDestination<'a>> {
    if !node.starts_with('[') && !node.starts_with("![") {
        return None;
    }
    let mut result = None;
    for (marker, _) in node.match_indices("](") {
        let after_open = &node[marker + 2..];
        let destination = after_open.trim_start_matches([' ', '\t', '\n', '\r']);
        let start = node.len() - destination.len();
        let (old_pattern, tail, angle) = if let Some(rest) = destination.strip_prefix('<') {
            let Some(tail) = rest.strip_prefix(url).and_then(|s| s.strip_prefix('>')) else {
                continue;
            };
            (&destination[..url.len() + 2], tail, true)
        } else {
            let Some(tail) = destination.strip_prefix(url) else {
                continue;
            };
            (&destination[..url.len()], tail, false)
        };

        if !inline_tail_matches(after_open, tail, url, title) {
            continue;
        }

        let (offset, old_pattern, style) = if angle {
            (start, old_pattern, DestinationStyle::Angle)
        } else if start == marker + 2 && tail == ")" {
            // Preserve the existing preview pattern for simple inline links.
            (marker, &node[marker..], DestinationStyle::Parenthesized)
        } else {
            (start, old_pattern, DestinationStyle::Plain)
        };

        // Never guess between two possible destinations.
        if result.is_some() {
            return None;
        }
        result = Some(InlineDestination {
            marker,
            offset,
            old_pattern,
            style,
        });
    }
    result
}

/// Render the replacement without changing the source syntax or title.
pub(super) fn replacement_pattern(style: DestinationStyle, old_url: &str, new_url: &str) -> String {
    match style {
        DestinationStyle::Plain => new_url.to_string(),
        DestinationStyle::Parenthesized => format!("]({new_url})"),
        DestinationStyle::Angle => {
            let old_path = old_url.split_once('#').map_or(old_url, |(path, _)| path);
            let (new_path, fragment) = new_url
                .split_once('#')
                .map_or((new_url, None), |(path, anchor)| (path, Some(anchor)));
            // Angle-bracket links permit literal spaces. Preserve the existing
            // spelling style without decoding percent escapes in the fragment.
            let mut new_inner = if old_path.contains("%20") {
                new_path.to_string()
            } else {
                new_path.replace("%20", " ")
            };
            if let Some(fragment) = fragment {
                new_inner.push('#');
                new_inner.push_str(fragment);
            }
            format!("<{new_inner}>")
        }
    }
}

/// Recover a multiline link's end when the parser's reported end position is
/// truncated. A prefix must parse as exactly the original inline link/image,
/// not a label containing some other link with the same destination.
fn complete_inline_end(block: &str, url: &str, title: &str) -> Option<usize> {
    // Only consider prefixes after an actual inline-link delimiter.
    let first = block.find("](")?;
    for (offset, _) in block[first..].match_indices(')') {
        let end = first + offset + 1;
        let arena = comrak::Arena::new();
        let root = comrak::parse_document(&arena, &block[..end], &comrak::Options::default());
        let Some(paragraph) = root.first_child() else {
            continue;
        };
        let Some(node) = paragraph.first_child() else {
            continue;
        };
        if paragraph.next_sibling().is_some() || node.next_sibling().is_some() {
            continue;
        }
        let data = node.data.borrow();
        if let NodeValue::Link(link) | NodeValue::Image(link) = &data.value {
            return (link.url == url && link.title == title).then_some(end);
        }
    }
    None
}

fn inline_tail_matches(after_open: &str, tail: &str, url: &str, title: &str) -> bool {
    if title.is_empty() && tail.trim() == ")" {
        return true;
    }
    if !tail.starts_with(char::is_whitespace) {
        return false;
    }

    // For titled links, reuse the Markdown parser rather than implementing
    // another title grammar. The entire suffix must be one inline link.
    let arena = comrak::Arena::new();
    let source = format!("[link]({after_open}");
    let root = comrak::parse_document(&arena, &source, &comrak::Options::default());
    let Some(paragraph) = root.first_child() else {
        return false;
    };
    let Some(link) = paragraph.first_child() else {
        return false;
    };
    if paragraph.next_sibling().is_some() || link.next_sibling().is_some() {
        return false;
    }
    let data = link.data.borrow();
    matches!(&data.value, NodeValue::Link(link) if link.url == url && link.title == title)
}

/// Return the complete source text of a parser-recognized inline node.
pub(super) fn complete_inline_text(
    lines: &[&str],
    span: &comrak::nodes::Sourcepos,
    block_end: LineColumn,
    url: &str,
    title: &str,
) -> Option<String> {
    inline_source_text(lines, span)
        .filter(|text| inline_destination(text, url, title).is_some())
        .or_else(|| {
            let block_span = comrak::nodes::Sourcepos {
                start: span.start,
                end: block_end,
            };
            let block = inline_source_text(lines, &block_span)?;
            let end = complete_inline_end(&block, url, title)?;
            Some(block[..end].to_string())
        })
}

/// A read-only paragraph view without quote markers or list indentation.
/// Each line retains the byte offset of its original suffix; no source bytes
/// are rewritten here.
#[derive(Debug)]
pub(super) struct ContainerSource {
    pub(super) text: String,
    first_line: usize,
    prefixes: Vec<usize>,
}

impl ContainerSource {
    pub(super) fn new<'a>(node: &'a AstNode<'a>, lines: &[&str]) -> Option<Self> {
        let data = node.data.borrow();
        let span = data.sourcepos;
        if !matches!(data.value, NodeValue::Paragraph) || span.start.line == span.end.line {
            return None;
        }
        let mut depth = 0;
        let mut in_list = false;
        for ancestor in node.ancestors().skip(1) {
            match ancestor.data.borrow().value {
                NodeValue::BlockQuote => depth += 1,
                NodeValue::Document => {}
                NodeValue::List(_) | NodeValue::Item(_) => in_list = true,
                _ => return None,
            }
        }
        if depth == 0 && !in_list {
            return None;
        }
        let first_line = span.start.line.checked_sub(1)?;
        let covered = lines.get(first_line..span.end.line)?;
        let mut text = String::new();
        let mut prefixes = Vec::with_capacity(covered.len());
        for (index, line) in covered.iter().enumerate() {
            let prefix = if index == 0 {
                span.start.column.checked_sub(1)?
            } else {
                let markers = quote_prefix_len(line, depth, in_list);
                let rest = line.get(markers..)?.trim_start_matches([' ', '\t']);
                line.len() - rest.len()
            };
            let end = if index + 1 == covered.len() {
                span.end.column
            } else {
                line.len()
            };
            if index > 0 {
                text.push('\n');
            }
            text.push_str(line.get(prefix..end)?);
            prefixes.push(prefix);
        }
        Some(Self {
            text,
            first_line,
            prefixes,
        })
    }

    pub(super) fn position(&self, position: LineColumn) -> Option<LineColumn> {
        let index = position.line.checked_sub(1)?;
        Some(LineColumn {
            line: self.first_line.checked_add(position.line)?,
            column: self.prefixes.get(index)?.checked_add(position.column)?,
        })
    }
}

fn quote_prefix_len(line: &str, depth: usize, in_list: bool) -> usize {
    let mut offset = 0;
    for _ in 0..depth {
        let rest = &line[offset..];
        // List padding can precede or separate quote markers, and tabs need
        // not correspond to one display column. Keep byte offsets here; the
        // caller validates the entire reconstructed inline tree before use.
        let spaces = rest
            .bytes()
            .take_while(|&byte| byte == b' ' || (in_list && byte == b'\t'))
            .count();
        if (!in_list && spaces > 3) || rest.as_bytes().get(spaces) != Some(&b'>') {
            // Lazy continuation: missing markers are content, not a prefix.
            break;
        }
        offset += spaces + 1;
        if matches!(line.as_bytes().get(offset), Some(b' ' | b'\t')) {
            offset += 1;
        }
    }
    offset
}
