// One way to divide a word into cells: where to cut it, and how unusual the reading is.
#[derive(Clone, PartialEq)]
struct Split {
    cuts: Vec<usize>,
    penalty: u32,
}

// How a unit is attached to the one before it in the output line.
#[derive(Clone, Copy, PartialEq)]
enum Join {
    Space,
    Bar,
    Cell,
}

// A word, or one half of a hyphenated word, with every way it may be divided.
struct Unit {
    text: Vec<char>,
    core: (usize, usize),
    splits: Vec<Split>,
    join: Join,
}

// Words the rules get wrong, or that verse commonly reads more than one way.
// Readings are separated by ';', most usual first, each with an optional ':penalty'.
const TABLE: &[(&str, &str)] = &[
    ("aisle", "aisle"),
    ("apostrophe", "a|pos|tro|phe"),
    ("beloved", "be|loved;be|lov|ed:1"),
    ("blessed", "blessed;bless|ed:1"),
    ("business", "busi|ness"),
    ("catastrophe", "ca|tas|tro|phe"),
    ("create", "cre|ate"),
    ("created", "cre|at|ed"),
    ("creation", "cre|a|tion"),
    ("crooked", "crook|ed"),
    ("element", "el|e|ment"),
    ("epitome", "e|pit|o|me"),
    ("evening", "eve|ning;e|ven|ing:2"),
    ("every", "ev|ery;ev|er|y:2;every:4"),
    ("everyday", "ev|ery|day;ev|er|y|day:2"),
    ("everything", "ev|ery|thing;ev|er|y|thing:2"),
    ("everywhere", "ev|ery|where;ev|er|y|where:2"),
    ("fire", "fire;fi|re:2"),
    ("fluid", "flu|id"),
    ("hour", "hour;ho|ur:2"),
    ("idea", "i|de|a;i|dea:1"),
    ("ideal", "i|deal;i|de|al:1"),
    ("isle", "isle"),
    ("naked", "na|ked"),
    ("people", "peo|ple"),
    ("persuade", "per|suade"),
    ("poem", "po|em"),
    ("poet", "po|et"),
    ("poetry", "po|et|ry;po|etry:2"),
    ("prayer", "prayer;pray|er:1"),
    ("ragged", "rag|ged"),
    ("real", "real;re|al:2"),
    ("really", "real|ly;re|al|ly:2"),
    ("rugged", "rug|ged"),
    ("ruin", "ru|in"),
    ("science", "sci|ence"),
    ("simile", "sim|i|le"),
    ("toward", "toward;to|ward:1"),
    ("towards", "towards;to|wards:1"),
    ("wicked", "wick|ed"),
    ("wretched", "wretch|ed"),
];

// Endings before which a final 'e' of the stem stays silent, as in "purely" or "something".
const SUFFIXES: &[&str] = &[
    "ly", "ness", "less", "ful", "fully", "ment", "ments", "hood", "some", "thing", "time", "times", "where", "fore", "self",
    "selves", "like", "ward", "wards", "dom", "ship", "man", "men", "day", "land", "way", "ways", "work", "fall", "ty", "wise",
    "with", "by", "to", "from",
];

const STOPS: &str = "bcdfgkptzs";

fn plain_vowel(c: char) -> bool {
    "aeiou".contains(c)
}

// True if the letter at i sounds as a vowel: 'y' except at the start or between vowels, 'u' except after q or in "gu" + vowel.
fn vowel_at(w: &[char], i: usize) -> bool {
    let next_vowel = i + 1 < w.len() && plain_vowel(w[i + 1]);
    match w[i] {
        'a' | 'e' | 'i' | 'o' => true,
        'u' => !(i > 0 && (w[i - 1] == 'q' || (w[i - 1] == 'g' && next_vowel))),
        'y' => i > 0 && !(plain_vowel(w[i - 1]) && next_vowel),
        _ => false,
    }
}

fn ends_with(w: &[char], from: usize, s: &str) -> bool {
    w[from..].iter().copied().eq(s.chars())
}

fn starts_with(w: &[char], from: usize, s: &str) -> bool {
    w.len() >= from + s.len() && w[from..from + s.len()].iter().copied().eq(s.chars())
}

// True if the letters from `from` to the end are one of the silent-e suffixes, with or without a final 's'.
fn is_suffix(w: &[char], from: usize) -> bool {
    let rest: String = w[from..].iter().collect();
    SUFFIXES.iter().any(|s| rest == *s || rest.strip_suffix('s') == Some(s))
}

// True if two neighbouring vowels of one group are sounded separately, as in "li-on" but not "na-tion".
fn sounded_apart(w: &[char], start: usize, k: usize, end: usize) -> bool {
    let (a, b) = (w[k], w[k + 1]);
    let palatal = k == start && start > 0 && "ctsgx".contains(w[start - 1]);
    let after = |s: &str| starts_with(w, k + 2, s);
    match (a, b) {
        ('i', 'o') => !(palatal && (after("n") || after("us"))),
        ('i', 'a') => !(palatal && (after("l") || after("n"))) && !after("ge"),
        ('i', 'e') => !palatal && (ends_with(w, k + 2, "t") || ends_with(w, k + 2, "ty") || ends_with(w, k + 2, "ts") || after("nce") || after("nt")),
        ('u', 'e') => ends_with(w, k + 2, "l") || ends_with(w, k + 2, "t"),
        ('e', 'o') => !(start > 0 && "gc".contains(w[start - 1])),
        ('i', 'u') | ('u', 'a') | ('u', 'o') | ('y', 'i') | ('a', 'o') | ('i', 'i') => true,
        (_, 'i') => k + 2 == end && ends_with(w, k + 2, "ng"),
        _ => false,
    }
}

// True if a lone 'e' at i follows a stop and l or r, where it is sounded as in "candle" or "hundred".
fn syllabic(w: &[char], i: usize) -> bool {
    i >= 2 && "lr".contains(w[i - 1]) && STOPS.contains(w[i - 2]) && !(w[i - 1] == 'r' && "sz".contains(w[i - 2]))
}

// Finds the vowel sounds of a word as letter ranges, dropping silent e's. Also reports whether a final "-ed" was silent.
fn nuclei(w: &[char]) -> (Vec<(usize, usize)>, bool) {
    let n = w.len();
    let mut found: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < n {
        if !vowel_at(w, i) {
            i += 1;
            continue;
        }
        let start = i;
        while i < n && (vowel_at(w, i) || (w[i] == '\'' && i + 1 < n && vowel_at(w, i + 1) && i > start)) {
            i += 1;
        }
        let mut from = start;
        for k in start..i - 1 {
            if w[k] != '\'' && w[k + 1] != '\'' && sounded_apart(w, start, k, i) {
                found.push((from, k + 1));
                from = k + 1;
            }
        }
        found.push((from, i));
    }
    let mut silent_ed = false;
    let count = found.len();
    let mut kept = Vec::new();
    for (j, &(s, e)) in found.iter().enumerate() {
        let lone_e = e == s + 1 && w[s] == 'e' && s > 0 && !vowel_at(w, s - 1) && count > 1;
        let mut silent = false;
        if lone_e && !syllabic(w, s) {
            let tail: String = w[e..].iter().collect();
            let before = w[s - 1];
            let hissing = "sxzcg".contains(before) || (s >= 2 && before == 'h' && "sc".contains(w[s - 2]));
            silent = match tail.as_str() {
                "" => j > 0,
                "s" => j > 0 && !hissing,
                "d" => j > 0 && !"td".contains(before),
                _ => j > 0 && is_suffix(w, e),
            };
            silent_ed = silent && tail == "d";
        }
        if !silent {
            kept.push((s, e));
        }
    }
    (kept, silent_ed)
}

// Chooses where to cut between two neighbouring vowel sounds a and b.
fn cut_between(w: &[char], a: (usize, usize), b: (usize, usize), b_is_last: bool) -> usize {
    let n = w.len();
    let (lo, hi) = (a.1, b.0);
    let run = &w[lo..hi];
    if let Some(k) = (lo..=hi).find(|&k| k > lo && is_suffix(w, k)) {
        return k;
    }
    if run.is_empty() {
        return hi;
    }
    if hi + 1 == b.1 && w[hi] == 'e' && hi + 1 == n && hi >= 2 && w[hi - 1] == 'l' {
        return (hi - 2).max(lo);
    }
    if run.len() >= 2 && run[0] == run[1] {
        return lo + 1;
    }
    if ends_with(w, hi, "ing") || ends_with(w, hi, "ings") {
        return hi;
    }
    let weak_ending = b_is_last && w[hi] == 'e' && b.1 == hi + 1 && (1..=2).contains(&(n - b.1));
    let pair: String = run.iter().take(2).collect();
    let together = ["th", "ch", "sh", "ph", "wh", "qu", "tw", "ck", "ng", "gh"].contains(&pair.as_str());
    match run.len() {
        1 => {
            if weak_ending {
                hi
            } else {
                lo
            }
        }
        2 if together => {
            if weak_ending || pair == "ck" || pair == "ng" {
                hi
            } else {
                lo
            }
        }
        2 => {
            let head: String = w[..lo].iter().collect();
            let onset = ["bl", "br", "cl", "cr", "dr", "fl", "fr", "gl", "gr", "pl", "pr", "tr", "st", "sp", "sc"].contains(&pair.as_str());
            if onset && ["be", "re", "de", "a", "e", "o", "pre", "pro"].contains(&head.as_str()) { lo } else { lo + 1 }
        }
        _ if starts_with(w, lo, "ght") => lo + 3,
        _ if together => lo + 2,
        _ => lo + 1,
    }
}

// Works out every reading of a word from spelling rules: the plain one first, then elisions and a sounded "-ed".
fn rule_splits(w: &[char]) -> Vec<Split> {
    let (nuc, silent_ed) = nuclei(w);
    if nuc.is_empty() {
        return Vec::new();
    }
    let last = nuc.len() - 1;
    let cuts: Vec<usize> = (0..last).map(|i| cut_between(w, nuc[i], nuc[i + 1], i + 1 == last)).collect();
    let mut out = vec![Split { cuts: cuts.clone(), penalty: 0 }];
    let mut add = |cuts: Vec<usize>, penalty: u32| {
        if !out.iter().any(|s| s.cuts == cuts) {
            out.push(Split { cuts, penalty });
        }
    };
    let without = |i: usize| -> Vec<usize> { cuts.iter().enumerate().filter(|&(j, _)| j != i).map(|(_, &c)| c).collect() };
    for i in 0..last {
        let gap = &w[nuc[i].1..nuc[i + 1].0];
        let single = nuc[i].1 == nuc[i].0 + 1;
        if gap.is_empty() {
            add(without(i), 1);
        } else if i > 0 && single && gap.len() == 1 && "rln".contains(gap[0]) && nuc[i - 1].1 < nuc[i].0 {
            add(without(i), if "eo".contains(w[nuc[i].0]) && gap[0] == 'r' { 1 } else { 2 });
        }
    }
    if last > 0 {
        let (s, e) = nuc[last];
        let gap: String = w[nuc[last - 1].1..s].iter().collect();
        let tail: String = w[e..].iter().collect();
        let weak = ["n", "r", "l", "ns", "rs", "ls"].contains(&tail.as_str());
        if e == s + 1 && "eio".contains(w[s]) && weak && (gap.len() == 1 || gap == "th") {
            add(without(last - 1), if gap == "th" || "vw".contains(&gap) { 2 } else { 3 });
        }
    }
    if silent_ed {
        let mut longer = cuts.clone();
        longer.push(w.len() - 2);
        add(longer, 2);
    }
    out
}

// Reads the readings of a table entry as cut positions.
fn table_splits(spec: &str) -> Vec<Split> {
    spec.split(';')
        .enumerate()
        .map(|(i, alt)| {
            let (pattern, penalty) = alt.split_once(':').map_or((alt, i as u32), |(p, n)| (p, n.parse().unwrap()));
            let mut cuts = Vec::new();
            let mut at = 0;
            for part in pattern.split('|') {
                at += part.chars().count();
                cuts.push(at);
            }
            cuts.pop();
            Split { cuts, penalty }
        })
        .collect()
}

// Returns every reading of a word, given as lower-case letters and apostrophes.
fn word_splits(w: &[char]) -> Vec<Split> {
    let word: String = w.iter().collect();
    let stem = word.strip_suffix("'s").unwrap_or(&word);
    let lookup = |key: &str| TABLE.iter().find(|(k, _)| *k == key).map(|(_, spec)| table_splits(spec));
    lookup(stem).or_else(|| lookup(stem.strip_suffix('s')?)).unwrap_or_else(|| rule_splits(&stem.chars().collect::<Vec<_>>()))
}

// Breaks a line into units: words, with hyphenated words divided at the hyphen and dashes left on the word before them.
fn units(line: &str) -> Vec<Unit> {
    let spaced = line.replace("---", "—").replace("--", "—").replace('—', "— ");
    let mut out: Vec<Unit> = Vec::new();
    for token in spaced.split_whitespace() {
        let chars: Vec<char> = token.chars().collect();
        let mut start = 0;
        let mut join = Join::Space;
        for i in 0..=chars.len() {
            let inner_hyphen = i < chars.len() && chars[i] == '-' && i > 0 && chars[i - 1].is_alphabetic() && i + 1 < chars.len() && chars[i + 1].is_alphabetic();
            if i == chars.len() || inner_hyphen {
                let text: Vec<char> = chars[start..(i + 1).min(chars.len())].to_vec();
                let first = text.iter().position(|c| c.is_alphabetic());
                let core = first.map_or((0, 0), |f| (f, text.iter().rposition(|c| c.is_alphabetic()).unwrap() + 1));
                let lower: Vec<char> = text[core.0..core.1].iter().flat_map(|c| c.to_lowercase()).map(|c| if c == '’' { '\'' } else { c }).collect();
                let splits = if lower.len() == core.1 - core.0 { word_splits(&lower) } else { vec![Split { cuts: Vec::new(), penalty: 0 }] };
                out.push(Unit { text, core, splits, join });
                start = i + 1;
                join = Join::Bar;
            }
        }
    }
    for i in 0..out.len() {
        if out[i].splits.is_empty() {
            out[i].splits.push(Split { cuts: Vec::new(), penalty: 0 });
            if i + 1 < out.len() && out[i + 1].join == Join::Space {
                out[i + 1].join = Join::Cell;
            } else if out[i].join == Join::Space && i > 0 {
                out[i].join = Join::Cell;
            }
        }
    }
    out
}

// Picks one reading per unit so the line comes as close to the target cell count as possible, preferring the usual readings.
fn fit(units: &[Unit], target: usize) -> Vec<usize> {
    let cells = |u: &Unit, s: &Split| if u.join == Join::Cell { 0 } else { s.cuts.len() + 1 };
    let mut best = (u32::MAX, vec![0; units.len()]);
    let mut choice = vec![0; units.len()];
    fn go(units: &[Unit], i: usize, total: usize, penalty: u32, target: usize, choice: &mut Vec<usize>, best: &mut (u32, Vec<usize>), cells: &dyn Fn(&Unit, &Split) -> usize) {
        if i == units.len() {
            let score = 100 * total.abs_diff(target) as u32 + penalty;
            if score < best.0 {
                *best = (score, choice.clone());
            }
            return;
        }
        for (k, s) in units[i].splits.iter().enumerate() {
            choice[i] = k;
            go(units, i + 1, total + cells(&units[i], s), penalty + s.penalty, target, choice, best, cells);
        }
    }
    go(units, 0, 0, 0, target, &mut choice, &mut best, &cells);
    best.1
}

// Writes a line in poem-file notation using the chosen reading of each unit.
fn write_line(units: &[Unit], choice: &[usize]) -> String {
    let mut out = String::new();
    for (u, &k) in units.iter().zip(choice) {
        match u.join {
            Join::Space if !out.is_empty() => out.push(' '),
            Join::Bar => out.push('|'),
            Join::Cell => out.push('_'),
            _ => {}
        }
        for (i, c) in u.text.iter().enumerate() {
            if i > u.core.0 && u.splits[k].cuts.contains(&(i - u.core.0)) {
                out.push('|');
            }
            out.push(*c);
        }
    }
    out
}

// Guesses the syllable layout of pasted verse and returns it in poem-file notation, aiming for `target` cells per line.
// A 14-line poem is regrouped into an octave and a sestet; otherwise the stanza breaks are kept.
pub fn guess(poem: &str, target: usize) -> String {
    let lines: Vec<&str> = poem.lines().map(str::trim).collect();
    let verses = lines.iter().filter(|l| !l.is_empty() && !l.starts_with('#')).count();
    let mut out = String::new();
    let mut seen = 0;
    for line in lines {
        if line.starts_with('#') {
            out.push_str(line);
            out.push('\n');
        } else if line.is_empty() {
            if verses != 14 && !out.ends_with("\n\n") && !out.is_empty() {
                out.push('\n');
            }
        } else {
            if verses == 14 && seen == 8 {
                out.push('\n');
            }
            seen += 1;
            let units = units(&line.replace('|', "").replace('_', " "));
            out.push_str(&write_line(&units, &fit(&units, target)));
            out.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cells(word: &str) -> usize {
        word_splits(&word.chars().collect::<Vec<_>>())[0].cuts.len() + 1
    }

    #[test]
    fn counts_common_words() {
        for (word, n) in [
            ("feeling", 2), ("candle", 2), ("seemed", 1), ("passion", 2), ("childhood's", 2), ("quiet", 2), ("every", 2), ("smiles", 1),
            ("breadth", 1), ("praise", 1), ("purely", 2), ("releas'd", 2), ("being", 2), ("wanted", 2), ("something", 2), ("o'er", 1),
            ("glorious", 3), ("liberty", 3), ("disastrous", 3), ("eyes", 1), ("beauty", 2), ("troubled", 2), ("praises", 2), ("there", 1),
        ] {
            assert_eq!(cells(word), n, "{word}");
        }
    }

    #[test]
    fn fits_browning_lines_to_ten_cells() {
        let text = "For the ends of Being and ideal Grace.\nI love thee to the level of every day’s\nMost quiet need, by sun and candle-light.\n";
        let guessed = guess(text, 10);
        let expected = "For the ends of Be|ing and i|deal Grace.\nI love thee to the level of ev|ery day’s\nMost qui|et need, by sun and can|dle-|light.\n";
        assert_eq!(guessed, expected);
    }
}
