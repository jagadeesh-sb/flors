//! Split MODFLOW 6 input text into words, lines and blocks, by the rules of MODFLOW 6's own
//! readers: `u9rdcom` (comments), `URWORD` (words) and the block parser (BEGIN/END).
use crate::package::Error;

/// One word of a line, quotes removed.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Word {
    pub(crate) text: String,
}

impl Word {
    pub(crate) fn upper(&self) -> String {
        self.text.to_ascii_uppercase()
    }
}

/// A line that is not a comment, with its one-based line number.
#[derive(Debug, Clone)]
pub(crate) struct Line {
    pub(crate) no: usize,
    pub(crate) words: Vec<Word>,
}

impl Line {
    pub(crate) fn first_upper(&self) -> String {
        self.words.first().map(Word::upper).unwrap_or_default()
    }
}

/// One `BEGIN name ... END name` block.
#[derive(Debug, Clone)]
pub(crate) struct RawBlock {
    /// Lower-case block name.
    pub(crate) name: String,
    /// Words after the block name on the BEGIN line.
    pub(crate) header: Vec<Word>,
    pub(crate) begin: usize,
    pub(crate) lines: Vec<Line>,
}

fn is_sep(c: char) -> bool {
    c == ' ' || c == ',' || c == '\t'
}

/// Words of one line as URWORD finds them: blanks, commas and tabs separate words; a word
/// starting with a single or double quote runs to the matching quote or the end of the line.
pub(crate) fn words(line: &str) -> Vec<Word> {
    let mut out = Vec::new();
    let mut it = line.char_indices().peekable();
    while let Some(&(i, c)) = it.peek() {
        if is_sep(c) {
            it.next();
            continue;
        }
        let (start, end_of) = if c == '\'' || c == '"' {
            it.next();
            (i + 1, Some(c))
        } else {
            (i, None)
        };
        let mut end = line.len();
        for (j, d) in it.by_ref() {
            let stop = match end_of {
                Some(q) => d == q,
                None => is_sep(d),
            };
            if stop {
                end = j;
                break;
            }
        }
        if end > start || end_of.is_some() {
            out.push(Word {
                text: line[start.min(end)..end].to_string(),
            });
        }
    }
    out
}

/// Lines that MODFLOW 6 reads: lines whose first character after blanks, commas and tabs
/// is `#` or `!`, or that start with `//`, are comments, and so are blank lines.
pub(crate) fn lines(text: &str) -> Vec<Line> {
    text.lines()
        .enumerate()
        .filter_map(|(i, l)| {
            let t = l.trim_start_matches(is_sep);
            let comment =
                t.is_empty() || t.starts_with('#') || t.starts_with('!') || t.starts_with("//");
            (!comment).then(|| Line {
                no: i + 1,
                words: words(t),
            })
        })
        .filter(|l| !l.words.is_empty())
        .collect()
}

fn fail(file: &str, line: usize, msg: String) -> Error {
    Error::Parse {
        file: file.into(),
        line,
        msg,
    }
}

/// Group lines into blocks. Lines outside blocks are skipped, as MODFLOW 6 skips them while
/// it looks for the next BEGIN. A block left open, an END naming another block, and a BEGIN
/// inside a block are errors, as they are in MODFLOW 6.
pub(crate) fn blocks(lines: &[Line], file: &str) -> Result<Vec<RawBlock>, Error> {
    let mut out = Vec::new();
    let mut cur: Option<RawBlock> = None;
    for l in lines {
        let key = l.first_upper();
        match (&mut cur, key.as_str()) {
            (None, "BEGIN") => {
                let name = l
                    .words
                    .get(1)
                    .ok_or_else(|| fail(file, l.no, "block name missing after BEGIN".into()))?;
                cur = Some(RawBlock {
                    name: name.text.to_ascii_lowercase(),
                    header: l.words[2..].to_vec(),
                    begin: l.no,
                    lines: Vec::new(),
                });
            }
            (None, _) => {}
            (Some(b), "BEGIN") => {
                return Err(fail(
                    file,
                    l.no,
                    format!("BEGIN found before END {}", b.name.to_ascii_uppercase()),
                ))
            }
            (Some(b), "END") => {
                let name = l.words.get(1).map(|w| w.text.to_ascii_lowercase());
                if name.as_deref() != Some(b.name.as_str()) {
                    return Err(fail(
                        file,
                        l.no,
                        format!("END does not name the open block {}", b.name),
                    ));
                }
                out.push(cur.take().unwrap());
            }
            (Some(b), _) => b.lines.push(l.clone()),
        }
    }
    if let Some(b) = cur {
        return Err(fail(
            file,
            b.begin,
            format!(
                "block {} has no END {}",
                b.name,
                b.name.to_ascii_uppercase()
            ),
        ));
    }
    Ok(out)
}
