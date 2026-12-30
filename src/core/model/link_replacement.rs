/// A pending replacement: the exact line/byte-column of the old pattern, and what to replace it with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkReplacement {
    /// One-based line number in the Markdown source.
    pub line: usize,
    /// One-based byte column of the replacement.
    pub column: usize,
    /// Text to verify at the recorded position.
    pub old_pattern: String,
    /// Text to insert in place of the old pattern.
    pub new_pattern: String,
}
