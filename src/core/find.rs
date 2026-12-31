use std::{
    collections::{BTreeSet, HashSet},
    fs,
    path::{Path, PathBuf},
};

use comrak::{
    Arena,
    nodes::{AstNode, LineColumn, NodeValue, Sourcepos},
    parse_document,
};
use rayon::prelude::*;

use super::{
    inline_source::{
        ContainerSource, DestinationStyle, complete_inline_text, inline_destination,
        inline_source_text,
    },
    progress::ProgressReporter,
    util::{
        collect_markdown_files, is_external_url, strip_anchor, strip_utf8_bom_prefix,
        url_decode_link,
    },
};
use crate::{Reference, Result};

// Move planning needs the complete inline node span. Keep it internal so
// discovery callers still receive the same opening line/column and public API.
#[derive(Debug)]
pub(super) struct LocatedReference {
    pub(super) reference: Reference,
    pub(super) inline: Option<InlineSource>,
}

#[derive(Debug)]
pub(super) struct InlineSource {
    pub(super) span: Sourcepos,
    pub(super) destination: Option<DestinationLocation>,
}

#[derive(Debug)]
pub(super) struct DestinationLocation {
    pub(super) position: LineColumn,
    pub(super) old_pattern: String,
    pub(super) style: DestinationStyle,
}

// Comrak 0.52 consumes line breaks inside an inline destination or title
// without advancing its logical line counter. Track those breaks in each block
// so the next link's virtual line/column maps back to its real source bytes.
fn physical_position(
    position: LineColumn,
    lines: &[&str],
    hidden_breaks: &BTreeSet<usize>,
) -> Option<LineColumn> {
    let mut line = position.line;
    for &hidden in hidden_breaks {
        if hidden >= line {
            break;
        }
        line += 1;
    }
    let mut column = position.column;
    loop {
        let text = lines.get(line.checked_sub(1)?)?;
        if column <= text.len() {
            return (column > 0).then_some(LineColumn { line, column });
        }
        if !hidden_breaks.contains(&line) {
            return None;
        }
        column = column.checked_sub(text.len() + 1)?;
        line += 1;
    }
}

fn inline_source<'a>(
    node: &'a AstNode<'a>,
    span: Sourcepos,
    url: &str,
    title: &str,
    lines: &[&str],
    hidden_breaks: &mut BTreeSet<usize>,
) -> Option<InlineSource> {
    let block_end = node
        .ancestors()
        .find_map(|ancestor| {
            let data = ancestor.data.borrow();
            data.value.block().then_some(data.sourcepos.end)
        })
        .unwrap_or(span.end);

    let start = physical_position(span.start, lines, hidden_breaks)?;
    let end = physical_position(span.end, lines, hidden_breaks).unwrap_or(start);
    let mut span = Sourcepos { start, end };

    let location = if !is_reference_style_link_in_lines(lines, &span)
        && let Some(text) = complete_inline_text(lines, &span, block_end, url, title)
        && let Some(destination) = inline_destination(&text, url, title)
    {
        // Only line breaks in the destination/title are hidden from
        // Comrak, not real soft breaks in the label.
        let mut line = start.line;
        for (index, byte) in text.bytes().enumerate() {
            if byte == b'\n' {
                if index > destination.marker {
                    hidden_breaks.insert(line);
                }
                line += 1;
            }
        }
        span.end = LineColumn {
            line,
            column: text
                .rsplit_once('\n')
                .map_or_else(|| start.column + text.len() - 1, |(_, last)| last.len()),
        };
        let prefix = &text[..destination.offset];
        let position = LineColumn {
            line: start.line + prefix.bytes().filter(|&b| b == b'\n').count(),
            column: prefix
                .rsplit_once('\n')
                .map_or_else(|| start.column + prefix.len(), |(_, last)| last.len() + 1),
        };
        Some(DestinationLocation {
            position,
            old_pattern: destination.old_pattern.to_string(),
            style: destination.style,
        })
    } else {
        None
    };

    Some(InlineSource {
        span,
        destination: location,
    })
}

/// Find all references to a given file within Markdown files in the specified root directory.
///
/// Returns a vector of [`Reference`]s containing the referencing file path, line number,
/// column number, and the link text.
///
/// # Progress
///
/// Callers report progress through a [`ProgressReporter`] trait object. Pass
/// [`crate::NoopProgress`] (as `&NoopProgress`) when progress updates are not needed.
/// The reporter is called with [`ProgressReporter::set_total`] once before scanning,
/// and with [`ProgressReporter::inc`] once per Markdown file as it is processed.
///
/// # Errors
/// Returns an error if the target cannot be resolved or a scanned file cannot be read.
pub fn find_references<P, B>(
    path: P,
    root_dir: B,
    progress: &dyn ProgressReporter,
) -> Result<Vec<Reference>>
where
    P: AsRef<Path>,
    B: AsRef<Path>,
{
    Ok(find_located_references(path, root_dir, progress)?
        .into_iter()
        .map(|located| located.reference)
        .collect())
}

pub(super) fn find_located_references<P, B>(
    path: P,
    root_dir: B,
    progress: &dyn ProgressReporter,
) -> Result<Vec<LocatedReference>>
where
    P: AsRef<Path>,
    B: AsRef<Path>,
{
    let canonical_path = path
        .as_ref()
        .canonicalize()
        .map_err(|e| crate::MdrefError::IoRead {
            path: path.as_ref().to_path_buf(),
            source: e,
        })?;
    let markdown_files = collect_markdown_files(root_dir.as_ref());

    progress.set_total(markdown_files.len() as u64);

    let results: Vec<Result<Vec<LocatedReference>>> = markdown_files
        .par_iter()
        .map(|path| {
            let content = fs::read_to_string(path).map_err(|e| crate::MdrefError::IoRead {
                path: path.clone(),
                source: e,
            })?;
            let refs = process_located_md_file(&content, path, Some(&canonical_path));
            progress.inc(1);
            Ok(refs)
        })
        .collect();

    let mut references = Vec::new();
    for result in results {
        references.extend(result?);
    }

    Ok(references)
}

/// Process a single Markdown file to find any file links.
///
/// # Errors
/// Returns an error if the Markdown file cannot be read as UTF-8.
pub fn find_links<P: AsRef<Path>>(filepath: P) -> Result<Vec<Reference>> {
    Ok(find_located_links(filepath)?
        .into_iter()
        .map(|located| located.reference)
        .collect())
}

pub(super) fn find_located_links<P: AsRef<Path>>(filepath: P) -> Result<Vec<LocatedReference>> {
    let filepath = filepath.as_ref();

    // Only markdown files are processed.
    if filepath.extension().and_then(|s| s.to_str()) != Some("md") {
        return Ok(Vec::new());
    }
    let content = fs::read_to_string(filepath).map_err(|e| crate::MdrefError::IoRead {
        path: filepath.to_path_buf(),
        source: e,
    })?;
    Ok(process_located_md_file(&content, filepath, None))
}

/// Process a single Markdown file's content to find links referencing the target file.
#[cfg(test)]
fn process_md_file(
    content: &str,
    file_path: &Path,
    target_canonical: Option<&Path>,
) -> Vec<Reference> {
    process_located_md_file(content, file_path, target_canonical)
        .into_iter()
        .map(|located| located.reference)
        .collect()
}

fn process_located_md_file(
    content: &str,
    file_path: &Path,
    target_canonical: Option<&Path>,
) -> Vec<LocatedReference> {
    // Use the same line endings for Comrak and the reconstructed inline
    // text, including inside titles. Edits still address original line bytes.
    let normalized = content
        .contains("\r\n")
        .then(|| content.replace("\r\n", "\n"));
    let content = normalized.as_deref().unwrap_or(content);
    let arena = Arena::new();
    let root = parse_document(&arena, content, &comrak::Options::default());
    let lines = content.lines().collect::<Vec<_>>();
    let ignored_lines = collect_ignored_reference_definition_lines(root, &lines);

    // Step 1: Collect link reference definitions from raw text.
    // These are not represented as AST nodes by comrak, so we scan raw text
    // but skip code blocks and definition-like text inside paragraphs.
    let ref_defs = parse_link_reference_definitions(content, &ignored_lines);

    // Step 2: Collect inline links from the AST, skipping those that are
    // reference-style links (their URL comes from a definition line).
    // We detect reference-style links by checking if the source text at the
    // node's position contains the `](` pattern (inline) vs `][` pattern (reference).
    let mut results = Vec::new();
    collect_links(
        root,
        file_path,
        target_canonical,
        &lines,
        &mut BTreeSet::new(),
        &mut results,
    );

    // Step 3: Add reference definitions as References.
    for (line_number, url, column) in &ref_defs {
        if process_link(file_path, target_canonical, url) {
            results.push(LocatedReference {
                reference: Reference::with_link_type(
                    file_path.to_path_buf(),
                    *line_number,
                    *column,
                    url.clone(),
                    crate::LinkType::ReferenceDefinition,
                ),
                inline: None,
            });
        }
    }

    results
}

/// Parse link reference definitions from raw Markdown text.
///
/// A link reference definition has the form:
///   `[label]: URL` or `[label]: <URL>` with optional title.
///
/// Returns a vector of `(line_number, url, column)` tuples.
/// `line_number` is 1-based. `column` is the 1-based column of the `[` character.
fn parse_link_reference_definitions(
    content: &str,
    ignored_lines: &HashSet<usize>,
) -> Vec<(usize, String, usize)> {
    let mut definitions = Vec::new();

    for (line_index, line) in content.lines().enumerate() {
        let line_number = line_index + 1;
        if ignored_lines.contains(&line_number) {
            continue;
        }

        let (line, bom_offset) = strip_utf8_bom_prefix(line);

        // Link reference definitions may have up to 3 leading spaces.
        let trimmed = line.trim_start();
        let leading_spaces = line.len() - trimmed.len();
        if leading_spaces > 3 {
            continue;
        }

        // Must start with `[label]:` pattern
        if !trimmed.starts_with('[') {
            continue;
        }

        // Find the closing `]` of the label
        let Some(label_end) = trimmed.find("]:") else {
            continue;
        };

        // Ensure the label is not empty
        let label = &trimmed[1..label_end];
        if label.is_empty() {
            continue;
        }

        // Extract the URL part after `]: `
        let after_colon = &trimmed[label_end + 2..];
        let after_colon = after_colon.trim_start();
        if after_colon.is_empty() {
            continue;
        }

        // Handle angle-bracket URLs: `<URL>`
        let url = if after_colon.starts_with('<') {
            match after_colon.find('>') {
                Some(end) => after_colon[1..end].to_string(),
                None => continue,
            }
        } else {
            // URL is the first non-whitespace token
            after_colon
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_string()
        };

        if url.is_empty() {
            continue;
        }

        // Column is 1-based, pointing to the `[` character
        let column = bom_offset + leading_spaces + 1;
        definitions.push((line_number, url, column));
    }

    definitions
}

fn collect_ignored_reference_definition_lines<'a>(
    root: &'a AstNode<'a>,
    lines: &[&str],
) -> HashSet<usize> {
    let mut ignored = HashSet::new();
    for node in root.descendants() {
        let data = node.data.borrow();
        let span = data.sourcepos;
        match data.value {
            NodeValue::CodeBlock(_) => ignored.extend(span.start.line..=span.end.line),
            NodeValue::Paragraph if span.start.line < span.end.line => {
                if let Some(first) = first_literal_definition(lines, span) {
                    ignored.extend(first..=span.end.line);
                }
            }
            _ => {}
        }
    }
    ignored
}

// Comrak keeps leading definitions in the paragraph's source span even
// after consuming them. A continuation like "[id]: url" is literal once
// any paragraph text precedes it, including inside a title or code span.
fn first_literal_definition(lines: &[&str], span: Sourcepos) -> Option<usize> {
    let mut start = span.start;
    for previous in span.start.line..span.end.line {
        let line = lines.get(previous)?;
        let trimmed = line.trim_start();
        if !trimmed.starts_with('[') || !trimmed.contains("]:") {
            continue;
        }
        let end = (previous, lines.get(previous.checked_sub(1)?)?.len()).into();
        let prefix = inline_source_text(lines, &Sourcepos { start, end })?;
        if !prefix.starts_with('[')
            || parse_document(&Arena::new(), &prefix, &comrak::Options::default())
                .first_child()
                .is_some()
        {
            return Some(previous + 1);
        }
        // A prefix containing only definitions produced no visible blocks.
        // Start at this candidate to avoid reparsing the same prefix.
        start = (previous + 1, line.len() - trimmed.len() + 1).into();
    }
    None
}

/// Recursively collect links from the AST.
///
/// For each `NodeValue::Link`, we check the original source text at the node's
/// position to determine whether it is an inline link (`[text](url)`) or a
/// reference-style link (`[text][ref]`).  Reference-style links are skipped
/// here because they will be reported from the definition line instead.
fn collect_links<'a>(
    node: &'a AstNode<'a>,
    file_path: &Path,
    target_canonical: Option<&Path>,
    lines: &[&str],
    hidden_breaks: &mut BTreeSet<usize>,
    results: &mut Vec<LocatedReference>,
) {
    if let Some(links) = collect_container_links(node, file_path, target_canonical, lines) {
        results.extend(links);
        return;
    }
    let data = node.data.borrow();
    // Block positions are absolute again; hidden breaks only affect siblings
    // and nested inlines in the same block.
    let mut block_breaks = BTreeSet::new();
    let hidden_breaks = if data.value.block() {
        &mut block_breaks
    } else {
        hidden_breaks
    };

    if let NodeValue::Link(destination) | NodeValue::Image(destination) = &data.value {
        let url = &destination.url;
        let inline = inline_source(
            node,
            data.sourcepos,
            url,
            &destination.title,
            lines,
            hidden_breaks,
        );
        let span = inline.as_ref().map_or(data.sourcepos, |source| source.span);
        let is_definition_use = inline.as_ref().is_some_and(|source| {
            source.destination.is_none() && is_reference_style_link_in_lines(lines, &span)
        });
        if !is_definition_use && process_link(file_path, target_canonical, url) {
            results.push(LocatedReference {
                reference: Reference::new(
                    file_path.to_path_buf(),
                    span.start.line,
                    span.start.column,
                    url.clone(),
                ),
                inline,
            });
        }
    }

    for child in node.children() {
        collect_links(
            child,
            file_path,
            target_canonical,
            lines,
            hidden_breaks,
            results,
        );
    }
}

fn collect_container_links<'a>(
    node: &'a AstNode<'a>,
    file_path: &Path,
    target_canonical: Option<&Path>,
    lines: &[&str],
) -> Option<Vec<LocatedReference>> {
    let source = ContainerSource::new(node, lines)?;
    let arena = Arena::new();
    let root = parse_document(&arena, &source.text, &comrak::Options::default());
    let paragraph = root.first_child()?;
    // Removing prefixes must preserve the complete inline tree, including
    // text, nesting, URL and title. Otherwise keep the original fail-closed
    // path (e.g. a reference use requiring definitions outside this block).
    if paragraph.next_sibling().is_some()
        || !node
            .descendants()
            .map(|n| (n.data.borrow().value.clone(), n.children().count()))
            .eq(paragraph
                .descendants()
                .map(|n| (n.data.borrow().value.clone(), n.children().count())))
    {
        return None;
    }
    let view_lines = source.text.lines().collect::<Vec<_>>();
    let mut located = Vec::new();
    collect_links(
        paragraph,
        file_path,
        target_canonical,
        &view_lines,
        &mut BTreeSet::new(),
        &mut located,
    );
    for entry in &mut located {
        let reference = &mut entry.reference;
        let start = source.position((reference.line, reference.column).into())?;
        reference.line = start.line;
        reference.column = start.column;
        if let Some(inline) = &mut entry.inline {
            inline.span.start = source.position(inline.span.start)?;
            inline.span.end = source.position(inline.span.end)?;
            if let Some(destination) = &mut inline.destination {
                destination.position = source.position(destination.position)?;
                let start = destination.position.column.checked_sub(1)?;
                let end = start.checked_add(destination.old_pattern.len())?;
                let original = lines.get(destination.position.line.checked_sub(1)?)?;
                if original.get(start..end) != Some(destination.old_pattern.as_str()) {
                    return None;
                }
            }
        }
    }
    Some(located)
}

/// Check whether an AST link node corresponds to a reference-style link
/// (e.g. `[text][ref]`) rather than an inline link (e.g. `[text](url)`).
///
/// We inspect the source text spanning the node's position. An inline link
/// always contains `](` between the text and URL, while a reference-style
/// link contains `][` instead.
#[cfg(test)]
fn is_reference_style_link(source_content: &str, sourcepos: &Sourcepos) -> bool {
    is_reference_style_link_in_lines(&source_content.lines().collect::<Vec<_>>(), sourcepos)
}

fn is_reference_style_link_in_lines(lines: &[&str], sourcepos: &Sourcepos) -> bool {
    // A truncated source span is not evidence of reference syntax. Require
    // the closing bracket and checked byte boundaries before skipping it.
    inline_source_text(lines, sourcepos)
        .is_some_and(|text| text.ends_with(']') && !text.contains("]("))
}

/// Determine whether a markdown link (found in `file_path`) refers to `target_canonical`.
///
/// - If `target_canonical` is `None`, this function returns `true` (used when simply collecting links).
/// - If `Some(target)`, the link is considered a match if:
///   - For files: the file name matches and the resolved path equals the target.
///   - For directories: the resolved path is inside the target directory.
///
/// Returns `true` when the checks succeed; otherwise `false`.
fn process_link(file_path: &Path, target_canonical: Option<&Path>, link: &str) -> bool {
    // External URLs (https://, http://, ftp://, etc.) are not local file paths
    // and should not be matched as file references.
    if is_external_url(link) {
        return false;
    }

    // Strip anchor from link for file path resolution
    let Some(link_without_anchor) = strip_anchor(link) else {
        return false;
    };

    // If no target specified, accept all links (used for collecting all links)
    let Some(target) = target_canonical else {
        return true;
    };

    // Keep the cheap filename check for literal paths. Encoded paths must
    // reach the decoder before their filesystem identity can be compared.
    if target.is_file() && !link_without_anchor.contains('%') {
        let link_path = Path::new(link_without_anchor);
        if link_path.file_name() != target.file_name() {
            return false;
        }
    }

    // Resolve and canonicalize the link path
    let Some(canonical_link) = resolve_and_canonicalize_link(file_path, link_without_anchor) else {
        return false;
    };

    // Match the link against the target
    match_link_to_target(&canonical_link, target)
}

/// Resolve a link path and canonicalize it.
///
/// Returns `None` if the link cannot be resolved or canonicalized.
fn resolve_and_canonicalize_link(base_file: &Path, link: &str) -> Option<PathBuf> {
    let link_path = Path::new(link);
    let resolved = resolve_link(base_file, link_path)?;
    resolved.canonicalize().ok()
}

/// Check if a canonicalized link matches the target path.
///
/// For files: the canonical path must match.
/// For directories: the link must resolve to a path inside the target directory.
fn match_link_to_target(canonical_link: &Path, target: &Path) -> bool {
    if target.is_file() {
        canonical_link == target
    } else {
        target.is_dir() && canonical_link.starts_with(target)
    }
}

/// Resolve a link relative to the base file path.
///
/// Handles both absolute and relative links.
/// For relative links, resolves them relative to the base file's parent directory.
/// Also handles URL-encoded characters in the link path (e.g., `%20` for space).
fn resolve_link(base_path: &Path, link_path: &Path) -> Option<PathBuf> {
    let decoded = link_path
        .to_str()
        .filter(|link| link.contains('%'))
        .map(url_decode_link);
    let link_path = decoded.as_deref().map_or(link_path, Path::new);
    if link_path.is_absolute() {
        return Some(link_path.to_path_buf());
    }

    let resolved = base_path.parent()?.join(link_path);

    if resolved.exists() {
        Some(resolved)
    } else {
        None
    }
}

#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    reason = "fixture and assertion failures must fail the test"
)]
mod tests {
    use rstest::rstest;
    use tempfile::TempDir;

    use super::*;
    use crate::test_utils::write_file;

    #[rstest]
    #[case::zero_start_line((0, 1), (1, 7))]
    #[case::zero_start_column((1, 0), (1, 7))]
    #[case::missing_start_line((3, 1), (3, 1))]
    #[case::missing_end_line((1, 1), (3, 1))]
    #[case::reversed_lines((2, 1), (1, 7))]
    #[case::reversed_columns((1, 7), (1, 3))]
    #[case::start_past_line((1, 20), (2, 9))]
    #[case::end_past_line((1, 1), (1, 20))]
    #[case::zero_end_column((1, 1), (1, 0))]
    #[case::start_inside_utf8((1, 2), (1, 7))]
    #[case::end_inside_utf8((1, 1), (1, 1))]
    #[case::multiline_end_inside_utf8((1, 1), (2, 1))]
    fn test_is_reference_style_link_invalid_span_returns_false(
        #[case] start: (usize, usize),
        #[case] end: (usize, usize),
    ) {
        let sourcepos = Sourcepos {
            start: start.into(),
            end: end.into(),
        };
        assert!(!is_reference_style_link("é[ref]\n🙂[ref]", &sourcepos));
    }

    #[rstest]
    #[case::label("- [other](\n  target.md\n  \"Title\") `code` *tail*")]
    #[case::title("- [one](\n  target.md\n  \"Other\") `code` *tail*")]
    #[case::code("- [one](\n  target.md\n  \"Title\") `other` *tail*")]
    #[case::nesting("- [one](\n  target.md\n  \"Title\") `code` **tail**")]
    fn test_collect_container_links_changed_inline_tree_is_rejected(#[case] changed: &str) {
        let original = "- [one](\n  target.md\n  \"Title\") `code` *tail*";
        let arena = Arena::new();
        let root = parse_document(&arena, original, &comrak::Options::default());
        let paragraph = root
            .descendants()
            .find(|node| matches!(node.data.borrow().value, NodeValue::Paragraph))
            .unwrap();
        let lines = original.lines().collect::<Vec<_>>();
        assert!(collect_container_links(paragraph, Path::new("source.md"), None, &lines).is_some());
        let changed_lines = changed.lines().collect::<Vec<_>>();
        assert!(ContainerSource::new(paragraph, &changed_lines).is_some());
        assert!(
            collect_container_links(paragraph, Path::new("source.md"), None, &changed_lines)
                .is_none()
        );
    }

    #[rstest]
    #[case::zero_start((0, 1), (2, 8))]
    #[case::start_inside_utf8((1, 4), (2, 8))]
    #[case::end_inside_utf8((1, 3), (2, 3))]
    #[case::missing_end((1, 3), (3, 8))]
    fn test_container_source_invalid_byte_span_is_rejected(
        #[case] start: (usize, usize),
        #[case] end: (usize, usize),
    ) {
        let original = "- 前🙂 [one](\n  目标.md)";
        let arena = Arena::new();
        let root = parse_document(&arena, original, &comrak::Options::default());
        let paragraph = root
            .descendants()
            .find(|node| matches!(node.data.borrow().value, NodeValue::Paragraph))
            .unwrap();
        paragraph.data.borrow_mut().sourcepos = Sourcepos {
            start: start.into(),
            end: end.into(),
        };
        assert!(ContainerSource::new(paragraph, &original.lines().collect::<Vec<_>>()).is_none());
    }

    // ============= resolve_link tests =============

    #[test]
    fn test_resolve_link_relative_existing_file() {
        let temp_dir = TempDir::new().unwrap();
        let base = temp_dir.path().join("base.md");
        let target = temp_dir.path().join("target.md");
        write_file(&base, "");
        write_file(&target, "");

        let result = resolve_link(&base, Path::new("target.md"));
        assert!(result.is_some());
        assert!(result.unwrap().ends_with("target.md"));
    }

    #[test]
    fn test_resolve_link_relative_nonexistent_file() {
        let temp_dir = TempDir::new().unwrap();
        let base = temp_dir.path().join("base.md");
        write_file(&base, "");

        let result = resolve_link(&base, Path::new("ghost.md"));
        assert!(result.is_none());
    }

    #[test]
    fn test_resolve_link_absolute_path() {
        let absolute = std::env::temp_dir().join("some_absolute_path.md");
        let result = resolve_link(Path::new("any/base.md"), &absolute);
        assert!(result.is_some());
        assert_eq!(result.unwrap(), absolute);
    }

    #[test]
    fn test_resolve_link_no_parent() {
        // A bare filename with no parent directory
        let result = resolve_link(Path::new(""), Path::new("target.md"));
        assert!(result.is_none());
    }

    #[test]
    fn test_resolve_link_nested_relative() {
        let temp_dir = TempDir::new().unwrap();
        let base = temp_dir.path().join("sub").join("base.md");
        let target = temp_dir.path().join("target.md");
        write_file(&base, "");
        write_file(&target, "");

        let result = resolve_link(&base, Path::new("../target.md"));
        assert!(result.is_some());
    }

    // ============= resolve_link with URL-encoded paths =============

    #[test]
    fn test_resolve_link_url_encoded_space() {
        // Test that %20 encoded spaces are decoded correctly
        let temp_dir = TempDir::new().unwrap();
        let base = temp_dir.path().join("base.md");
        let target = temp_dir.path().join("my file.md");
        write_file(&base, "");
        write_file(&target, "");

        // The link "my%20file.md" should resolve to "my file.md"
        let result = resolve_link(&base, Path::new("my%20file.md"));
        assert!(result.is_some(), "URL-encoded space should be decoded");
        assert!(result.unwrap().ends_with("my file.md"));
    }

    #[test]
    fn test_resolve_link_url_encoded_multiple_spaces() {
        // Test multiple encoded spaces in path
        let temp_dir = TempDir::new().unwrap();
        let base = temp_dir.path().join("base.md");
        let target = temp_dir.path().join("my document with spaces.md");
        write_file(&base, "");
        write_file(&target, "");

        let result = resolve_link(&base, Path::new("my%20document%20with%20spaces.md"));
        assert!(
            result.is_some(),
            "Multiple URL-encoded spaces should be decoded"
        );
        assert!(result.unwrap().ends_with("my document with spaces.md"));
    }

    #[test]
    fn test_resolve_link_url_encoded_in_subdirectory() {
        // Test encoded spaces in subdirectory path
        let temp_dir = TempDir::new().unwrap();
        let base = temp_dir.path().join("base.md");
        let subdir = temp_dir.path().join("my docs");
        let target = subdir.join("read me.md");
        write_file(&base, "");
        write_file(&target, "");

        let result = resolve_link(&base, Path::new("my%20docs/read%20me.md"));
        assert!(
            result.is_some(),
            "URL-encoded path with subdirectory should work"
        );
        assert!(result.unwrap().ends_with("read me.md"));
    }

    #[test]
    fn test_resolve_link_mixed_encoded_and_plain() {
        // Test path with both encoded and actual spaces
        let temp_dir = TempDir::new().unwrap();
        let base = temp_dir.path().join("base.md");
        let target = temp_dir.path().join("my file name.md");
        write_file(&base, "");
        write_file(&target, "");

        // Even if the link has a mix of %20 and actual spaces, it should resolve
        let result = resolve_link(&base, Path::new("my%20file name.md"));
        assert!(result.is_some(), "Mixed encoding should still work");
    }

    #[test]
    fn test_resolve_link_plain_space_in_link() {
        // Test link that already contains actual spaces (not encoded)
        let temp_dir = TempDir::new().unwrap();
        let base = temp_dir.path().join("base.md");
        let target = temp_dir.path().join("my file.md");
        write_file(&base, "");
        write_file(&target, "");

        // Link with actual space should work directly
        let result = resolve_link(&base, Path::new("my file.md"));
        assert!(result.is_some(), "Plain space in link should work");
        assert!(result.unwrap().ends_with("my file.md"));
    }

    #[test]
    fn test_resolve_link_plain_space_in_subdirectory() {
        // Test link with spaces in both directory and filename
        let temp_dir = TempDir::new().unwrap();
        let base = temp_dir.path().join("base.md");
        let subdir = temp_dir.path().join("my docs");
        let target = subdir.join("read me.md");
        write_file(&base, "");
        write_file(&target, "");

        // Link with spaces in path should work directly
        let result = resolve_link(&base, Path::new("my docs/read me.md"));
        assert!(result.is_some(), "Plain spaces in path should work");
        assert!(result.unwrap().ends_with("read me.md"));
    }

    // ============= match_link_to_target tests =============

    #[test]
    fn test_match_link_to_target_file_match() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("file.md");
        write_file(&file_path, "");

        let canonical = file_path.canonicalize().unwrap();
        assert!(match_link_to_target(&canonical, &canonical));
    }

    #[test]
    fn test_match_link_to_target_file_mismatch() {
        let temp_dir = TempDir::new().unwrap();
        let file_a = temp_dir.path().join("a.md");
        let file_b = temp_dir.path().join("b.md");
        write_file(&file_a, "");
        write_file(&file_b, "");

        let canonical_a = file_a.canonicalize().unwrap();
        let canonical_b = file_b.canonicalize().unwrap();
        assert!(!match_link_to_target(&canonical_a, &canonical_b));
    }

    #[test]
    fn test_match_link_to_target_directory() {
        let temp_dir = TempDir::new().unwrap();
        let sub_file = temp_dir.path().join("sub").join("file.md");
        write_file(&sub_file, "");

        let canonical_file = sub_file.canonicalize().unwrap();
        let canonical_dir = temp_dir.path().canonicalize().unwrap();
        assert!(match_link_to_target(&canonical_file, &canonical_dir));
    }

    #[test]
    fn test_match_link_to_target_outside_directory() {
        let temp_dir = TempDir::new().unwrap();
        let other_temp_dir = TempDir::new().unwrap();

        let inside = temp_dir.path().join("inside.md");
        let outside = other_temp_dir.path().join("outside.md");
        write_file(&inside, "");
        write_file(&outside, "");

        let canonical_outside = outside.canonicalize().unwrap();
        let canonical_dir = temp_dir.path().canonicalize().unwrap();
        assert!(!match_link_to_target(&canonical_outside, &canonical_dir));
    }

    // ============= process_link tests =============

    #[test]
    fn test_process_link_no_target_accepts_all() {
        assert!(process_link(Path::new("any.md"), None, "anything"));
        // Note: External URLs are filtered out even when no target specified
        assert!(!process_link(
            Path::new("any.md"),
            None,
            "https://example.com"
        ));
    }

    #[test]
    fn test_process_link_filename_mismatch_early_return() {
        let temp_dir = TempDir::new().unwrap();
        let target = temp_dir.path().join("target.md");
        write_file(&target, "");

        let canonical = target.canonicalize().unwrap();
        // Link has a different filename, should return false early
        assert!(!process_link(
            &temp_dir.path().join("base.md"),
            Some(&canonical),
            "other.md"
        ));
    }

    #[test]
    fn test_process_link_matching_link() {
        let temp_dir = TempDir::new().unwrap();
        let base = temp_dir.path().join("base.md");
        let target = temp_dir.path().join("target.md");
        write_file(&base, "");
        write_file(&target, "");

        let canonical = target.canonicalize().unwrap();
        assert!(process_link(&base, Some(&canonical), "target.md"));
    }

    #[test]
    fn test_process_link_unresolvable_link() {
        let temp_dir = TempDir::new().unwrap();
        let base = temp_dir.path().join("base.md");
        let target = temp_dir.path().join("target.md");
        write_file(&base, "");
        write_file(&target, "");

        let canonical = target.canonicalize().unwrap();
        // Link points to a file that doesn't exist
        assert!(!process_link(&base, Some(&canonical), "nonexistent.md"));
    }

    #[test]
    fn test_process_link_filters_external_url() {
        // External URLs should be filtered out regardless of target
        assert!(!process_link(
            Path::new("any.md"),
            None,
            "https://google.com"
        ));
        assert!(!process_link(
            Path::new("any.md"),
            None,
            "http://example.com"
        ));
        assert!(!process_link(
            Path::new("any.md"),
            None,
            "ftp://files.example.com/doc.md"
        ));
    }

    // ============= process_md_file tests =============

    #[test]
    fn test_process_md_file_no_links() {
        let content = "# Title\n\nJust plain text, no links here.";
        let results = process_md_file(content, Path::new("test.md"), None);
        assert!(results.is_empty());
    }

    #[test]
    fn test_process_md_file_collects_all_links() {
        let content = "[Link1](a.md)\n\n[Link2](b.md)\n\n![Image](c.png)";
        let results = process_md_file(content, Path::new("test.md"), None);
        assert_eq!(results.len(), 3);

        let link_texts: Vec<&str> = results.iter().map(|r| r.link_text.as_str()).collect();
        assert!(link_texts.contains(&"a.md"));
        assert!(link_texts.contains(&"b.md"));
        assert!(link_texts.contains(&"c.png"));
    }

    #[test]
    fn test_process_md_file_line_numbers() {
        let content = "[First](a.md)\n\n[Second](b.md)";
        let results = process_md_file(content, Path::new("test.md"), None);

        assert_eq!(results.len(), 2);
        assert_eq!(results[0].line, 1);
        assert_eq!(results[1].line, 3);
    }

    #[test]
    fn test_process_md_file_multiple_links_same_line() {
        let content = "[A](a.md) and [B](b.md) and [C](c.md)";
        let results = process_md_file(content, Path::new("test.md"), None);

        assert_eq!(results.len(), 3);
        // All on line 1
        assert!(results.iter().all(|r| r.line == 1));
        // Columns should be distinct
        let columns: Vec<usize> = results.iter().map(|r| r.column).collect();
        assert!(columns[0] < columns[1] && columns[1] < columns[2]);
    }

    #[test]
    fn test_process_md_file_image_links() {
        let content = "![Alt text](image.png)\n\n![Another](photo.jpg)";
        let results = process_md_file(content, Path::new("test.md"), None);

        assert_eq!(results.len(), 2);
        assert_eq!(results[0].link_text, "image.png");
        assert_eq!(results[1].link_text, "photo.jpg");
    }

    #[test]
    fn test_process_md_file_external_urls_filtered() {
        // External URLs should be filtered out and not included in results
        let content = "[Google](https://google.com)\n[GitHub](https://github.com)";
        let results = process_md_file(content, Path::new("test.md"), None);

        // External URLs are now filtered out
        assert!(results.is_empty(), "External URLs should be filtered out");
    }

    #[test]
    fn test_process_md_file_mixed_content() {
        let content = "# Title\n\nSome text [link](file.md) more text.\n\n> Quote with ![img](pic.png)\n\n- List item [ref](other.md)";
        let results = process_md_file(content, Path::new("test.md"), None);

        assert_eq!(results.len(), 3);
        let link_texts: Vec<&str> = results.iter().map(|r| r.link_text.as_str()).collect();
        assert!(link_texts.contains(&"file.md"));
        assert!(link_texts.contains(&"pic.png"));
        assert!(link_texts.contains(&"other.md"));
    }

    #[test]
    fn test_process_md_file_pure_anchor_filtered() {
        // Pure anchor links should be filtered out
        let content = "[Section](#section)\n[TOC](#table-of-contents)";
        let results = process_md_file(content, Path::new("test.md"), None);

        // Pure anchor links are filtered out
        assert!(
            results.is_empty(),
            "Pure anchor links should be filtered out"
        );
    }

    // ============= link reference definition tests =============

    #[test]
    fn test_process_md_file_link_reference_definition() {
        // Link reference definitions should be collected
        let content = "[text][ref]\n\n[ref]: ./file.md";
        let results = process_md_file(content, Path::new("test.md"), None);

        assert!(
            !results.is_empty(),
            "Link reference definitions should produce results"
        );

        let link_texts: Vec<&str> = results.iter().map(|r| r.link_text.as_str()).collect();
        assert!(
            link_texts.contains(&"./file.md"),
            "Should contain the URL from the link reference definition. Got: {link_texts:?}"
        );
    }

    #[test]
    fn test_process_md_file_link_reference_definition_line_number() {
        // The reference should point to the definition line, not the usage line
        let content = "[text][ref]\n\n[ref]: ./file.md";
        let results = process_md_file(content, Path::new("test.md"), None);

        // We expect a reference pointing to the definition line (line 3)
        let def_refs: Vec<&Reference> = results
            .iter()
            .filter(|r| r.link_text == "./file.md")
            .collect();
        assert!(
            !def_refs.is_empty(),
            "Should find the link reference definition"
        );

        // The definition is on line 3
        let has_def_line = def_refs.iter().any(|r| r.line == 3);
        assert!(
            has_def_line,
            "Link reference definition should report the definition line (3). Got lines: {:?}",
            def_refs.iter().map(|r| r.line).collect::<Vec<_>>()
        );
    }

    #[test]
    fn test_process_md_file_multiple_link_reference_definitions() {
        let content = "[a][ref1]\n[b][ref2]\n\n[ref1]: ./first.md\n[ref2]: ./second.md";
        let results = process_md_file(content, Path::new("test.md"), None);

        let link_texts: Vec<&str> = results.iter().map(|r| r.link_text.as_str()).collect();
        assert!(
            link_texts.contains(&"./first.md"),
            "Should contain first ref definition. Got: {link_texts:?}"
        );
        assert!(
            link_texts.contains(&"./second.md"),
            "Should contain second ref definition. Got: {link_texts:?}"
        );
    }

    #[test]
    fn test_process_md_file_link_reference_definition_with_title() {
        // Link reference definitions can have optional titles
        let content = "[text][ref]\n\n[ref]: ./file.md \"Title\"";
        let results = process_md_file(content, Path::new("test.md"), None);

        let link_texts: Vec<&str> = results.iter().map(|r| r.link_text.as_str()).collect();
        assert!(
            link_texts.contains(&"./file.md"),
            "Should contain URL from definition with title. Got: {link_texts:?}"
        );
    }

    #[test]
    fn test_process_md_file_link_reference_definition_with_angle_brackets() {
        // Link reference definitions can use angle brackets around URL
        let content = "[text][ref]\n\n[ref]: <./file.md>";
        let results = process_md_file(content, Path::new("test.md"), None);

        let link_texts: Vec<&str> = results.iter().map(|r| r.link_text.as_str()).collect();
        assert!(
            link_texts.contains(&"./file.md"),
            "Should contain URL from angle-bracket definition. Got: {link_texts:?}"
        );
    }

    #[test]
    fn test_process_md_file_link_reference_definition_external_url_filtered() {
        // External URLs in link reference definitions should be filtered out
        let content = "[text][ref]\n\n[ref]: https://example.com";
        let results = process_md_file(content, Path::new("test.md"), None);

        assert!(
            results.is_empty(),
            "External URLs in link reference definitions should be filtered out"
        );
    }

    #[test]
    fn test_process_md_file_link_reference_definition_no_duplicate_with_inline() {
        // When a link reference definition is used, we should get exactly one reference
        // pointing to the definition line, not a duplicate from the usage site
        let content = "[text][ref]\n\n[ref]: ./file.md";
        let results = process_md_file(content, Path::new("test.md"), None);

        let file_refs: Vec<&Reference> = results
            .iter()
            .filter(|r| r.link_text == "./file.md")
            .collect();
        assert_eq!(
            file_refs.len(),
            1,
            "Should have exactly one reference for the definition, not duplicates. Got: {:?}",
            file_refs
                .iter()
                .map(|r| (r.line, r.column))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn test_process_md_file_ignores_link_reference_definition_in_fenced_code_block() {
        let content = "```md\n[text][ref]\n\n[ref]: ./file.md\n```\n";
        let results = process_md_file(content, Path::new("test.md"), None);

        assert!(
            results.is_empty(),
            "Link reference definitions inside fenced code blocks should be ignored. Got: {:?}",
            results
                .iter()
                .map(|r| (&r.link_text, r.line, r.column))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn test_process_md_file_keeps_link_reference_definition_outside_fenced_code_block() {
        let content = "```md\n[text][ref]\n\n[ref]: ./ignored.md\n```\n\n[real]: ./file.md\n";
        let results = process_md_file(content, Path::new("test.md"), None);

        let link_texts: Vec<&str> = results.iter().map(|r| r.link_text.as_str()).collect();
        assert!(
            link_texts.contains(&"./file.md"),
            "Should still collect reference definitions outside fenced code blocks. Got: {link_texts:?}"
        );
        assert!(
            !link_texts.contains(&"./ignored.md"),
            "Definitions inside fenced code blocks should still be ignored. Got: {link_texts:?}"
        );
    }
}
