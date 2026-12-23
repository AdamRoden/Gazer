//! Usage-ranked word list from `resources/predict/word-ranks.txt`.
//!
//! Each data row is `word<TAB>count<TAB>proper`. Prefix lookup ranks by count
//! and capitalizes a proper name. A missing file yields an empty list.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// One dictionary row. `word` is stored lowercase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexiconWord {
    pub word: String,
    pub count: i32,
    pub proper: bool,
}

/// Parsed ranks, highest count first.
#[derive(Debug, Clone, Default)]
pub struct Lexicon {
    words: Vec<LexiconWord>,
}

impl Lexicon {
    pub fn parse(text: &str) -> Self {
        let mut words = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut parts = line.split('\t');
            let Some(raw_word) = parts.next() else {
                continue;
            };
            let word = raw_word.trim().to_ascii_lowercase();
            if word.is_empty() {
                continue;
            }
            let Some(count_text) = parts.next() else {
                continue;
            };
            let Ok(count) = count_text.trim().parse::<i32>() else {
                continue;
            };
            if count <= 0 {
                continue;
            }
            let proper = parts.next().is_some_and(|flag| flag.trim() == "1");
            words.push(LexiconWord {
                word,
                count,
                proper,
            });
        }
        words.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.word.cmp(&b.word)));
        words.dedup_by(|a, b| a.word == b.word);
        Self { words }
    }

    pub fn load_file(path: &Path) -> Self {
        match fs::read_to_string(path) {
            Ok(text) => Self::parse(&text),
            Err(_) => Self::default(),
        }
    }

    pub fn words(&self) -> &[LexiconWord] {
        &self.words
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// Completions for `prefix`, already cased for the chip row.
    ///
    /// Matching ignores apostrophes, so `don` completes `don't`. An empty
    /// prefix returns nothing. `sentence_start` capitalizes an ordinary word.
    pub fn complete(&self, prefix: &str, sentence_start: bool, limit: usize) -> Vec<String> {
        let prefix = normalize_prefix(prefix);
        if prefix.is_empty() || limit == 0 {
            return Vec::new();
        }
        let mut hits = Vec::new();
        for row in &self.words {
            if !prefix_matches(&row.word, &prefix) {
                continue;
            }
            hits.push(present(&row.word, row.proper, sentence_start));
            if hits.len() >= limit {
                break;
            }
        }
        hits
    }
}

/// Shared ranks. Missing files leave this empty.
pub fn shared() -> &'static Lexicon {
    static LEXICON: OnceLock<Lexicon> = OnceLock::new();
    LEXICON.get_or_init(|| match find_ranks_file() {
        Some(path) => Lexicon::load_file(&path),
        None => Lexicon::default(),
    })
}

pub fn find_ranks_file() -> Option<PathBuf> {
    ranks_candidates().into_iter().find(|path| path.is_file())
}

fn ranks_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            out.push(dir.join("resources/predict/word-ranks.txt"));
            out.push(dir.join("../resources/predict/word-ranks.txt"));
            out.push(dir.join("../../resources/predict/word-ranks.txt"));
            out.push(dir.join("../../../resources/predict/word-ranks.txt"));
        }
    }
    out.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../resources/predict/word-ranks.txt"));
    out
}

fn normalize_prefix(prefix: &str) -> String {
    gazer_predict::normalize_word(prefix)
}

fn prefix_matches(norm: &str, prefix: &str) -> bool {
    if prefix.is_empty() || norm.starts_with(prefix) {
        return true;
    }
    let bare_norm: String = norm.chars().filter(|ch| *ch != '\'').collect();
    let bare_prefix: String = prefix.chars().filter(|ch| *ch != '\'').collect();
    !bare_prefix.is_empty() && bare_norm.starts_with(&bare_prefix)
}

fn present(word: &str, proper: bool, sentence_start: bool) -> String {
    if word == "i" {
        return "I".to_string();
    }
    if proper || sentence_start {
        return capitalize_first(word);
    }
    word.to_string()
}

fn capitalize_first(text: &str) -> String {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let upper: String = first.to_uppercase().collect();
    upper + chars.as_str()
}

#[cfg(test)]
mod tests {
    use super::{find_ranks_file, Lexicon};

    const SAMPLE: &str = "\
# comment
the\t100\t0
don't\t40\t0
done\t30\t0
john\t20\t1
i\t90\t0
london\t10\t1
bad\t0\t0
not-a-row
";

    #[test]
    fn parse_skips_comments_and_keeps_the_proper_flag() {
        let lex = Lexicon::parse(SAMPLE);
        let words: Vec<_> = lex.words().iter().map(|row| row.word.as_str()).collect();
        assert_eq!(words, ["the", "i", "don't", "done", "john", "london"]);
        assert!(lex
            .words()
            .iter()
            .any(|row| row.word == "john" && row.proper));
        assert!(lex
            .words()
            .iter()
            .any(|row| row.word == "the" && !row.proper));
    }

    #[test]
    fn prefix_ranks_by_count_and_matches_without_apostrophes() {
        let lex = Lexicon::parse(SAMPLE);
        assert_eq!(lex.complete("do", false, 8), ["don't", "done"]);
        assert_eq!(lex.complete("don", false, 8), ["don't", "done"]);
        assert_eq!(lex.complete("jo", false, 8), ["John"]);
        assert_eq!(lex.complete("i", true, 1), ["I"]);
        assert!(lex.complete("", false, 8).is_empty());
        assert!(lex.complete("zz", false, 8).is_empty());
    }

    #[test]
    fn a_missing_file_is_an_empty_lexicon() {
        let lex = Lexicon::load_file(std::path::Path::new("no-such-word-ranks.txt"));
        assert!(lex.is_empty());
        assert!(lex.complete("th", false, 4).is_empty());
    }

    #[test]
    fn the_shipped_ranks_file_loads_when_the_repo_is_present() {
        let Some(path) = find_ranks_file() else {
            return;
        };
        let lex = Lexicon::load_file(&path);
        assert!(lex.words().len() > 1000, "{}", path.display());
        let hits = lex.complete("keyb", false, 4);
        assert!(hits.iter().any(|word| word == "keyboard"), "{hits:?}");
        let names = lex.complete("joh", false, 4);
        assert!(names.iter().any(|word| word == "John"), "{names:?}");
    }
}
