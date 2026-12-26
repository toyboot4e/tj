use clap::{Args, builder::PossibleValuesParser};

use crate::demo::{RECORDINGS, highlight};

#[derive(Debug, Args)]
pub(super) struct Demo {
    /// Commands to show [default: all]
    #[arg(value_parser = PossibleValuesParser::new(RECORDINGS.map(|(name, _)| name)))]
    commands: Vec<String>,
}

impl Demo {
    pub(super) fn run(&self) {
        let chosen = RECORDINGS.iter().filter(|(name, _)| {
            self.commands.is_empty() || self.commands.iter().any(|command| command == name)
        });
        let text: Vec<_> = chosen.map(|(_, recording)| highlight(recording)).collect();
        let text = text.join("\n");
        if console::colors_enabled() {
            print!("{text}");
        } else {
            print!("{}", console::strip_ansi_codes(&text));
        }
    }
}
