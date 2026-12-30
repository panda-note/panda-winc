//! Non-mutating checks for notes, using the same syntax as the preview.
use pulldown_cmark::{CodeBlockKind, Event, Tag};
use std::ops::Range;

#[derive(Clone, Debug, PartialEq, Eq)]
/// One Markdown warning with a range in its source line.
pub struct Issue {
    /// Stable rule identifier.
    pub rule: &'static str,
    /// Short explanation shown in the editor.
    pub message: &'static str,
    /// Zero-based line and Unicode scalar columns, not byte offsets.
    pub line: usize,
    /// Half-open column range.
    pub columns: Range<usize>,
}

/// Maximum diagnostics per note.
pub const LIMIT: usize = 200;
struct Check<'a> {
    text: &'a str,
    starts: Vec<usize>,
    issues: Vec<Issue>,
}
impl Check<'_> {
    fn row(&self, at: usize) -> usize {
        self.starts.partition_point(|&x| x <= at) - 1
    }
    fn flag(&mut self, at: usize, n: usize, rule: &'static str, message: &'static str) {
        if self.issues.len() >= LIMIT || at >= self.text.len() {
            return;
        }
        let line = self.row(at);
        let col = self.text[self.starts[line]..at].chars().count();
        self.issues.push(Issue {
            line,
            columns: col..col + n,
            rule,
            message,
        });
    }
}

/// Return a bounded list in document order. This never edits the source.
pub fn check(text: &str) -> Vec<Issue> {
    let starts = std::iter::once(0)
        .chain(text.match_indices('\n').map(|(i, _)| i + 1))
        .collect::<Vec<_>>();
    let mut protected = vec![false; starts.len()];
    let mut c = Check {
        text,
        starts,
        issues: vec![],
    };
    let mut previous = 0;
    let mut first_h1 = false;
    for (event, span) in super::syntax::parse(text) {
        if span.is_empty() {
            continue;
        }
        let raw = &text[span.clone()];
        let pos = span.start;
        match event {
            Event::Start(Tag::CodeBlock(_) | Tag::HtmlBlock | Tag::MetadataBlock(_))
            | Event::DisplayMath(_) => {
                protected[c.row(pos)..=c.row(span.end - 1)].fill(true);
                if let Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) = event {
                    if info.trim().is_empty() {
                        c.flag(pos, 3, "MD040", "Specify a language for the code block");
                    }
                }
            }
            Event::Code(_) | Event::InlineMath(_) if raw.contains('\n') => {
                protected[c.row(pos)..=c.row(span.end - 1)].fill(true);
            }
            Event::Start(Tag::Heading { level, .. }) => {
                let level = super::heading_level(level);
                if previous > 0 && level > previous + 1 {
                    c.flag(pos, 1, "MD001", "Heading skips a level");
                }
                previous = level;
                if level == 1 {
                    if first_h1 {
                        c.flag(pos, 1, "MD025", "Use only one top-level heading");
                    }
                    first_h1 = true;
                }
                let start = c.starts[c.row(pos)];
                let prefix = &text[start..pos];
                if !prefix.is_empty() && prefix.trim().is_empty() && raw.starts_with('#') {
                    c.flag(
                        start,
                        prefix.chars().count(),
                        "MD023",
                        "Start headings at the left margin",
                    );
                }
                let marks = raw.bytes().take_while(|b| *b == b'#').count();
                if marks > 0 {
                    let spaces = raw[marks..].bytes().take_while(|b| *b == b' ').count();
                    if spaces > 1 {
                        c.flag(
                            pos + marks,
                            spaces,
                            "MD019",
                            "Use one space after the heading marker",
                        );
                    }
                    if raw[marks..].trim().is_empty() {
                        c.flag(pos, marks, "P001", "Heading has no text");
                    }
                }
            }
            Event::Start(Tag::Link { ref dest_url, .. } | Tag::Image { ref dest_url, .. }) => {
                let image = raw.starts_with("![");
                if dest_url.trim().is_empty() || dest_url.as_ref() == "#" {
                    c.flag(pos, 1, "MD042", "Link destination is empty");
                }
                let offset = if image { 2 } else { 1 };
                if raw.starts_with(['[', '!'])
                    && let Some(body) = raw.get(offset..)
                    && let Some((label, _)) = body.split_once(']')
                {
                    if image && label.trim().is_empty() {
                        c.flag(pos, 2, "MD045", "Add alternative text for this image");
                    }
                    if !label.trim().is_empty() && label.trim() != label {
                        c.flag(
                            pos + offset - 1,
                            1,
                            "MD039",
                            "Remove spaces inside link text",
                        );
                    }
                }
            }
            _ => {}
        }
    }
    let mut blanks = 0;
    for (idx, line) in text.lines().enumerate() {
        if protected[idx] {
            blanks = 0;
            continue;
        }
        let start = c.starts[idx];
        let bare = line.trim_start_matches(' ');
        let indent = line.len() - bare.len();
        let marks = bare.bytes().take_while(|b| *b == b'#').count();
        if (1..=6).contains(&marks)
            && bare[marks..].starts_with(|ch: char| !ch.is_whitespace() && !ch.is_ascii_digit())
        {
            c.flag(
                start + indent,
                marks,
                "MD018",
                "Add a space after the heading marker",
            );
        }
        if bare.starts_with('\t') {
            c.flag(start + indent, 1, "MD010", "Use spaces for indentation");
        }
        let trailing = line.len() - line.trim_end_matches(' ').len();
        if trailing > 0 && (trailing != 2 || line.trim().is_empty()) {
            c.flag(
                start + line.len() - trailing,
                trailing,
                "MD009",
                "Remove trailing spaces or use two for a line break",
            );
        }
        if line.trim().is_empty() {
            blanks += 1;
            if blanks == 2 {
                c.flag(start, 0, "MD012", "Remove consecutive blank lines");
            }
        } else {
            blanks = 0;
        }
    }
    c.issues.sort_by_key(|i| (i.line, i.columns.start));
    c.issues
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn panda_lint_syntax_and_unicode() {
        let issues =
            check("# 标题\n###  跳级\n# 第二个\n##缺空格\n中文🙂 [ 链接 ]() \n\n\n![](a.png)");
        assert_eq!(
            issues.iter().map(|i| i.rule).collect::<Vec<_>>(),
            [
                "MD001", "MD019", "MD025", "MD018", "MD042", "MD039", "MD009", "MD012", "MD045"
            ]
        );
        assert_eq!(issues[4].columns, 4..5);
        assert_eq!(issues[7].line, 6);
    }
    #[test]
    fn panda_lint_respects_literals_and_breaks() {
        assert!(check("---\ntitle: example \n---\n# 标题\n\n~~~rust\n#foo \n\n\n~~~\n\n`[abc]()`  \nnext\n\n    ##bad \n").is_empty());
        assert!(check("a  \r\nb\r\n").is_empty());
        assert_eq!(check("~~~\n#code\n~~~")[0].rule, "MD040");
        assert_eq!(check("  ## Indented")[0].rule, "MD023");
        assert_eq!(check(&"invalid \n".repeat(300)).len(), LIMIT);
    }
}
