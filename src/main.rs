// Copyright (C) 2022 Martin Pitt <martin@piware.de>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.

use std::env;
use std::error::Error;
use std::io;
use std::path::PathBuf;
use std::process;

use chrono::prelude::*;
use rustyline::{error::ReadlineError, DefaultEditor};

use rtimelog::activity::{Activities, Grouping};
use rtimelog::commands::{Command, TimeMode};
use rtimelog::store::Timelog;

fn clear_screen() {
    print!("{esc}c", esc = 27 as char);
}

fn get_input(rl: &mut DefaultEditor) -> Result<String, ReadlineError> {
    match rl.readline("> ") {
        Ok(mut line) => {
            line.truncate(line.trim_end().len());
            Ok(line)
        }
        // ^C: like in a shell, abort the current input
        Err(ReadlineError::Interrupted) => Ok("".to_string()),
        // ^D: like in a shell, exit
        Err(ReadlineError::Eof) => Ok(":q".to_string()),
        Err(e) => Err(e),
    }
}

fn show_help() {
    println!(
        "
:w       - switch to weekly mode
:w<num>  - last <num> weeks
:d       - switch to daily mode
:d<num>  - last <num> days
:g<mode> - group activities: chronological, grouped (default), or project
           (part before the first \": \"); a unique prefix like \":gp\" is enough
:q       - quit
:h       - show this help
:e       - open timelog.txt in $EDITOR
^r       - history search (like in bash) through currently shown activities

Any other input is the description of a task that you just finished."
    );
}

fn show(timelog: &Timelog, mode: &TimeMode, grouping: Grouping, rl_editor: &mut DefaultEditor) {
    clear_screen();
    let today = Local::now().date_naive();
    let (period, entries) = match mode {
        TimeMode::Day(1) => (
            format!("today {}", Timelog::get_day_as_string(&today)),
            timelog.get_n_days(&today, 1),
        ),
        TimeMode::Day(n) => (
            format!("in the last {n} days"),
            timelog.get_n_days(&today, *n),
        ),
        TimeMode::Week(1) => (
            format!("this week {}", Timelog::get_week_as_string(&today)),
            timelog.get_n_weeks(&today, 1),
        ),
        TimeMode::Week(n) => (
            format!("in the last {n} weeks"),
            timelog.get_n_weeks(&today, *n),
        ),
    };
    println!("Work done {period} [{grouping}]:");

    let a = Activities::new_from_entries(entries, grouping);
    println!("{a}");

    rl_editor.clear_history().unwrap();
    for a in Timelog::get_history(entries) {
        rl_editor.add_history_entry(a).unwrap();
    }
}

fn show_prompt(timelog: &Timelog) -> Result<(), io::Error> {
    let since_last = timelog
        .get_n_days(&Local::now().date_naive(), 1)
        .last()
        .map(|e| Local::now().naive_local().signed_duration_since(e.stop));

    let since_str = match since_last {
        None => "no entries yet today".to_string(),
        Some(d) => format!(
            "{} h {} min since last entry",
            d.num_hours(),
            d.num_minutes() % 60
        ),
    };

    println!("\n{since_str}; type command (:h for help) or entry");
    Ok(())
}

// return the default editor on linux
#[cfg(target_os = "linux")]
fn default_editor() -> &'static str {
    "vi"
}

// return the default editor on windows
#[cfg(target_os = "windows")]
fn default_editor() -> &'static str {
    "start"
}

fn run_editor(fname: &PathBuf) {
    let editor = env::var("EDITOR").unwrap_or_else(|_| default_editor().to_string());
    println!("Running {}", editor);
    if let Err(e) = process::Command::new(&editor).arg(fname).status() {
        println!("Failed to run {} on {:?}: {:?}", editor, fname, e);
    }
}

// Load the default timelog file; if it is invalid, let the user fix it in the editor until it is
fn load_timelog(rl: &mut DefaultEditor) -> Result<Timelog, ReadlineError> {
    let path = Timelog::get_default_file();
    loop {
        match Timelog::new_from_file(&path) {
            Ok(timelog) => return Ok(timelog),
            Err(e) => {
                println!("Error in {}: {e}", path.display());
                match rl.readline("Press Enter to fix it in the editor, ^C to quit") {
                    Ok(_) => run_editor(&path),
                    Err(ReadlineError::Interrupted | ReadlineError::Eof) => process::exit(1),
                    Err(e) => return Err(e),
                }
            }
        }
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut readline = DefaultEditor::new()?;
    let mut timelog = load_timelog(&mut readline)?;
    let mut running = true;
    let mut time_mode = TimeMode::Day(1);
    let mut grouping = Grouping::Grouped;
    let mut do_show = true;

    while running {
        if do_show {
            show(&timelog, &time_mode, grouping, &mut readline);
        }
        do_show = true;
        show_prompt(&timelog)?;

        match Command::parse(get_input(&mut readline)?) {
            Command::Nothing => (),
            Command::Quit => running = false,
            Command::Help => {
                show_help();
                do_show = false;
            }
            Command::Edit => {
                run_editor(&timelog.filename.unwrap());
                timelog = load_timelog(&mut readline)?;
            }
            Command::SwitchMode(m) => time_mode = m,
            Command::SwitchGrouping(g) => grouping = g,
            Command::Add(a) => {
                timelog.add(a);
                timelog.save()?;
            }
            Command::Error(e) => {
                println!("Error: {e}");
                do_show = false;
            }
        }
    }
    Ok(())
}
