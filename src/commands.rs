// Copyright (C) 2023 Martin Pitt <martin@piware.de>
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

use std::fmt;

use strum::VariantArray;

use crate::activity::Grouping;

/**
 * Parse input as the name of an enum variant, or a unique prefix of one
 *
 * `what` names the kind of choice in error messages.
 */
pub fn parse_choice<T: VariantArray + Copy + fmt::Display>(
    input: &str,
    what: &str,
) -> Result<T, String> {
    let choices = T::VARIANTS;
    let names: Vec<String> = choices.iter().map(T::to_string).collect();
    if input.is_empty() {
        return Err(format!(
            "Missing {what}, choose one of: {}",
            names.join(", ")
        ));
    }
    // an exact match wins over longer choices with the same prefix
    if let Some(i) = names.iter().position(|n| n == input) {
        return Ok(choices[i]);
    }
    let matches: Vec<usize> = (0..names.len())
        .filter(|&i| names[i].starts_with(input))
        .collect();
    match matches[..] {
        [i] => Ok(choices[i]),
        [] => Err(format!(
            "Unknown {what} '{input}', choose one of: {}",
            names.join(", ")
        )),
        _ => Err(format!(
            "Ambiguous {what} '{input}', could be: {}",
            matches
                .iter()
                .map(|&i| names[i].as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

#[derive(PartialEq, Debug)]
pub enum TimeMode {
    Day(u32),
    Week(u32),
}

#[derive(PartialEq, Debug)]
pub enum Command {
    Nothing,
    Quit,
    Help,
    Edit,
    SwitchMode(TimeMode),
    SwitchGrouping(Grouping),
    Add(String),
    Error(String),
}

impl Command {
    pub fn parse(input: String) -> Command {
        match input.chars().next() {
            None => Command::Nothing,

            Some(':') => match input.as_str() {
                ":q" => Command::Quit,
                ":h" => Command::Help,
                ":e" => Command::Edit,
                ":w" => Command::SwitchMode(TimeMode::Week(1)),
                ":d" => Command::SwitchMode(TimeMode::Day(1)),

                _ => {
                    if let Some(arg) = input.strip_prefix(":d") {
                        match arg.parse::<u32>() {
                            Ok(n) => Command::SwitchMode(TimeMode::Day(n)),
                            Err(_) => Command::Error("Invalid day number".to_string()),
                        }
                    } else if let Some(arg) = input.strip_prefix(":w") {
                        match arg.parse::<u32>() {
                            Ok(week) => Command::SwitchMode(TimeMode::Week(week)),
                            Err(_) => Command::Error("Invalid week number".to_string()),
                        }
                    } else if let Some(arg) = input.strip_prefix(":g") {
                        parse_choice(arg, "grouping")
                            .map_or_else(Command::Error, Command::SwitchGrouping)
                    } else {
                        Command::Error("Unknown command".to_string())
                    }
                }
            },

            Some(_) => Command::Add(input),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(strum::VariantArray, strum::Display, Clone, Copy, PartialEq, Debug)]
    #[strum(serialize_all = "lowercase")]
    enum Fruit {
        Apple,
        Apricot,
        Banana,
        Ban,
    }

    #[test]
    fn test_parse_choice() {
        let parse = |input| parse_choice::<Fruit>(input, "fruit");

        // unique
        assert_eq!(parse("apple"), Ok(Fruit::Apple));
        assert_eq!(parse("apr"), Ok(Fruit::Apricot));
        assert_eq!(parse("bana"), Ok(Fruit::Banana));
        // exact match, even though it is a prefix of another choice
        assert_eq!(parse("ban"), Ok(Fruit::Ban));

        // ambiguous
        assert_eq!(
            parse("ap"),
            Err("Ambiguous fruit 'ap', could be: apple, apricot".to_string())
        );
        assert_eq!(
            parse("b"),
            Err("Ambiguous fruit 'b', could be: banana, ban".to_string())
        );

        // unknown
        let unknown = |input| {
            Err(format!(
                "Unknown fruit '{input}', choose one of: apple, apricot, banana, ban"
            ))
        };
        assert_eq!(parse("cherry"), unknown("cherry"));
        assert_eq!(parse("apples"), unknown("apples"));
        assert_eq!(parse("Apple"), unknown("Apple"));
        assert_eq!(parse(" apple"), unknown(" apple"));

        assert_eq!(
            parse(""),
            Err("Missing fruit, choose one of: apple, apricot, banana, ban".to_string())
        );
    }

    #[test]
    fn test_parse() {
        assert_eq!(Command::parse("".to_string()), Command::Nothing);
        assert_eq!(Command::parse(":q".to_string()), Command::Quit);
        assert_eq!(Command::parse(":h".to_string()), Command::Help);
        assert_eq!(Command::parse(":e".to_string()), Command::Edit);
        assert_eq!(
            Command::parse(":w".to_string()),
            Command::SwitchMode(TimeMode::Week(1))
        );
        assert_eq!(
            Command::parse(":w2".to_string()),
            Command::SwitchMode(TimeMode::Week(2))
        );
        assert_eq!(
            Command::parse(":d".to_string()),
            Command::SwitchMode(TimeMode::Day(1))
        );
        assert_eq!(
            Command::parse(":d7".to_string()),
            Command::SwitchMode(TimeMode::Day(7))
        );
        assert_eq!(
            Command::parse(":gchronological".to_string()),
            Command::SwitchGrouping(Grouping::Chronological)
        );
        assert_eq!(
            Command::parse(":gg".to_string()),
            Command::SwitchGrouping(Grouping::Grouped)
        );
        assert_eq!(
            Command::parse(":gpro".to_string()),
            Command::SwitchGrouping(Grouping::Project)
        );
        assert_eq!(
            Command::parse("foo".to_string()),
            Command::Add("foo".to_string())
        );
        // unknown command letter
        assert_eq!(
            Command::parse(":x".to_string()),
            Command::Error("Unknown command".to_string())
        );
        // trailing garbage
        assert_eq!(
            Command::parse(":e2".to_string()),
            Command::Error("Unknown command".to_string())
        );
        // invalid day/week args
        assert_eq!(
            Command::parse(":da".to_string()),
            Command::Error("Invalid day number".to_string())
        );
        assert_eq!(
            Command::parse(":w ".to_string()),
            Command::Error("Invalid week number".to_string())
        );
        // invalid grouping args
        assert_eq!(
            Command::parse(":g".to_string()),
            Command::Error(
                "Missing grouping, choose one of: chronological, grouped, project".to_string()
            )
        );
        assert_eq!(
            Command::parse(":gx".to_string()),
            Command::Error(
                "Unknown grouping 'x', choose one of: chronological, grouped, project".to_string()
            )
        );
        // no space, like :d<num>
        assert_eq!(
            Command::parse(":g p".to_string()),
            Command::Error(
                "Unknown grouping ' p', choose one of: chronological, grouped, project".to_string()
            )
        );
    }
}
