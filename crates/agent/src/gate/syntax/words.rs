//! Words, with their quotes, variables and scripts inside.

use super::{Parser, Part, Script, Word};

impl Parser {
    /// `None` when there is no word where one is needed.
    pub(super) fn word(&mut self, inner: &mut Vec<Script>) -> Option<Word> {
        let start = self.at;
        let mut word = Word::default();
        if self.take("~") {
            let ends = |next: char| next.is_whitespace() || ";|&)/".contains(next);
            if self.peek().is_none_or(ends) || (self.powershell() && self.sees("\\")) {
                word.parts.push(Part::Variable("HOME".into()));
            } else {
                word.text('~');
            }
        }
        while let Some(next) = self.peek() {
            match next {
                _ if next.is_whitespace() => break,
                ';' | '|' | '&' => break,
                '<' | '>' if self.at == start && (self.take("<(") || self.take(">(")) => {
                    inner.push(self.script(Some(')'))?);
                    word.parts.push(Part::Unknown);
                }
                '<' | '>' => break,
                '@' if self.powershell() && self.at == start && self.here_string(&mut word) => {}
                ',' | '}' | ')' if self.powershell() => break,
                '(' | '{' if self.powershell() => {
                    self.at += 1;
                    let close = if next == '(' { ')' } else { '}' };
                    inner.push(self.script(Some(close))?);
                    word.parts.push(Part::Unknown);
                }
                '(' | ')' => break,
                '\'' => {
                    self.at += 1;
                    word.quoted = true;
                    self.single_quoted(&mut word)?;
                }
                '"' => {
                    self.at += 1;
                    word.quoted = true;
                    self.double_quoted(&mut word, inner)?;
                }
                '$' => self.dollar(&mut word, inner)?,
                '`' if !self.powershell() => self.backticks(&mut word, inner)?,
                '\\' if !self.powershell() => {
                    self.at += 1;
                    self.escaped(&mut word);
                }
                '`' => {
                    self.at += 1;
                    self.escaped(&mut word);
                }
                _ => {
                    self.at += 1;
                    word.text(next);
                }
            }
        }
        (self.at > start).then_some(word)
    }

    fn escaped(&mut self, word: &mut Word) {
        if let Some(next) = self.peek() {
            self.at += 1;
            if next != '\n' {
                word.text(next);
                // What was escaped is never special, just like what is quoted.
                word.quoted = true;
            }
        }
    }

    fn single_quoted(&mut self, word: &mut Word) -> Option<()> {
        self.empty(word);
        loop {
            let next = self.peek()?;
            self.at += 1;
            if next != '\'' {
                word.text(next);
            } else if self.powershell() && self.take("'") {
                word.text('\'');
            } else {
                return Some(());
            }
        }
    }

    fn double_quoted(&mut self, word: &mut Word, inner: &mut Vec<Script>) -> Option<()> {
        self.empty(word);
        loop {
            match self.peek()? {
                '"' => {
                    self.at += 1;
                    if !(self.powershell() && self.take("\"")) {
                        return Some(());
                    }
                    word.text('"');
                }
                '$' => self.dollar(word, inner)?,
                '`' if self.powershell() => {
                    self.at += 1;
                    self.escaped(word);
                }
                '`' => self.backticks(word, inner)?,
                '\\' if !self.powershell()
                    && ["\\\"", "\\$", "\\`", "\\\\", "\\\n"]
                        .iter()
                        .any(|escape| self.sees(escape)) =>
                {
                    self.at += 1;
                    self.escaped(word);
                }
                next => {
                    self.at += 1;
                    word.text(next);
                }
            }
        }
    }

    /// So that `""` is still a word with a text.
    fn empty(&self, word: &mut Word) {
        if word.parts.is_empty() {
            word.parts.push(Part::Text(String::new()));
        }
    }

    fn dollar(&mut self, word: &mut Word, inner: &mut Vec<Script>) -> Option<()> {
        self.at += 1;
        if self.take("((") {
            self.arithmetic()?;
            word.parts.push(Part::Unknown);
        } else if self.take("(") {
            inner.push(self.script(Some(')'))?);
            word.parts.push(Part::Unknown);
        } else if self.take("{") {
            let mut name = String::new();
            loop {
                let next = self.peek()?;
                self.at += 1;
                match next {
                    '}' => break,
                    // Something like `${X:-$(rm a)}`.
                    '(' | '`' => return None,
                    _ => name.push(next),
                }
            }
            word.parts.push(Part::Variable(name));
        } else if !word.quoted && !self.powershell() && self.take("'") {
            word.quoted = true;
            self.ansi_quoted(word)?;
        } else {
            let mut name = String::new();
            while let Some(next) = self.peek()
                && (next.is_alphanumeric()
                    || next == '_'
                    || (next == ':' && self.powershell())
                    || (name.is_empty() && "?@*#$!-".contains(next)))
            {
                name.push(next);
                self.at += 1;
                if !next.is_alphanumeric() && !"_:".contains(next) {
                    break;
                }
            }
            if name.is_empty() {
                word.text('$');
            } else {
                word.parts.push(Part::Variable(name));
            }
        }
        Some(())
    }

    /// The inside of `$'...'`.
    fn ansi_quoted(&mut self, word: &mut Word) -> Option<()> {
        self.empty(word);
        loop {
            let next = self.peek()?;
            self.at += 1;
            match next {
                '\'' => return Some(()),
                '\\' => {
                    let escaped = self.peek()?;
                    self.at += 1;
                    word.text(match escaped {
                        'n' => '\n',
                        't' => '\t',
                        other => other,
                    });
                }
                _ => word.text(next),
            }
        }
    }

    fn backticks(&mut self, word: &mut Word, inner: &mut Vec<Script>) -> Option<()> {
        self.at += 1;
        let mut script = Vec::new();
        loop {
            let next = self.peek()?;
            self.at += 1;
            match next {
                '`' => break,
                '\\' if matches!(self.peek(), Some('`' | '\\' | '$')) => {
                    script.extend(self.peek());
                    self.at += 1;
                }
                _ => script.push(next),
            }
        }
        // Read apart, sharing only the depth and the here-documents.
        let outer = (
            std::mem::replace(&mut self.text, script),
            std::mem::take(&mut self.at),
            std::mem::take(&mut self.expected),
        );
        let parsed = self.script(None);
        (self.text, self.at, self.expected) = outer;
        inner.push(parsed?);
        word.parts.push(Part::Unknown);
        Some(())
    }

    /// `@'` and `@"` of PowerShell, whose text ends with the same mark at the start of a line.
    fn here_string(&mut self, word: &mut Word) -> bool {
        let quote = match self.text.get(self.at + 1) {
            Some(quote @ ('\'' | '"')) => *quote,
            _ => return false,
        };
        let end = ['\n', quote, '@'];
        let rest = &self.text[self.at + 2..];
        let Some(length) = rest.windows(3).position(|window| window == end) else {
            return false;
        };
        word.quoted = true;
        word.parts.push(Part::Text(rest[..length].iter().collect()));
        self.at += 2 + length + 3;
        true
    }
}
