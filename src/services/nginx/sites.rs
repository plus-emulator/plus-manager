use serde::Serialize;

const MAX_DEPTH: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Site {
    pub index: usize,
    pub names: Vec<String>,
    pub listen: Vec<String>,
    pub kind: Option<&'static str>,
    pub target: Option<String>,
    #[serde(skip)]
    span: (usize, usize),
}

impl Site {
    pub(super) fn proxy(index: usize, domain: String, listen: Vec<String>, port: Option<u16>) -> Self {
        Self {
            index,
            names: vec![domain],
            listen,
            kind: Some("proxy"),
            target: port.map(|port| format!("http://127.0.0.1:{port}")),
            span: (0, 0),
        }
    }
}

pub(super) fn remove_site(text: &str, site: &Site) -> String {
    let (start, end) = site.span;
    let line_start = text[..start].rfind('\n').map_or(0, |index| index + 1);
    let line_end = text[end..].find('\n').map_or(text.len(), |index| end + index + 1);
    if !text[line_start..start].trim().is_empty() || !text[end..line_end].trim().is_empty() {
        return format!("{}{}", &text[..start], &text[end..]);
    }

    let mut start = line_start;
    while start > 0 {
        let previous = text[..start - 1].rfind('\n').map_or(0, |index| index + 1);
        if !text[previous..start - 1].trim_start().starts_with('#') {
            break;
        }
        start = previous;
    }

    let mut end = line_end;
    if let Some(blank) = text[end..].find('\n')
        && text[end..end + blank].trim().is_empty()
    {
        end += blank + 1;
    }

    format!("{}{}", &text[..start], &text[end..])
}

pub fn sites(text: &str) -> Vec<Site> {
    let statements = parse(text);
    let mut servers = Vec::new();
    collect_servers(&statements, &mut servers);

    servers
        .into_iter()
        .enumerate()
        .map(|(index, server)| {
            let children = server.children.as_deref().unwrap_or_default();
            let names = children
                .iter()
                .filter(|child| child.name() == Some("server_name"))
                .flat_map(|child| child.words[1..].iter().cloned())
                .collect();
            let listen = children
                .iter()
                .filter(|child| child.name() == Some("listen"))
                .map(|child| child.words[1..].join(" "))
                .collect();
            let (kind, target) = target(children);

            Site {
                index,
                names,
                listen,
                kind,
                target,
                span: (server.start, server.end),
            }
        })
        .collect()
}

fn collect_servers<'a>(statements: &'a [Statement], servers: &mut Vec<&'a Statement>) {
    for statement in statements {
        match (statement.name(), &statement.children) {
            (Some("server"), Some(_)) => servers.push(statement),
            (Some("http"), Some(children)) => collect_servers(children, servers),
            _ => {}
        }
    }
}

fn target(children: &[Statement]) -> (Option<&'static str>, Option<String>) {
    let main = children
        .iter()
        .find(|statement| statement.words == ["location", "/"])
        .and_then(|location| location.children.as_deref());
    if let Some(found @ (Some(_), _)) = main.map(target_in) {
        return found;
    }

    target_in(children)
}

fn target_in(children: &[Statement]) -> (Option<&'static str>, Option<String>) {
    if let Some(proxy) = find(children, "proxy_pass") {
        return (Some("proxy"), proxy.words.get(1).cloned());
    }
    if let Some(redirect) = find(children, "return") {
        return match redirect.words.len() {
            0..=2 => (Some("status"), redirect.words.get(1).cloned()),
            _ => (Some("redirect"), redirect.words.last().cloned()),
        };
    }
    if let Some(root) = find(children, "root") {
        return (Some("files"), root.words.get(1).cloned());
    }

    (None, None)
}

fn find<'a>(statements: &'a [Statement], name: &str) -> Option<&'a Statement> {
    statements.iter().find_map(|statement| {
        if statement.name() == Some(name) {
            return Some(statement);
        }

        statement.children.as_deref().and_then(|children| find(children, name))
    })
}

#[derive(Debug)]
struct Statement {
    words: Vec<String>,
    children: Option<Vec<Statement>>,
    start: usize,
    end: usize,
}

impl Statement {
    fn name(&self) -> Option<&str> {
        self.words.first().map(String::as_str)
    }
}

#[derive(Debug)]
enum Token {
    Word(String, usize),
    End(usize),
    Open(usize),
    Close(usize),
}

fn tokens(text: &str) -> Vec<Token> {
    let bytes = text.as_bytes();
    let mut tokens = Vec::new();
    let mut index = 0;

    while index < bytes.len() {
        match bytes[index] {
            b'#' => {
                while index < bytes.len() && bytes[index] != b'\n' {
                    index += 1;
                }
            }
            byte if byte.is_ascii_whitespace() => index += 1,
            b';' => {
                tokens.push(Token::End(index));
                index += 1;
            }
            b'{' => {
                tokens.push(Token::Open(index));
                index += 1;
            }
            b'}' => {
                tokens.push(Token::Close(index));
                index += 1;
            }
            quote @ (b'"' | b'\'') => {
                let start = index;
                index += 1;
                let mut word = Vec::new();
                while index < bytes.len() && bytes[index] != quote {
                    if bytes[index] == b'\\' && index + 1 < bytes.len() {
                        index += 1;
                    }
                    word.push(bytes[index]);
                    index += 1;
                }
                index += 1;
                tokens.push(Token::Word(String::from_utf8_lossy(&word).into_owned(), start));
            }
            _ => {
                let start = index;
                while index < bytes.len()
                    && !bytes[index].is_ascii_whitespace()
                    && !matches!(bytes[index], b';' | b'{' | b'}' | b'"' | b'\'')
                {
                    if bytes[index] == b'\\' && index + 1 < bytes.len() {
                        index += 1;
                    }
                    index += 1;
                }
                tokens.push(Token::Word(text[start..index].to_owned(), start));
            }
        }
    }

    tokens
}

fn parse(text: &str) -> Vec<Statement> {
    let tokens = tokens(text);
    let mut position = 0;

    block(&tokens, &mut position, 0)
}

fn block(tokens: &[Token], position: &mut usize, depth: usize) -> Vec<Statement> {
    let mut statements = Vec::new();
    let mut words = Vec::new();
    let mut start = None;

    while let Some(token) = tokens.get(*position) {
        *position += 1;
        match token {
            Token::Word(word, at) => {
                start.get_or_insert(*at);
                words.push(word.clone());
            }
            Token::End(at) => {
                if let Some(start) = start.take() {
                    statements.push(Statement {
                        words: std::mem::take(&mut words),
                        children: None,
                        start,
                        end: at + 1,
                    });
                }
            }
            Token::Open(at) => {
                let begin = start.take().unwrap_or(*at);
                let children = if depth < MAX_DEPTH {
                    block(tokens, position, depth + 1)
                } else {
                    skip_block(tokens, position);
                    Vec::new()
                };
                let end = match tokens.get(*position - 1) {
                    Some(Token::Close(close)) => close + 1,
                    _ => *at + 1,
                };
                statements.push(Statement {
                    words: std::mem::take(&mut words),
                    children: Some(children),
                    start: begin,
                    end,
                });
            }
            Token::Close(_) => return statements,
        }
    }

    statements
}

fn skip_block(tokens: &[Token], position: &mut usize) {
    let mut open = 1;
    while let Some(token) = tokens.get(*position) {
        *position += 1;
        match token {
            Token::Open(_) => open += 1,
            Token::Close(_) if open == 1 => return,
            Token::Close(_) => open -= 1,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_inside_http_is_a_site() {
        let found = sites("http {\n  upstream app { server 127.0.0.1:1; }\n  server { server_name a.example; }\n}\n");

        assert_eq!(found.len(), 1);
        assert_eq!(found[0].names, vec!["a.example"]);
    }

    #[test]
    fn the_main_location_decides_what_a_site_does() {
        let found = sites(
            "server { server_name a.example;\n  location = /bench { proxy_pass http://127.0.0.1:1/bench; }\n  location / { proxy_pass http://127.0.0.1:2; }\n}",
        );

        assert_eq!(found[0].kind, Some("proxy"));
        assert_eq!(found[0].target.as_deref(), Some("http://127.0.0.1:2"));
    }

    #[test]
    fn a_status_return_has_no_url() {
        let found = sites("server { server_name a.example; return 444; }");

        assert_eq!(found[0].kind, Some("status"));
        assert_eq!(found[0].target.as_deref(), Some("444"));
    }
}
