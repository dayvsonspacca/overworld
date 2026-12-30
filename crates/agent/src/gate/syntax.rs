//! Reads command lines of Bash and PowerShell, enough to know what they run.

mod words;

/// Deeper than this is not something an agent writes, and would overflow the stack.
const MAX_DEPTH: usize = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Dialect {
    Posix,
    /// Also good enough for `cmd`.
    PowerShell,
}

#[derive(Debug)]
pub(super) struct Parsed {
    pub(super) script: Script,
    /// Bodies of the here-documents.
    pub(super) inputs: Vec<String>,
}

pub(super) type Script = Vec<Item>;

#[derive(Debug)]
pub(super) struct Item {
    pub(super) step: Step,
    /// Runs in a process of its own, so a `cd` in it does not last.
    pub(super) isolated: bool,
    /// Reads what the item before it writes.
    pub(super) piped: bool,
}

#[derive(Debug)]
pub(super) enum Step {
    Command(Command),
    Group(Script),
}

#[derive(Debug, Default)]
pub(super) struct Command {
    pub(super) words: Vec<Word>,
    /// Files it writes to by redirection.
    pub(super) outputs: Vec<Word>,
    /// Which of `Parsed::inputs` it reads.
    pub(super) input: Option<usize>,
    /// Scripts inside the words, as in `$(...)`.
    pub(super) inner: Vec<Script>,
}

#[derive(Debug, Default)]
pub(super) struct Word {
    pub(super) parts: Vec<Part>,
    pub(super) quoted: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Part {
    Text(String),
    Variable(String),
    /// Only known by running it.
    Unknown,
}

impl Word {
    /// The text, when it is written as it is.
    pub(super) fn plain(&self) -> Option<&str> {
        match self.parts.as_slice() {
            [Part::Text(text)] if !self.quoted => Some(text),
            _ => None,
        }
    }

    fn text(&mut self, character: char) {
        if let Some(Part::Text(text)) = self.parts.last_mut() {
            text.push(character);
        } else {
            self.parts.push(Part::Text(character.into()));
        }
    }
}

/// `None` when the text does not make sense, or uses something too rare to be worth reading.
pub(super) fn parse(text: &str, dialect: Dialect) -> Option<Parsed> {
    let mut parser = Parser {
        text: text.chars().collect(),
        at: 0,
        dialect,
        depth: 0,
        inputs: Vec::new(),
        expected: Vec::new(),
    };
    let script = parser.script(None)?;
    Some(Parsed {
        script,
        inputs: parser.inputs,
    })
}

struct Parser {
    text: Vec<char>,
    at: usize,
    dialect: Dialect,
    depth: usize,
    inputs: Vec<String>,
    /// Here-documents that start on the next line.
    expected: Vec<HereDocument>,
}

struct HereDocument {
    input: usize,
    end: String,
    indented: bool,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.text.get(self.at).copied()
    }

    fn sees(&self, text: &str) -> bool {
        let mut at = self.at;
        text.chars().all(|character| {
            at += 1;
            self.text.get(at - 1) == Some(&character)
        })
    }

    fn take(&mut self, text: &str) -> bool {
        let sees = self.sees(text);
        if sees {
            self.at += text.chars().count();
        }
        sees
    }

    fn powershell(&self) -> bool {
        self.dialect == Dialect::PowerShell
    }

    fn blanks(&mut self) {
        let escape = if self.powershell() { "`" } else { "\\" };
        while matches!(self.peek(), Some(' ' | '\t' | '\r'))
            || self.sees(&format!("{escape}\n"))
            || (self.powershell() && self.peek() == Some(','))
        {
            self.at += if self.sees(escape) { 2 } else { 1 };
        }
    }

    /// Up to `end`, or to the end of the text.
    fn script(&mut self, end: Option<char>) -> Option<Script> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return None;
        }
        let mut script = Script::new();
        let mut piped = false;
        loop {
            self.blanks();
            let Some(next) = self.peek() else {
                self.depth -= 1;
                return end.is_none().then_some(script);
            };
            let isolate = |script: &mut Script| {
                if let Some(last) = script.last_mut() {
                    last.isolated = true;
                }
            };
            match next {
                _ if Some(next) == end => {
                    self.at += 1;
                    self.depth -= 1;
                    return Some(script);
                }
                '\n' => {
                    self.at += 1;
                    self.here_documents();
                }
                ';' => self.at += 1,
                '#' => self.comment(),
                '&' if self.take("&&") => {}
                // Runs in the background, or calls what comes next in PowerShell.
                '&' if !self.sees("&>") => {
                    self.at += 1;
                    if !self.powershell() {
                        isolate(&mut script);
                    }
                }
                '|' if self.take("||") => {}
                '|' => {
                    self.at += if self.sees("|&") { 2 } else { 1 };
                    isolate(&mut script);
                    piped = true;
                    continue;
                }
                '(' if self.take("((") => self.arithmetic()?,
                '(' | '{' if next == '(' || self.powershell() => {
                    self.at += 1;
                    let close = if next == '(' { ')' } else { '}' };
                    script.push(Item {
                        step: Step::Group(self.script(Some(close))?),
                        isolated: next == '(' && !self.powershell(),
                        piped,
                    });
                }
                ')' => return None,
                '}' if self.powershell() => return None,
                _ => script.push(Item {
                    step: Step::Command(self.command()?),
                    isolated: piped,
                    piped,
                }),
            }
            piped = false;
        }
    }

    fn command(&mut self) -> Option<Command> {
        const RESERVED: [&str; 14] = [
            "if", "then", "elif", "else", "fi", "while", "until", "do", "done", "!", "{", "}",
            "time", "coproc",
        ];
        let mut command = Command::default();
        loop {
            self.blanks();
            match self.peek() {
                None | Some('\n' | ';' | '|' | ')') => break,
                Some('}') if self.powershell() => break,
                Some('&') if !self.sees("&>") => break,
                Some('#') => {
                    self.comment();
                    break;
                }
                Some('(') if !self.powershell() => {
                    let named = command.words.len() == 1;
                    if named && self.take("()") {
                        // A function. Its body is judged as if it were called right here.
                        command.words.clear();
                    } else if named && self.take("((") {
                        self.arithmetic()?;
                    } else {
                        return None;
                    }
                    continue;
                }
                _ => {}
            }
            if self.redirection(&mut command)? {
                continue;
            }
            let word = self.word(&mut command.inner)?;
            command.words.push(word);
            if self.powershell() {
                continue;
            }
            match command.words.as_slice() {
                [first] => match first.plain() {
                    Some("case") => return None,
                    Some("[[") => {
                        while !self.take("]]") {
                            self.at += 1;
                            self.peek()?;
                        }
                    }
                    Some(word) if RESERVED.contains(&word) => command.words.clear(),
                    _ => {}
                },
                [first, _, open]
                    if first.plain() == Some("function") && open.plain() == Some("{") =>
                {
                    command.words.clear();
                }
                _ => {}
            }
        }
        Some(command)
    }

    /// Whether there was one.
    fn redirection(&mut self, command: &mut Command) -> Option<bool> {
        let start = self.at;
        if !self.take("&") {
            while self.peek().is_some_and(|next| next.is_ascii_digit())
                || (self.powershell() && self.sees("*>"))
            {
                self.at += 1;
            }
        }
        if self.sees("<(") || self.sees(">(") || !matches!(self.peek(), Some('<' | '>')) {
            self.at = start;
            return Some(false);
        }
        if self.take("<<<") || self.take("<&") {
            self.blanks();
            self.word(&mut command.inner)?;
        } else if self.take("<<") {
            let indented = self.take("-");
            self.blanks();
            let end = self.word(&mut Vec::new())?;
            let end = end.parts.iter().map(|part| match part {
                Part::Text(text) => text.clone(),
                Part::Variable(name) => format!("${name}"),
                Part::Unknown => String::new(),
            });
            self.expected.push(HereDocument {
                input: self.inputs.len(),
                end: end.collect(),
                indented,
            });
            command.input = Some(self.inputs.len());
            self.inputs.push(String::new());
        } else if self.take(">&") {
            self.blanks();
            let word = self.word(&mut command.inner)?;
            // `2>&1` only joins two outputs.
            let joins = word.plain().is_some_and(|text| {
                text.chars()
                    .all(|next| next.is_ascii_digit() || next == '-')
            });
            if !joins {
                command.outputs.push(word);
            }
        } else {
            let reads = self.sees("<") && !self.sees("<>");
            for operator in ["<>", ">>", ">|", ">", "<"] {
                if self.take(operator) {
                    break;
                }
            }
            self.blanks();
            let word = self.word(&mut command.inner)?;
            if !reads {
                command.outputs.push(word);
            }
        }
        Some(true)
    }

    fn arithmetic(&mut self) -> Option<()> {
        while !self.take("))") {
            self.peek()?;
            self.at += 1;
        }
        Some(())
    }

    fn comment(&mut self) {
        while self.peek().is_some_and(|next| next != '\n') {
            self.at += 1;
        }
    }

    /// Called at the start of a line.
    fn here_documents(&mut self) {
        for document in std::mem::take(&mut self.expected) {
            let mut body = String::new();
            while self.at < self.text.len() {
                let length = self.text[self.at..]
                    .iter()
                    .position(|next| *next == '\n')
                    .unwrap_or(self.text.len() - self.at);
                let line: String = self.text[self.at..self.at + length].iter().collect();
                self.at = (self.at + length + 1).min(self.text.len());
                let line = if document.indented {
                    line.trim_start_matches('\t')
                } else {
                    &line
                };
                if line == document.end {
                    break;
                }
                body.push_str(line);
                body.push('\n');
            }
            self.inputs[document.input] = body;
        }
    }
}
