//! Bloc `Table` : tableau GFM éditable cellule par cellule.



#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Align {
    #[default]
    None,
    Left,
    Center,
    Right,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Table {
    pub header: Vec<String>,
    pub align: Vec<Align>,
    pub rows: Vec<Vec<String>>,
    /// lignes vides (et fin de bloc) après le tableau
    pub tail: String,
    /// la dernière ligne du tableau se terminait par `\n`
    pub final_nl: bool,
}

fn split_row(line: &str) -> Vec<String> {
    let t = line.trim();
    let t = t.strip_prefix('|').unwrap_or(t);
    let t = if t.ends_with('|') && !t.ends_with("\\|") {
        &t[..t.len() - 1]
    } else {
        t
    };
    let mut cells = vec![];
    let mut cur = String::new();
    let mut esc = false;
    let mut wiki = false; // dans `[[…]]` : un `|` non échappé sépare la cible de l'alias, pas les cellules
    let chars: Vec<char> = t.chars().collect();
    for (i, &ch) in chars.iter().enumerate() {
        if !esc {
            if ch == '[' && chars.get(i + 1) == Some(&'[') && chars[i + 2..].windows(2).any(|w| w == [']', ']']) {
                wiki = true;
            } else if ch == ']' && chars.get(i + 1) == Some(&']') {
                wiki = false;
            }
        }
        if esc {
            if ch != '|' {
                cur.push('\\');
            }
            cur.push(ch);
            esc = false;
        } else if ch == '\\' {
            esc = true;
        } else if ch == '|' && !wiki {
            cells.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(ch);
        }
    }
    if esc {
        cur.push('\\');
    }
    cells.push(cur.trim().to_string());
    cells
}

fn parse_align(cell: &str) -> Option<Align> {
    let c = cell.trim();
    let (l, r) = (c.starts_with(':'), c.ends_with(':'));
    let core = c.trim_matches(':');
    if core.is_empty() || !core.chars().all(|x| x == '-') {
        return None;
    }
    Some(match (l, r) {
        (true, true) => Align::Center,
        (true, false) => Align::Left,
        (false, true) => Align::Right,
        _ => Align::None,
    })
}

pub fn parse(src: &str) -> Option<Table> {
    let mut lines = vec![];
    let mut consumed = 0;
    for l in src.split_inclusive('\n') {
        if l.trim().is_empty() {
            break;
        }
        lines.push(l);
        consumed += l.len();
    }
    if lines.len() < 2 {
        return None;
    }
    let header = split_row(lines[1 - 1]);
    let align: Vec<Align> = split_row(lines[1])
        .iter()
        .map(|c| parse_align(c))
        .collect::<Option<_>>()?;
    let n = header.len();
    if align.len() != n {
        return None;
    }
    let rows = lines[2..]
        .iter()
        .map(|l| {
            let mut r = split_row(l);
            r.resize(n, String::new());
            r
        })
        .collect();
    Some(Table {
        header,
        align,
        rows,
        tail: src[consumed..].to_string(),
        final_nl: lines.last().is_some_and(|l| l.ends_with('\n')),
    })
}

fn esc(c: &str) -> String {
    c.replace('\n', " ").replace('|', "\\|")
}

impl Table {
    pub fn ncols(&self) -> usize {
        self.header.len()
    }

    pub fn compose(&self) -> String {
        let n = self.ncols();
        let cells = |r: &[String]| r.iter().map(|c| esc(c)).collect::<Vec<_>>();
        let head = cells(&self.header);
        let body: Vec<Vec<String>> = self.rows.iter().map(|r| cells(r)).collect();
        let w: Vec<usize> = (0..n)
            .map(|c| {
                std::iter::once(&head[c])
                    .chain(body.iter().map(|r| &r[c]))
                    .map(|s| s.chars().count())
                    .max()
                    .unwrap_or(0)
                    .max(3)
            })
            .collect();
        let row = |r: &[String]| {
            let parts: Vec<String> = r
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let pad = w[i] - c.chars().count();
                    match self.align[i] {
                        Align::Right => format!("{}{c}", " ".repeat(pad)),
                        Align::Center => {
                            format!("{}{c}{}", " ".repeat(pad / 2), " ".repeat(pad - pad / 2))
                        }
                        _ => format!("{c}{}", " ".repeat(pad)),
                    }
                })
                .collect();
            format!("| {} |", parts.join(" | "))
        };
        let delim: Vec<String> = (0..n)
            .map(|i| {
                let d = "-".repeat(w[i]);
                match self.align[i] {
                    Align::Left => format!(":{}", &d[1..]),
                    Align::Right => format!("{}:", &d[1..]),
                    Align::Center => format!(":{}:", &d[2..]),
                    Align::None => d,
                }
            })
            .collect();
        let mut lines = vec![row(&head), format!("| {} |", delim.join(" | "))];
        lines.extend(body.iter().map(|r| row(r)));
        format!(
            "{}{}{}",
            lines.join("\n"),
            if self.final_nl || !self.tail.is_empty() {
                "\n"
            } else {
                ""
            },
            self.tail
        )
    }

    pub fn cell_mut(&mut self, r: usize, c: usize) -> &mut String {
        if r == 0 {
            &mut self.header[c]
        } else {
            &mut self.rows[r - 1][c]
        }
    }

    pub fn add_row(&mut self, at: usize) {
        self.rows
            .insert(at.min(self.rows.len()), vec![String::new(); self.ncols()]);
    }

    pub fn add_col(&mut self, at: usize) {
        let at = at.min(self.ncols());
        self.header.insert(at, String::new());
        self.align.insert(at, Align::None);
        self.rows
            .iter_mut()
            .for_each(|r| r.insert(at, String::new()));
    }

    pub fn remove_row(&mut self, r: usize) {
        if r >= 1 && r <= self.rows.len() {
            self.rows.remove(r - 1);
        }
    }

    pub fn remove_col(&mut self, c: usize) {
        if self.ncols() > 1 && c < self.ncols() {
            self.header.remove(c);
            self.align.remove(c);
            self.rows.iter_mut().for_each(|r| {
                r.remove(c);
            });
        }
    }
}




#[cfg(test)]
mod tests {
    use super::*;

    const SRC: &str = "| a | b |\n|---|:-:|\n| 1 | x \\| y |\n\nfin\n";

    #[test]
    fn parse_basic() {
        let t = parse(SRC).unwrap();
        assert_eq!(t.header, ["a", "b"]);
        assert_eq!(t.align, [Align::None, Align::Center]);
        assert_eq!(t.rows, [["1", "x | y"]]);
        assert_eq!(t.tail, "\nfin\n");
    }

    #[test]
    fn compose_is_stable() {
        let t = parse(SRC).unwrap();
        let s = t.compose();
        assert_eq!(parse(&s).unwrap(), t);
        assert!(s.contains("x \\| y"));
        assert!(s.ends_with("\n\nfin\n"));
        // composer deux fois donne le même texte
        assert_eq!(parse(&s).unwrap().compose(), s);
    }

    #[test]
    fn row_col_ops() {
        let mut t = parse("| a | b |\n|---|---|\n| 1 | 2 |\n").unwrap();
        t.add_row(1);
        t.add_col(1);
        assert_eq!((t.rows.len(), t.ncols()), (2, 3));
        t.remove_col(1);
        t.remove_row(1);
        assert_eq!((t.rows.len(), t.ncols()), (1, 2));
        let s = t.compose();
        assert!(parse(&s).is_some());
    }

    #[test]
    fn invalid_is_none() {
        assert!(parse("| a |\n| b |\n").is_none());
        assert!(parse("seul\n").is_none());
    }
}

#[cfg(test)]
mod wiki_tests {
    use super::*;
    #[test]
    fn wikilink_alias_pipe_stays_in_cell() {
        let t = parse("| a | b |\n|---|---|\n| x | un [[cible|alias]] fin |\n").unwrap();
        assert_eq!(t.rows[0], vec!["x", "un [[cible|alias]] fin"]);
        assert!(t.compose().contains("[[cible\\|alias]]"));
        let t2 = parse(&t.compose()).unwrap();
        assert_eq!(t2.rows[0][1], "un [[cible|alias]] fin");
    }
}
