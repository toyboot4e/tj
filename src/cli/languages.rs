use clap::{
    Args,
    builder::{PossibleValue, PossibleValuesParser},
};
use console::style;

use crate::{
    language::{self, Description},
    style::code,
};

#[derive(Debug, Args)]
pub(super) struct Languages {
    /// Languages to show, by name or file extension [default: all]
    #[arg(value_parser = names(), ignore_case = true)]
    languages: Vec<String>,
}

fn names() -> PossibleValuesParser {
    let names = language::descriptions().into_iter();
    PossibleValuesParser::new(names.map(|d| PossibleValue::new(d.name).aliases(d.aliases)))
}

impl Languages {
    pub(super) fn run(&self) {
        let is_chosen = |description: &Description| {
            self.languages.is_empty()
                || self.languages.iter().any(|name| description.has_name(name))
        };
        let chosen = language::descriptions().into_iter().filter(is_chosen);
        let text: Vec<_> = chosen.map(|description| show(&description)).collect();
        print!("{}", text.join("\n"));
    }
}

fn show(description: &Description) -> String {
    let title = format!("{}\n", style(description.name).bold());
    let fields = description.fields.iter().map(|(label, lines)| {
        let lines = lines.iter().map(|line| {
            let line = code(line, console::colors_enabled());
            format!("    {line}\n")
        });
        format!("  {label}:\n{}", lines.collect::<String>())
    });
    title + &fields.collect::<String>()
}
