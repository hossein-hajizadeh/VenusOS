//! Splitting a command line into commands, words and redirections.
//!
//! ```text
//! fs ls /apps | grep elf > list.txt
//! └── stage ─┘   └──── stage ─────┘
//! ```
//!
//! - Words are separated by spaces. Text in `"double"` or `'single'` quotes is one word, spaces
//!   and `|`, `<`, `>` included, and wildcards in it are not expanded.
//! - `|` joins two commands: the output of the left one is the input of the right one.
//! - `> file` sends a command's output to the file (emptied first), `>> file` adds it at the
//!   end, `< file` takes the input from the file. The operator may touch the word
//!   (`fs ls>list.txt`).
//! - `&` at the end runs the line in the background: the shell does not wait for it.
//!
//! Variables (`$NAME`) are put in before this, on the whole line, so a variable may also hold
//! a `|` or a `>`.

use alloc::{format, string::String, vec::Vec};

use super::{cwd, glob};

/// One command of a line: its words (the name first) and where its input and output go.
pub struct Stage {
    pub words: Vec<String>,
    /// `< file`: the absolute path.
    pub input: Option<String>,
    /// `> file` or `>> file`: the absolute path, and true for `>>`.
    pub output: Option<(String, bool)>,
}

enum Token {
    /// A word, and whether any of it was in quotes.
    Word(String, bool),
    Pipe,
    Input,
    Output,
    Append,
    Background,
}

/// The commands of `line`, in order; more than one if it has `|`. True if it ends with `&`.
pub fn parse(line: &str) -> Result<(Vec<Stage>, bool), String> {
    let mut background = false;
    let mut stages = Vec::new();
    let mut stage = Stage {
        words: Vec::new(),
        input: None,
        output: None,
    };
    let mut tokens = tokenize(line)?.into_iter();
    while let Some(token) = tokens.next() {
        match token {
            Token::Word(word, quoted) => {
                // Wildcards in the arguments, not in the command's name or in quotes.
                if quoted || stage.words.is_empty() {
                    stage.words.push(word);
                } else {
                    stage.words.extend(glob::expand_all(&[word.as_str()]));
                }
            }
            Token::Pipe => {
                if stage.words.is_empty() {
                    return Err(String::from("a `|` needs a command on its left"));
                }
                stages.push(core::mem::replace(
                    &mut stage,
                    Stage {
                        words: Vec::new(),
                        input: None,
                        output: None,
                    },
                ));
            }
            Token::Background => {
                if tokens.next().is_some() {
                    return Err(String::from("`&` goes at the end of a line"));
                }
                background = true;
                break;
            }
            redirect => {
                let (symbol, what) = match redirect {
                    Token::Input => ("<", "read"),
                    Token::Output => (">", "write"),
                    _ => (">>", "add to"),
                };
                let Some(Token::Word(path, _)) = tokens.next() else {
                    return Err(format!("`{}` needs the name of a file to {}", symbol, what));
                };
                let path = cwd::absolute(&path);
                match redirect {
                    Token::Input => stage.input = Some(path),
                    Token::Output => stage.output = Some((path, false)),
                    _ => stage.output = Some((path, true)),
                }
            }
        }
    }
    if stage.words.is_empty() {
        if !stages.is_empty() {
            return Err(String::from("a `|` needs a command on its right"));
        }
        if stage.input.is_some() || stage.output.is_some() {
            return Err(String::from("no command to redirect"));
        }
        if background {
            return Err(String::from("no command to run in the background"));
        }
    } else {
        stages.push(stage);
    }
    Ok((stages, background))
}

fn tokenize(line: &str) -> Result<Vec<Token>, String> {
    let mut tokens = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        let operator = match c {
            '|' => Some(Token::Pipe),
            '<' => Some(Token::Input),
            '&' => Some(Token::Background),
            '>' if chars.peek() == Some(&'>') => {
                chars.next();
                Some(Token::Append)
            }
            '>' => Some(Token::Output),
            _ => None,
        };
        if operator.is_some() || c.is_whitespace() {
            if in_word {
                tokens.push(Token::Word(core::mem::take(&mut word), quoted));
                in_word = false;
                quoted = false;
            }
            tokens.extend(operator);
            continue;
        }
        in_word = true;
        if c == '"' || c == '\'' {
            quoted = true;
            loop {
                match chars.next() {
                    Some(end) if end == c => break,
                    Some(inside) => word.push(inside),
                    None => return Err(format!("a {} quote is not closed", c)),
                }
            }
        } else {
            word.push(c);
        }
    }
    if in_word {
        tokens.push(Token::Word(word, quoted));
    }
    Ok(tokens)
}
