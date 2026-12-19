use std::collections::HashMap;
use std::env;

#[derive(Debug, Clone)]
pub struct SimpleCommand {
    pub args: Vec<String>,
    pub stdin_file: Option<String>,
    pub stdout_file: Option<(String, bool)>, // (path, append)
}

#[derive(Debug, Clone)]
pub struct Pipeline {
    pub commands: Vec<SimpleCommand>,
    pub background: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChainOp {
    Always,
    And,
    Or,
}

#[derive(Debug, Clone)]
pub struct CommandChainItem {
    pub op_before: ChainOp,
    pub pipeline: Pipeline,
}

pub fn parse_line(input: &str, aliases: &HashMap<String, String>) -> Result<Vec<CommandChainItem>, String> {
    let tokens = tokenize(input)?;
    if tokens.is_empty() {
        return Ok(Vec::new());
    }

    let mut items = Vec::new();
    let mut current_op = ChainOp::Always;
    let mut current_cmds: Vec<SimpleCommand> = Vec::new();
    let mut cur_args: Vec<String> = Vec::new();
    let mut stdin_file: Option<String> = None;
    let mut stdout_file: Option<(String, bool)> = None;

    let mut idx = 0;
    while idx < tokens.len() {
        match tokens[idx].as_str() {
            "|" => {
                if cur_args.is_empty() {
                    return Err("syntax error near '|'".into());
                }
                current_cmds.push(finish_cmd(&mut cur_args, &mut stdin_file, &mut stdout_file, aliases));
                idx += 1;
            }
            ";" | "&&" | "||" | "&" => {
                let op_tok = tokens[idx].as_str();
                if !cur_args.is_empty() {
                    current_cmds.push(finish_cmd(&mut cur_args, &mut stdin_file, &mut stdout_file, aliases));
                }
                if !current_cmds.is_empty() {
                    items.push(CommandChainItem {
                        op_before: current_op,
                        pipeline: Pipeline {
                            commands: std::mem::take(&mut current_cmds),
                            background: op_tok == "&",
                        },
                    });
                }
                current_op = match op_tok {
                    "&&" => ChainOp::And,
                    "||" => ChainOp::Or,
                    _ => ChainOp::Always,
                };
                idx += 1;
            }
            "<" => {
                idx += 1;
                if idx >= tokens.len() {
                    return Err("expected filename after '<'".into());
                }
                stdin_file = Some(tokens[idx].clone());
                idx += 1;
            }
            ">" | ">>" => {
                let append = tokens[idx] == ">>";
                idx += 1;
                if idx >= tokens.len() {
                    return Err("expected filename after redirection".into());
                }
                stdout_file = Some((tokens[idx].clone(), append));
                idx += 1;
            }
            _ => {
                cur_args.push(tokens[idx].clone());
                idx += 1;
            }
        }
    }

    if !cur_args.is_empty() {
        current_cmds.push(finish_cmd(&mut cur_args, &mut stdin_file, &mut stdout_file, aliases));
    }
    if !current_cmds.is_empty() {
        items.push(CommandChainItem {
            op_before: current_op,
            pipeline: Pipeline {
                commands: current_cmds,
                background: false,
            },
        });
    }

    Ok(items)
}

fn finish_cmd(
    cur_args: &mut Vec<String>,
    stdin_file: &mut Option<String>,
    stdout_file: &mut Option<(String, bool)>,
    aliases: &HashMap<String, String>,
) -> SimpleCommand {
    let mut args = std::mem::take(cur_args);
    if let Some(first) = args.first() {
        if let Some(expansion) = aliases.get(first) {
            if let Ok(mut expanded) = tokenize(expansion) {
                expanded.extend(args.into_iter().skip(1));
                args = expanded;
            }
        }
    }
    SimpleCommand {
        args,
        stdin_file: stdin_file.take(),
        stdout_file: stdout_file.take(),
    }
}

fn tokenize(input: &str) -> Result<Vec<String>, String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut chars = input.chars().peekable();
    let mut in_single = false;
    let mut in_double = false;
    let mut has_token = false;

    while let Some(c) = chars.next() {
        if in_single {
            if c == '\'' {
                in_single = false;
            } else {
                cur.push(c);
            }
            continue;
        }
        if in_double {
            match c {
                '"' => in_double = false,
                '\\' => {
                    if let Some(next) = chars.next() {
                        cur.push(next);
                    }
                }
                '$' => expand_var(&mut chars, &mut cur),
                _ => cur.push(c),
            }
            continue;
        }

        match c {
            '#' if !has_token => break,
            ' ' | '\t' | '\r' | '\n' => {
                if has_token {
                    tokens.push(std::mem::take(&mut cur));
                    has_token = false;
                }
            }
            '\'' => {
                in_single = true;
                has_token = true;
            }
            '"' => {
                in_double = true;
                has_token = true;
            }
            '\\' => {
                has_token = true;
                if let Some(next) = chars.next() {
                    cur.push(next);
                }
            }
            '$' => {
                has_token = true;
                expand_var(&mut chars, &mut cur);
            }
            '~' if !has_token => {
                has_token = true;
                if matches!(chars.peek(), None | Some('/') | Some(' ') | Some('\t')) {
                    if let Ok(home) = env::var("HOME") {
                        cur.push_str(&home);
                    } else {
                        cur.push('~');
                    }
                } else {
                    cur.push('~');
                }
            }
            '|' | '&' | ';' | '<' | '>' => {
                if has_token {
                    tokens.push(std::mem::take(&mut cur));
                    has_token = false;
                }
                if (c == '|' && chars.peek() == Some(&'|'))
                    || (c == '&' && chars.peek() == Some(&'&'))
                    || (c == '>' && chars.peek() == Some(&'>'))
                {
                    let second = chars.next().unwrap();
                    tokens.push(format!("{c}{second}"));
                } else {
                    tokens.push(c.to_string());
                }
            }
            _ => {
                has_token = true;
                cur.push(c);
            }
        }
    }

    if in_single || in_double {
        return Err("unterminated quote".into());
    }
    if has_token {
        tokens.push(cur);
    }
    Ok(tokens)
}

fn expand_var(chars: &mut std::iter::Peekable<std::str::Chars<'_>>, out: &mut String) {
    let mut name = String::new();
    if chars.peek() == Some(&'{') {
        chars.next();
        while let Some(&ch) = chars.peek() {
            chars.next();
            if ch == '}' {
                break;
            }
            name.push(ch);
        }
    } else {
        while let Some(&ch) = chars.peek() {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                name.push(ch);
                chars.next();
            } else {
                break;
            }
        }
    }
    if name.is_empty() {
        out.push('$');
    } else if let Ok(val) = env::var(&name) {
        out.push_str(&val);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_pipeline_and_redirection() {
        let aliases = HashMap::new();
        let items = parse_line("echo 'hello nox' | grep nox > /tmp/out.txt", &aliases).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].pipeline.commands.len(), 2);
        assert_eq!(items[0].pipeline.commands[0].args, vec!["echo", "hello nox"]);
        assert_eq!(
            items[0].pipeline.commands[1].stdout_file,
            Some(("/tmp/out.txt".into(), false))
        );
    }
}
