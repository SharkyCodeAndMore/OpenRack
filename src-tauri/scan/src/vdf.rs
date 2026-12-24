//! Valve's text format: `"key" "value"` pairs and `"key" { ... }` blocks.

#[derive(Debug, Clone)]
pub enum Node {
    Text(String),
    Map(Vec<(String, Node)>),
}

impl Node {
    pub fn get(&self, key: &str) -> Option<&Node> {
        match self {
            Node::Map(m) => m.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn at(&self, path: &[&str]) -> Option<&Node> {
        path.iter().try_fold(self, |n, k| n.get(k))
    }
    pub fn text(&self, key: &str) -> Option<&str> {
        match self.get(key)? {
            Node::Text(s) => Some(s),
            _ => None,
        }
    }
    pub fn entries(&self) -> &[(String, Node)] {
        match self {
            Node::Map(m) => m,
            _ => &[],
        }
    }
}

enum Tok {
    Text(String),
    Open,
    Close,
}

fn tokens(s: &str) -> Vec<Tok> {
    let mut out = Vec::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '{' => out.push(Tok::Open),
            '}' => out.push(Tok::Close),
            '/' if it.peek() == Some(&'/') => {
                for c in it.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
            }
            '"' => {
                let mut t = String::new();
                while let Some(c) = it.next() {
                    match c {
                        '"' => break,
                        '\\' => match it.next() {
                            Some('n') => t.push('\n'),
                            Some('t') => t.push('\t'),
                            Some(c) => t.push(c),
                            None => break,
                        },
                        c => t.push(c),
                    }
                }
                out.push(Tok::Text(t));
            }
            _ => {}
        }
    }
    out
}

pub fn parse(s: &str) -> Node {
    // An explicit stack, so a damaged file cannot overflow the call stack.
    let mut stack: Vec<(String, Vec<(String, Node)>)> = vec![(String::new(), Vec::new())];
    let mut key: Option<String> = None;
    for t in tokens(s) {
        match t {
            Tok::Text(t) => match key.take() {
                None => key = Some(t),
                Some(k) => stack.last_mut().unwrap().1.push((k, Node::Text(t))),
            },
            Tok::Open => stack.push((key.take().unwrap_or_default(), Vec::new())),
            Tok::Close => {
                key = None;
                if stack.len() > 1 {
                    let (k, m) = stack.pop().unwrap();
                    stack.last_mut().unwrap().1.push((k, Node::Map(m)));
                }
            }
        }
    }
    while stack.len() > 1 {
        let (k, m) = stack.pop().unwrap();
        stack.last_mut().unwrap().1.push((k, Node::Map(m)));
    }
    Node::Map(stack.pop().unwrap().1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_and_escaped() {
        let n = parse("\"a\"\n{ \"path\" \"D:\\\\Steam\" // note\n \"b\" { \"C\" \"1\" } }");
        assert_eq!(n.at(&["a"]).unwrap().text("path"), Some("D:\\Steam"));
        assert_eq!(n.at(&["A", "B"]).unwrap().text("c"), Some("1"));
    }

    #[test]
    fn damaged_file_does_not_panic() {
        parse("\"a\" { \"b\" { \"c\" \"d");
        parse("}}}} { { \"");
    }
}
