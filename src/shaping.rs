//! Persian/Arabic shaping for egui 0.29: converts logical Persian text into
//! visual-order Arabic presentation forms so the Estedad font renders joined letters
//! left-to-right in epaint (which has no OpenType shaping or bidi).
//!
//! Text without Arabic letters is returned untouched (borrowed -> cloned).
//!
//! Known limits (documented in LAUNCHER-DESIGN-FA.md):
//! - Persian text typed inside a TextEdit field is not reshaped by egui while editing
//!   (the stored query itself is correct and is sent to the API as typed).
//! - Harakat/diacritics are not placed; UI strings never use them.

#[derive(Clone, Copy)]
struct Forms {
    iso: Option<char>,
    fin: Option<char>,
    ini: Option<char>,
    med: Option<char>,
}

fn forms(c: char) -> Option<Forms> {
    let f = match c {
        '\u{0639}' => Forms { iso: Some('\u{FEC9}'), fin: Some('\u{FECA}'), ini: Some('\u{FECB}'), med: Some('\u{FECC}') },
        '\u{0627}' => Forms { iso: Some('\u{FE8D}'), fin: Some('\u{FE8E}'), ini: None, med: None },
        '\u{0649}' => Forms { iso: Some('\u{FEEF}'), fin: Some('\u{FEF0}'), ini: None, med: None },
        '\u{0623}' => Forms { iso: Some('\u{FE83}'), fin: Some('\u{FE84}'), ini: None, med: None },
        '\u{0625}' => Forms { iso: Some('\u{FE87}'), fin: Some('\u{FE88}'), ini: None, med: None },
        '\u{0622}' => Forms { iso: Some('\u{FE81}'), fin: Some('\u{FE82}'), ini: None, med: None },
        '\u{0628}' => Forms { iso: Some('\u{FE8F}'), fin: Some('\u{FE90}'), ini: Some('\u{FE91}'), med: Some('\u{FE92}') },
        '\u{0636}' => Forms { iso: Some('\u{FEBD}'), fin: Some('\u{FEBE}'), ini: Some('\u{FEBF}'), med: Some('\u{FEC0}') },
        '\u{062F}' => Forms { iso: Some('\u{FEA9}'), fin: Some('\u{FEAA}'), ini: None, med: None },
        '\u{06CC}' => Forms { iso: Some('\u{FBFC}'), fin: Some('\u{FBFD}'), ini: Some('\u{FBFE}'), med: Some('\u{FBFF}') },
        '\u{0641}' => Forms { iso: Some('\u{FED1}'), fin: Some('\u{FED2}'), ini: Some('\u{FED3}'), med: Some('\u{FED4}') },
        '\u{06AF}' => Forms { iso: Some('\u{FB92}'), fin: Some('\u{FB93}'), ini: Some('\u{FB94}'), med: Some('\u{FB95}') },
        '\u{063A}' => Forms { iso: Some('\u{FECD}'), fin: Some('\u{FECE}'), ini: Some('\u{FECF}'), med: Some('\u{FED0}') },
        '\u{062D}' => Forms { iso: Some('\u{FEA1}'), fin: Some('\u{FEA2}'), ini: Some('\u{FEA3}'), med: Some('\u{FEA4}') },
        '\u{0621}' => Forms { iso: Some('\u{FE80}'), fin: None, ini: None, med: None },
        '\u{0647}' => Forms { iso: Some('\u{FEE9}'), fin: Some('\u{FEEA}'), ini: Some('\u{FEEB}'), med: Some('\u{FEEC}') },
        '\u{062C}' => Forms { iso: Some('\u{FE9D}'), fin: Some('\u{FE9E}'), ini: Some('\u{FE9F}'), med: Some('\u{FEA0}') },
        '\u{0698}' => Forms { iso: Some('\u{FB8A}'), fin: Some('\u{FB8B}'), ini: None, med: None },
        '\u{0643}' => Forms { iso: Some('\u{FED9}'), fin: Some('\u{FEDA}'), ini: Some('\u{FEDB}'), med: Some('\u{FEDC}') },
        '\u{06A9}' => Forms { iso: Some('\u{FB8E}'), fin: Some('\u{FB8F}'), ini: Some('\u{FB90}'), med: Some('\u{FB91}') },
        '\u{062E}' => Forms { iso: Some('\u{FEA5}'), fin: Some('\u{FEA6}'), ini: Some('\u{FEA7}'), med: Some('\u{FEA8}') },
        '\u{0644}' => Forms { iso: Some('\u{FEDD}'), fin: Some('\u{FEDE}'), ini: Some('\u{FEDF}'), med: Some('\u{FEE0}') },
        '\u{0645}' => Forms { iso: Some('\u{FEE1}'), fin: Some('\u{FEE2}'), ini: Some('\u{FEE3}'), med: Some('\u{FEE4}') },
        '\u{0646}' => Forms { iso: Some('\u{FEE5}'), fin: Some('\u{FEE6}'), ini: Some('\u{FEE7}'), med: Some('\u{FEE8}') },
        '\u{067E}' => Forms { iso: Some('\u{FB56}'), fin: Some('\u{FB57}'), ini: Some('\u{FB58}'), med: Some('\u{FB59}') },
        '\u{0642}' => Forms { iso: Some('\u{FED5}'), fin: Some('\u{FED6}'), ini: Some('\u{FED7}'), med: Some('\u{FED8}') },
        '\u{0631}' => Forms { iso: Some('\u{FEAD}'), fin: Some('\u{FEAE}'), ini: None, med: None },
        '\u{0635}' => Forms { iso: Some('\u{FEB9}'), fin: Some('\u{FEBA}'), ini: Some('\u{FEBB}'), med: Some('\u{FEBC}') },
        '\u{0633}' => Forms { iso: Some('\u{FEB1}'), fin: Some('\u{FEB2}'), ini: Some('\u{FEB3}'), med: Some('\u{FEB4}') },
        '\u{0634}' => Forms { iso: Some('\u{FEB5}'), fin: Some('\u{FEB6}'), ini: Some('\u{FEB7}'), med: Some('\u{FEB8}') },
        '\u{0637}' => Forms { iso: Some('\u{FEC1}'), fin: Some('\u{FEC2}'), ini: Some('\u{FEC3}'), med: Some('\u{FEC4}') },
        '\u{0686}' => Forms { iso: Some('\u{FB7A}'), fin: Some('\u{FB7B}'), ini: Some('\u{FB7C}'), med: Some('\u{FB7D}') },
        '\u{062A}' => Forms { iso: Some('\u{FE95}'), fin: Some('\u{FE96}'), ini: Some('\u{FE97}'), med: Some('\u{FE98}') },
        '\u{0629}' => Forms { iso: Some('\u{FE93}'), fin: Some('\u{FE94}'), ini: None, med: None },
        '\u{0630}' => Forms { iso: Some('\u{FEAB}'), fin: Some('\u{FEAC}'), ini: None, med: None },
        '\u{062B}' => Forms { iso: Some('\u{FE99}'), fin: Some('\u{FE9A}'), ini: Some('\u{FE9B}'), med: Some('\u{FE9C}') },
        '\u{0648}' => Forms { iso: Some('\u{FEED}'), fin: Some('\u{FEEE}'), ini: None, med: None },
        '\u{0624}' => Forms { iso: Some('\u{FE85}'), fin: Some('\u{FE86}'), ini: None, med: None },
        '\u{064A}' => Forms { iso: Some('\u{FEF1}'), fin: Some('\u{FEF2}'), ini: Some('\u{FEF3}'), med: Some('\u{FEF4}') },
        '\u{0626}' => Forms { iso: Some('\u{FE89}'), fin: Some('\u{FE8A}'), ini: Some('\u{FE8B}'), med: Some('\u{FE8C}') },
        '\u{0638}' => Forms { iso: Some('\u{FEC5}'), fin: Some('\u{FEC6}'), ini: Some('\u{FEC7}'), med: Some('\u{FEC8}') },
        '\u{0632}' => Forms { iso: Some('\u{FEAF}'), fin: Some('\u{FEB0}'), ini: None, med: None },
        _ => return None,
    };
    Some(f)
}

fn alef_ligature(c: char) -> Option<(char, char)> {
    // (isolated, final) LAM WITH ALEF ligatures
    match c {
        '\u{0622}' => Some(('\u{FEF5}', '\u{FEF6}')),
        '\u{0623}' => Some(('\u{FEF7}', '\u{FEF8}')),
        '\u{0625}' => Some(('\u{FEF9}', '\u{FEFA}')),
        '\u{0627}' => Some(('\u{FEFB}', '\u{FEFC}')),
        _ => None,
    }
}

fn join_forward(c: char) -> bool {
    // Can this letter connect to the following letter? (has initial/medial forms)
    forms(c).map(|f| f.ini.is_some()).unwrap_or(false)
}

fn join_backward(c: char) -> bool {
    // Can this letter connect to the previous letter? (has final/medial forms)
    forms(c).map(|f| f.fin.is_some()).unwrap_or(false)
}

fn shape_run(chars: &[char]) -> String {
    let mut out: Vec<char> = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        // Lam + alef ligature
        if c == '\u{0644}' && i + 1 < chars.len() {
            if let Some((iso, fin)) = alef_ligature(chars[i + 1]) {
                let prev_joins = i > 0 && join_forward(chars[i - 1]);
                out.push(if prev_joins { fin } else { iso });
                i += 2;
                continue;
            }
        }
        let f = match forms(c) {
            Some(f) => f,
            None => {
                out.push(c);
                i += 1;
                continue;
            }
        };
        let prev_joins = i > 0 && join_forward(chars[i - 1]) && f.fin.is_some();
        let next_joins = i + 1 < chars.len() && join_backward(chars[i + 1]) && f.ini.is_some();
        let g = match (prev_joins, next_joins) {
            (true, true) => f.med.or(f.fin).or(f.ini).unwrap_or(c),
            (true, false) => f.fin.unwrap_or(c),
            (false, true) => f.ini.unwrap_or(c),
            (false, false) => f.iso.unwrap_or(c),
        };
        out.push(g);
        i += 1;
    }
    out.reverse();
    out.into_iter().collect()
}

fn mirror(c: char) -> char {
    match c {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        '}' => '{',
        '<' => '>',
        '>' => '<',
        other => other,
    }
}

pub fn has_arabic(text: &str) -> bool {
    text.chars().any(|c| forms(c).is_some())
}

fn fa_line(line: &str) -> String {
    if !has_arabic(line) {
        return line.to_string();
    }
    // Atoms: (text, is_ltr)
    let mut atoms: Vec<(String, bool)> = Vec::new();
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            atoms.push((" ".to_string(), true));
            i += 1;
        } else if forms(c).is_some() {
            let start = i;
            while i < chars.len() && forms(chars[i]).is_some() {
                i += 1;
            }
            let mut run = shape_run(&chars[start..i]);
            // Mirror any bracket that ended up inside an Arabic run (rare)
            run = run.chars().map(mirror).collect();
            atoms.push((run, false));
        } else {
            let start = i;
            while i < chars.len() && !chars[i].is_whitespace() && forms(chars[i]).is_none() {
                i += 1;
            }
            let s: String = chars[start..i].iter().collect();
            atoms.push((s, true));
        }
    }
    atoms.reverse();
    let mut out = String::with_capacity(line.len() + 8);
    for (s, ltr) in atoms {
        // Digits and Latin runs keep their internal order; standalone neutral
        // brackets in an RTL line are mirrored.
        if ltr && !s.chars().any(|c| c.is_ascii_alphanumeric() || ('\u{06F0}'..='\u{06F9}').contains(&c)) {
            for c in s.chars() {
                out.push(mirror(c));
            }
        } else {
            out.push_str(&s);
        }
    }
    out
}

/// Visual-order Persian text for epaint. Safe to call on any string.
pub fn fa(text: &str) -> String {
    if !has_arabic(text) {
        return text.to_string();
    }
    text.split('\n')
        .map(fa_line)
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latin_passthrough() {
        assert_eq!(fa("Deadlock"), "Deadlock");
    }

    #[test]
    fn persian_letters_join() {
        // سلام -> visual: م ا ل س (reversed, connected forms)
        let out = fa("سلام");
        assert_eq!(out.chars().count(), 4);
        assert!(!out.contains('س')); // base letter replaced by a presentation form
    }
}
