//! A Markdown file cut at its headings into sections a search can point to.

/// Sections longer than this are cut at a blank line, so one hit stays small enough to read.
const MAX_LINES: usize = 60;

/// A heading's text up to the next heading of any level (or a part of it, when it is long).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Section {
    pub file: String,
    /// Its headings, outermost first, joined with ` › `.
    pub heading: String,
    /// Its first and last lines, counted from 1.
    pub first: usize,
    pub last: usize,
    pub text: String,
}

impl Section {
    /// What a search matches. The headings and the file's name count three times: they say what
    /// the section is about, the text only what it mentions.
    pub fn words(&self) -> String {
        let title = format!("{} {}\n", self.heading, self.file);
        title.repeat(3) + &self.text
    }
}

/// The sections of `file`.
pub(super) fn sections(file: &str, lines: &[String]) -> Vec<Section> {
    let mut out = vec![];
    let (mut trail, mut start, mut fenced) = (Vec::<(usize, String)>::new(), 0, false);
    for (i, line) in lines.iter().enumerate() {
        let is_fence = line.trim_start().starts_with("```");
        fenced ^= is_fence;
        let heading = match fenced || is_fence {
            true => None,
            false => heading_of(line),
        };
        let too_long = i - start >= MAX_LINES && line.trim().is_empty() && !fenced;
        if heading.is_some() || too_long {
            out.extend(section(file, &trail, lines, start, i));
            start = i;
        }
        if let Some((level, text)) = heading {
            trail.retain(|(l, _)| *l < level);
            trail.push((level, text));
        }
    }
    out.extend(section(file, &trail, lines, start, lines.len()));
    out
}

/// Lines `start..end` as a section without its outer blank lines; `None` when nothing but a
/// heading is left.
fn section(
    file: &str,
    trail: &[(usize, String)],
    lines: &[String],
    mut start: usize,
    mut end: usize,
) -> Option<Section> {
    while start < end && lines[start].trim().is_empty() {
        start += 1;
    }
    while start < end && lines[end - 1].trim().is_empty() {
        end -= 1;
    }
    let own = &lines[start..end];
    own.iter()
        .any(|l| !l.trim().is_empty() && heading_of(l).is_none())
        .then(|| Section {
            file: file.to_string(),
            heading: join(trail),
            first: start + 1,
            last: end,
            text: own.join("\n"),
        })
}

fn join(trail: &[(usize, String)]) -> String {
    let texts: Vec<&str> = trail.iter().map(|(_, t)| t.as_str()).collect();
    texts.join(" › ")
}

/// The level and text of a `#` heading.
fn heading_of(line: &str) -> Option<(usize, String)> {
    let level = line.bytes().take_while(|b| *b == b'#').count();
    let text = line.get(level..)?.strip_prefix(' ')?.trim();
    ((1..=6).contains(&level) && !text.is_empty()).then(|| (level, text.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(text: &str) -> Vec<Section> {
        let lines: Vec<String> = text.lines().map(str::to_string).collect();
        sections("f.md", &lines)
    }

    #[test]
    fn headings_nest_and_a_comment_in_code_is_not_one() {
        let got = of("# A\nintro\n## B\n```sh\n# not a heading\n```\n## C\n### D\nd\n# E\ne");
        let headings: Vec<&str> = got.iter().map(|s| s.heading.as_str()).collect();
        assert_eq!(headings, ["A", "A › B", "A › C › D", "E"]);
        assert!(got[1].text.contains("# not a heading"));
        assert_eq!((got[1].first, got[1].last), (3, 6));
    }

    #[test]
    fn a_long_section_is_cut_at_a_blank_line() {
        let text = format!("# Long\n{}", "line\n\n".repeat(80));
        let got = of(&text);
        assert!(got.len() >= 2);
        assert!(got.iter().all(|s| s.heading == "Long"));
        assert!(got.iter().all(|s| s.last - s.first <= MAX_LINES + 1));
    }
}
