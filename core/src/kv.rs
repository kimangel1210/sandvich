//! 밸브 KeyValues(.res, 스킴, 무기 스크립트). `#base` 병합 규칙은 게임과 같다:
//! 먼저 나온 값이 이기고, 이름이 같은 블록은 재귀로 합친다.
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Text(String),
    Block(Block),
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Block(pub Vec<(String, Value)>);

impl Block {
    pub fn get(&self, k: &str) -> Option<&Value> {
        self.0.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)).map(|(_, v)| v)
    }
    pub fn text(&self, k: &str) -> Option<&str> {
        match self.get(k)? {
            Value::Text(t) => Some(t),
            _ => None,
        }
    }
    pub fn block(&self, k: &str) -> Option<&Block> {
        match self.get(k)? {
            Value::Block(b) => Some(b),
            _ => None,
        }
    }
    pub fn blocks(&self) -> impl Iterator<Item = (&str, &Block)> {
        self.0.iter().filter_map(|(k, v)| match v {
            Value::Block(b) => Some((k.as_str(), b)),
            _ => None,
        })
    }
    pub fn block_mut(&mut self, k: &str) -> &mut Block {
        let at = self.0.iter().position(|(n, v)| n.eq_ignore_ascii_case(k) && matches!(v, Value::Block(_)));
        let at = at.unwrap_or_else(|| {
            self.0.push((k.into(), Value::Block(Block::default())));
            self.0.len() - 1
        });
        match &mut self.0[at].1 {
            Value::Block(b) => b,
            _ => unreachable!(),
        }
    }
    pub fn set(&mut self, k: &str, v: impl Into<String>) {
        let v = Value::Text(v.into());
        match self.0.iter_mut().find(|(n, _)| n.eq_ignore_ascii_case(k)) {
            Some(e) => e.1 = v,
            None => self.0.push((k.into(), v)),
        }
    }
    fn merge(&mut self, other: &Block) {
        for (k, v) in &other.0 {
            match self.0.iter_mut().find(|(n, _)| n.eq_ignore_ascii_case(k)) {
                None => self.0.push((k.clone(), v.clone())),
                Some((_, Value::Block(a))) => {
                    if let Value::Block(b) = v {
                        a.merge(b)
                    }
                }
                _ => {}
            }
        }
    }
    pub fn write(&self, depth: usize, out: &mut String) {
        let pad = "\t".repeat(depth);
        for (k, v) in &self.0 {
            match v {
                Value::Text(t) => out.push_str(&format!("{pad}\"{k}\"\t\"{t}\"\r\n")),
                Value::Block(b) => {
                    out.push_str(&format!("{pad}\"{k}\"\r\n{pad}{{\r\n"));
                    b.write(depth + 1, out);
                    out.push_str(&format!("{pad}}}\r\n"));
                }
            }
        }
    }
}

pub struct File {
    /// 최상위 블록 이름
    pub name: String,
    pub root: Block,
}

struct Token {
    text: String,
    quoted: bool,
}

fn tokens(s: &str) -> Vec<Token> {
    let (mut out, c) = (vec![], s.trim_start_matches('\u{feff}').chars().collect::<Vec<_>>());
    let mut i = 0;
    while i < c.len() {
        let start = i + 1;
        match c[i] {
            '"' => {
                i = start;
                while i < c.len() && c[i] != '"' {
                    i += 1;
                }
                out.push(Token { text: c[start..i].iter().collect(), quoted: true });
                i += 1;
            }
            '/' if c.get(i + 1) == Some(&'/') => {
                while i < c.len() && c[i] != '\n' {
                    i += 1;
                }
            }
            '{' | '}' => {
                out.push(Token { text: c[i].into(), quoted: false });
                i += 1;
            }
            x if x.is_whitespace() || x == '\0' => i += 1,
            x => {
                let from = i;
                while i < c.len() && !(c[i].is_whitespace() || "{}\"".contains(c[i])) {
                    i += 1;
                    if x == '[' && c[i - 1] == ']' {
                        break;
                    }
                }
                out.push(Token { text: c[from..i].iter().collect(), quoted: false });
            }
        }
    }
    out
}

/// `[$WIN32]` 같은 조건을 Windows PC 기준으로 계산한다.
fn applies(cond: &str) -> bool {
    cond.trim_matches(['[', ']']).split("||").any(|any| {
        any.split("&&").all(|t| {
            let t = t.trim();
            let (no, name) = t.strip_prefix('!').map_or((false, t), |n| (true, n));
            matches!(&*name.to_ascii_uppercase(), "$WIN32" | "$WINDOWS" | "$WIN64") != no
        })
    })
}

struct Parser {
    t: Vec<Token>,
    i: usize,
    bases: Vec<String>,
}
impl Parser {
    fn cond(&mut self) -> bool {
        match self.t.get(self.i) {
            Some(t) if !t.quoted && t.text.starts_with('[') => {
                self.i += 1;
                applies(&self.t[self.i - 1].text)
            }
            _ => true,
        }
    }
    fn block(&mut self, depth: usize) -> Block {
        let mut b = Block::default();
        while let Some(k) = self.t.get(self.i) {
            self.i += 1;
            if !k.quoted && k.text == "}" {
                break;
            }
            let key = k.text.clone();
            let before = self.cond();
            let Some(v) = self.t.get(self.i) else { break };
            self.i += 1;
            let value = if !v.quoted && v.text == "{" {
                if depth > 64 {
                    break;
                }
                Value::Block(self.block(depth + 1))
            } else {
                Value::Text(v.text.clone())
            };
            let after = self.cond();
            match value {
                Value::Text(p) if key.eq_ignore_ascii_case("#base") || key.eq_ignore_ascii_case("#include") => self.bases.push(p),
                v if before && after => b.0.push((key, v)),
                _ => {}
            }
        }
        b
    }
}

pub fn parse(text: &str) -> (Block, Vec<String>) {
    let mut p = Parser { t: tokens(text), i: 0, bases: vec![] };
    (p.block(0), p.bases)
}

pub fn decode(bytes: &[u8]) -> String {
    match bytes {
        [0xff, 0xfe, rest @ ..] => {
            String::from_utf16_lossy(&rest.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())
        }
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// `a/b/../c` → `a/c`. 허드 폴더 밖으로 나가는 경로는 `None`.
pub fn normalize(path: &str) -> Option<String> {
    let mut out: Vec<&str> = vec![];
    let path = path.replace('\\', "/");
    for p in path.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                out.pop()?;
            }
            p => out.push(p),
        }
    }
    Some(out.join("/"))
}

/// 파일과 `#base`로 이어진 파일을 모두 읽어 합친다.
pub fn load(read: &dyn Fn(&str) -> Option<Vec<u8>>, path: &str) -> Option<File> {
    fn go(read: &dyn Fn(&str) -> Option<Vec<u8>>, path: &str, seen: &mut HashSet<String>) -> Option<File> {
        if seen.len() > 400 || !seen.insert(path.to_lowercase()) {
            return None;
        }
        let (top, bases) = parse(&decode(&read(path)?));
        let mut file = match top.0.into_iter().find_map(|(k, v)| match v {
            Value::Block(b) => Some((k, b)),
            _ => None,
        }) {
            Some((name, root)) => File { name, root },
            None => File { name: String::new(), root: Block::default() },
        };
        let dir = path.rsplit_once('/').map_or("", |(d, _)| d);
        for b in bases {
            if let Some(f) = normalize(&format!("{dir}/{b}")).and_then(|p| go(read, &p, seen)) {
                file.root.merge(&f.root);
                if file.name.is_empty() {
                    file.name = f.name;
                }
            }
        }
        seen.remove(&path.to_lowercase());
        Some(file)
    }
    go(read, path, &mut HashSet::new())
}
