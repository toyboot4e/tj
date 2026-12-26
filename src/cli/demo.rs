use std::{
    io::{self, IsTerminal},
    sync::mpsc::{self, RecvTimeoutError},
    thread,
};

use clap::{Args, CommandFactory, builder::PossibleValuesParser};
use console::{Key, Term};

use super::{
    Cli, Error,
    columns::{Columns, Frame, List, page_size, wrap},
    screen::{Capture, Input, Screen, TICK, is_quit, read_inputs},
};
use crate::{
    demo::{RECORDINGS, highlight},
    style,
};

#[derive(Debug, Args)]
pub(super) struct Demo {
    /// Commands to print. Without any, you can browse them all in a terminal
    #[arg(value_parser = PossibleValuesParser::new(RECORDINGS.map(|(name, _)| name)))]
    commands: Vec<String>,
}

impl Demo {
    pub(super) fn run(&self) -> Result<(), Error> {
        if self.commands.is_empty() && io::stdout().is_terminal() && io::stdin().is_terminal() {
            return browse().map_err(Error::Terminal);
        }
        let chosen = RECORDINGS.iter().filter(|(name, _)| {
            self.commands.is_empty() || self.commands.iter().any(|command| command == name)
        });
        let texts: Vec<_> = chosen.map(|(_, recording)| colored(recording)).collect();
        print!("{}", texts.join("\n"));
        Ok(())
    }
}

/// Highlights the commands of a recording, or removes all colors if there should be none.
fn colored(recording: &str) -> String {
    let text = highlight(recording);
    if console::colors_enabled() {
        text
    } else {
        console::strip_ansi_codes(&text).into_owned()
    }
}

/// Shows the recordings until the user quits.
fn browse() -> io::Result<()> {
    let term = Term::stdout();
    let capture = Capture::new()?;
    let (sender, inputs) = mpsc::channel();
    let result = thread::scope(|scope| {
        scope.spawn(move || read_inputs(|input| sender.send(input).is_ok()));
        let mut view = View::default();
        let mut screen = Screen::default();
        let mut result = Ok(());
        loop {
            let (height, width) = term.size();
            let size = (height.into(), width.into());
            // The keys have to be read until the last one even if drawing fails.
            if result.is_ok() {
                result = screen.show(&term, size, view.draw(size));
            }
            match inputs.recv_timeout(TICK) {
                Ok(Input::Key(key)) if is_quit(&key) => break,
                Ok(Input::Key(key)) => view.press(&key, page_size(size.0)),
                Ok(Input::Mouse(mouse)) => {
                    view.columns.handle(mouse);
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        result
    });
    println!();
    drop(capture);
    result
}

#[derive(Default)]
struct View {
    selected: usize,
    columns: Columns,
}

impl View {
    fn press(&mut self, key: &Key, page: usize) {
        let chosen = self
            .columns
            .press(key, page, self.selected, RECORDINGS.len());
        self.selected = chosen.unwrap_or(self.selected);
    }

    /// Returns the lines of the screen, whose size is the height and the width.
    fn draw(&mut self, size: (usize, usize)) -> Vec<String> {
        let (name, recording) = RECORDINGS[self.selected];
        let list = List {
            names: RECORDINGS.iter().map(|(name, _)| *name).collect(),
            label_width: 0,
            selected: self.selected,
        };
        let width = list.text_width(size.1);
        self.columns.lines.clear();
        for line in colored(recording).lines() {
            wrap(line, width, &mut self.columns.lines);
        }
        let cli = Cli::command();
        let about = cli.find_subcommand(name).and_then(|c| c.get_about());
        let frame = Frame {
            title: style::dim("Real output of `tj` on made-up data"),
            headline: about.map_or_default(ToString::to_string),
            keys: style::keys(&[
                ("j/k", "command"),
                ("g/G", "ends"),
                ("space/^B", "page"),
                ("^D/^U", "half"),
                ("q", "quit"),
            ]),
        };
        self.columns.draw(size, &list, |_| String::new(), frame)
    }
}

#[cfg(test)]
mod tests;
