use std::env;
use std::fs;
use std::io::{self, BufRead, BufReader};
use std::process;

use serde::Deserialize;
use sim_api::{Command, Session};

#[derive(Deserialize)]
#[serde(untagged)]
enum Payload {
    Single(Command),
    Batch(Vec<Command>),
}

fn print_summary(session: &Session) {
    let json = serde_json::to_string(&session.get_summary()).unwrap_or_else(|e| {
        eprintln!("failed to serialize summary: {e}");
        process::exit(1);
    });
    println!("{json}");
}

fn run() -> Result<(), String> {
    let mut width: usize = 32;
    let mut height: usize = 32;
    let mut seed: u64 = 42;
    let mut terrain = false;
    let mut load_path: Option<String> = None;
    let mut input_path: Option<String> = None;
    let mut save_path: Option<String> = None;
    let mut every: Option<u64> = None;

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--width" => {
                let v = args.next().ok_or("missing value for --width")?;
                width = v.parse().map_err(|_| format!("invalid --width: {v}"))?;
            }
            "--height" => {
                let v = args.next().ok_or("missing value for --height")?;
                height = v.parse().map_err(|_| format!("invalid --height: {v}"))?;
            }
            "--seed" => {
                let v = args.next().ok_or("missing value for --seed")?;
                seed = v.parse().map_err(|_| format!("invalid --seed: {v}"))?;
            }
            "--terrain" => terrain = true,
            "--load" => {
                load_path = Some(args.next().ok_or("missing value for --load")?);
            }
            "--input" => {
                input_path = Some(args.next().ok_or("missing value for --input")?);
            }
            "--save" => {
                save_path = Some(args.next().ok_or("missing value for --save")?);
            }
            "--every" => {
                let v = args.next().ok_or("missing value for --every")?;
                every = Some(v.parse().map_err(|_| format!("invalid --every: {v}"))?);
            }
            other => return Err(format!("unknown flag: {other}")),
        }
    }

    let mut session = if let Some(path) = load_path {
        let data = fs::read_to_string(&path).map_err(|e| format!("read {path}: {e}"))?;
        Session::from_json(&data)?
    } else if terrain {
        Session::with_terrain(width, height, seed)
    } else {
        Session::new(width, height, seed)
    };

    let reader: Box<dyn BufRead> = if let Some(path) = input_path {
        let file = fs::File::open(&path).map_err(|e| format!("open {path}: {e}"))?;
        Box::new(BufReader::new(file))
    } else {
        Box::new(BufReader::new(io::stdin()))
    };

    let mut last_printed_tick: Option<u64> = None;

    for (line_no, line_res) in reader.lines().enumerate() {
        let line = line_res.map_err(|e| format!("read line {}: {e}", line_no + 1))?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let payload: Payload = serde_json::from_str(trimmed)
            .map_err(|e| format!("line {}: {e}", line_no + 1))?;
        let cmds = match payload {
            Payload::Single(c) => vec![c],
            Payload::Batch(v) => v,
        };

        for cmd in cmds {
            match (cmd, every) {
                (Command::Step { ticks }, Some(n)) if n > 0 => {
                    let mut rem = ticks;
                    while rem > 0 {
                        let to_next = n - (session.world.tick % n);
                        let chunk = (rem as u64).min(to_next) as u32;
                        session
                            .world
                            .apply_command(Command::Step { ticks: chunk })
                            .map_err(|e| format!("line {}: {e}", line_no + 1))?;
                        rem -= chunk;
                        if session.world.tick % n == 0 {
                            print_summary(&session);
                            last_printed_tick = Some(session.world.tick);
                        }
                    }
                }
                (c, _) => {
                    session
                        .world
                        .apply_command(c)
                        .map_err(|e| format!("line {}: {e}", line_no + 1))?;
                }
            }
        }

        if every == Some(0) {
            print_summary(&session);
            last_printed_tick = Some(session.world.tick);
        }
    }

    if last_printed_tick != Some(session.world.tick) {
        print_summary(&session);
    }

    if let Some(path) = save_path {
        let saved = session.to_json()?;
        fs::write(&path, saved).map_err(|e| format!("write {path}: {e}"))?;
    }

    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("sim-cli error: {e}");
        process::exit(1);
    }
}
