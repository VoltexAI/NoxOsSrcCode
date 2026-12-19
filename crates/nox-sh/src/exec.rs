use std::fs::{File, OpenOptions};
use std::process::{Child, Command, Stdio};

use crate::builtins::{try_builtin, ShellState};
use crate::parser::{ChainOp, CommandChainItem, Pipeline, SimpleCommand};

pub fn execute_chain(items: &[CommandChainItem], state: &mut ShellState) -> i32 {
    let mut status = state.last_status;
    for item in items {
        let should_run = match item.op_before {
            ChainOp::Always => true,
            ChainOp::And => status == 0,
            ChainOp::Or => status != 0,
        };
        if !should_run {
            continue;
        }
        status = execute_pipeline(&item.pipeline, state);
        state.last_status = status;
        if state.should_exit {
            break;
        }
    }
    status
}

fn execute_pipeline(pipeline: &Pipeline, state: &mut ShellState) -> i32 {
    if pipeline.commands.is_empty() {
        return 0;
    }

    // Single command with no redirection can run as a direct built-in
    if pipeline.commands.len() == 1 && !pipeline.background {
        let cmd = &pipeline.commands[0];
        if cmd.stdin_file.is_none() && cmd.stdout_file.is_none() {
            if let Some(code) = try_builtin(&cmd.args, state) {
                return code;
            }
        }
    }

    let mut children: Vec<Child> = Vec::new();
    let mut prev_stdout: Option<Stdio> = None;

    for (i, sc) in pipeline.commands.iter().enumerate() {
        let is_last = i + 1 == pipeline.commands.len();
        match spawn_command(sc, prev_stdout.take(), !is_last) {
            Ok((child, next_stdin)) => {
                if is_last {
                    children.push(child);
                } else {
                    prev_stdout = next_stdin;
                    children.push(child);
                }
            }
            Err(e) => {
                eprintln!("nox-sh: {e}");
                for mut ch in children {
                    let _ = ch.kill();
                    let _ = ch.wait();
                }
                return 127;
            }
        }
    }

    if pipeline.background {
        if let Some(last) = children.last() {
            println!("[bg] pid {}", last.id());
        }
        return 0;
    }

    let mut last_code = 0;
    for mut ch in children {
        if let Ok(st) = ch.wait() {
            last_code = st.code().unwrap_or(1);
        }
    }
    last_code
}

fn spawn_command(
    sc: &SimpleCommand,
    piped_stdin: Option<Stdio>,
    pipe_stdout: bool,
) -> Result<(Child, Option<Stdio>), String> {
    let Some(program) = sc.args.first() else {
        return Err("empty command".into());
    };
    let mut cmd = Command::new(program);
    cmd.args(&sc.args[1..]);

    if let Some(stdin_path) = &sc.stdin_file {
        let f = File::open(stdin_path).map_err(|e| format!("{stdin_path}: {e}"))?;
        cmd.stdin(Stdio::from(f));
    } else if let Some(p_in) = piped_stdin {
        cmd.stdin(p_in);
    }

    if pipe_stdout {
        cmd.stdout(Stdio::piped());
    } else if let Some((out_path, append)) = &sc.stdout_file {
        let f = OpenOptions::new()
            .create(true)
            .write(true)
            .append(*append)
            .truncate(!*append)
            .open(out_path)
            .map_err(|e| format!("{out_path}: {e}"))?;
        cmd.stdout(Stdio::from(f));
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("{program}: command failed ({e})"))?;
    let next_in = if pipe_stdout {
        child.stdout.take().map(Stdio::from)
    } else {
        None
    };
    Ok((child, next_in))
}
