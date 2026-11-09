// Copyright 2020 Sebastian Wiesner <sebastian@swsnr.de>
// Ported and fused for mdbat.

// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Argument parsing for mdbat, a fusion of [mdcat] and [bat].
//!
//! [mdcat]: https://github.com/swsnr/mdcat
//! [bat]: https://github.com/sharkdp/bat

use clap::ValueHint;
use clap_complete::Shell;

use mdcat::args::ResourceAccess;

fn after_help() -> &'static str {
    "mdbat is mdcat and bat fused into a single tool:

  * Markdown files (.md and friends) are rendered like mdcat(1) does,
    with inline links, images and terminal integration.
  * Everything else is shown like bat(1) does, with syntax highlighting.

Engine selection: --markdown wins over --no-markdown and --language, which
win over file extensions.  Standard input defaults to the markdown engine.

See 'man 1 mdcat' and 'man 1 bat' for the two halves of mdbat.
Report issues to <https://github.com/swsnr/mdcat>."
}

fn long_version() -> &'static str {
    concat!(
        env!("CARGO_PKG_VERSION"),
        "
Copyright (C) Sebastian Wiesner and contributors; bat by David Peter and contributors

This program is subject to the terms of the Mozilla Public License,
v. 2.0. If a copy of the MPL was not distributed with this file,
You can obtain one at http://mozilla.org/MPL/2.0/."
    )
}

/// Whether and how mdbat pages its output.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Paging {
    /// Always page, even when stdout is not a terminal.
    Always,
    /// Never page.
    Never,
    /// Page only when stdout is a terminal.
    Auto,
}

#[derive(Debug, clap::Parser)]
#[command(
    name = "mdbat",
    version,
    about = "cat for everything: markdown rendering (mdcat) + syntax highlighting (bat)",
    after_help = after_help(),
    long_version = long_version()
)]
pub struct Args {
    /// Files to show.  If - read from standard input instead.
    #[arg(default_value = "-", value_hint = ValueHint::FilePath)]
    pub filenames: Vec<String>,

    // Engine selection
    /// Render every input as markdown, with the mdcat engine.
    #[arg(short = 'm', long, conflicts_with_all = ["no_markdown", "language"])]
    pub markdown: bool,
    /// Never render as markdown; show every input with the bat engine.
    #[arg(short = 'M', long)]
    pub no_markdown: bool,
    /// Show inputs with the given syntax language, using the bat engine.
    ///
    /// Implies --no-markdown, and also applies to standard input.
    #[arg(short = 'l', long, value_name = "LANG")]
    pub language: Option<String>,

    // Decorations (both engines)
    /// Show line numbers, even without other decorations.
    #[arg(short = 'n', long)]
    pub line_numbers: bool,
    /// Disable all decorations: no file name header, grid, or line numbers.
    #[arg(long)]
    pub plain: bool,
    /// Use this highlighting theme for the bat engine.
    #[arg(short = 't', long, value_name = "THEME")]
    pub theme: Option<String>,
    /// List available highlighting themes and exit.
    #[arg(long)]
    pub list_themes: bool,

    // Markdown engine
    /// Do not load remote resources like images (markdown engine).
    #[arg(long)]
    pub local_only: bool,
    /// Skip terminal detection and only use ANSI formatting (markdown engine).
    #[arg(long = "ansi", conflicts_with = "no_colour")]
    pub ansi_only: bool,

    // Output handling
    /// Paginate output with a pager like less (default: only if stdout is a
    /// terminal).  Matches bat's `--paging=always`: when stdout is not a
    /// terminal, the pager degrades to plain output.
    #[arg(short = 'p', long, overrides_with = "no_pager")]
    pub paginate: bool,
    /// Do not paginate output.  Overrides an earlier --paginate.
    #[arg(short = 'P', long)]
    pub no_pager: bool,
    /// Disable all colours and other styles.
    #[arg(short = 'c', long, aliases = ["nocolour", "no-color", "nocolor"])]
    pub no_colour: bool,
    /// Maximum number of columns to use for output.
    #[arg(long, value_name = "N")]
    pub columns: Option<u16>,
    /// Print detected terminal name and exit.
    #[arg(long = "detect-terminal")]
    pub detect_and_exit: bool,
    /// Exit immediately if any error occurs processing an input file.
    #[arg(long = "fail")]
    pub fail_fast: bool,
    /// Generate completions for a shell to standard output and exit.
    #[arg(long)]
    pub completions: Option<Shell>,
}

impl Args {
    /// How to page output for these arguments.
    pub fn paging(&self) -> Paging {
        if self.paginate {
            Paging::Always
        } else if self.no_pager {
            Paging::Never
        } else {
            Paging::Auto
        }
    }

    /// Whether to force the markdown engine for all inputs.
    pub fn force_markdown(&self) -> bool {
        self.markdown
    }

    /// Whether to force the bat engine for all inputs.
    pub fn force_bat(&self) -> bool {
        self.no_markdown || self.language.is_some()
    }

    /// What resources the markdown engine may access.
    pub fn resource_access(&self) -> ResourceAccess {
        if self.local_only {
            ResourceAccess::LocalOnly
        } else {
            ResourceAccess::Remote
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Args;
    use clap::{CommandFactory, Parser};

    #[test]
    fn verify_app() {
        Args::command().debug_assert();
    }

    #[test]
    fn paging_flags() {
        use super::Paging;
        let args = Args::parse_from(["mdbat", "foo.md"]);
        assert_eq!(args.paging(), Paging::Auto);
        let args = Args::parse_from(["mdbat", "-p", "foo.md"]);
        assert_eq!(args.paging(), Paging::Always);
        let args = Args::parse_from(["mdbat", "-P", "foo.md"]);
        assert_eq!(args.paging(), Paging::Never);
        // Last flag wins, like in mdcat
        let args = Args::parse_from(["mdbat", "-p", "-P", "foo.md"]);
        assert_eq!(args.paging(), Paging::Never);
        let args = Args::parse_from(["mdbat", "-P", "-p", "foo.md"]);
        assert_eq!(args.paging(), Paging::Always);
    }

    #[test]
    fn engine_force_flags() {
        let args = Args::parse_from(["mdbat", "-m", "foo.rs"]);
        assert!(args.force_markdown());
        assert!(!args.force_bat());
        let args = Args::parse_from(["mdbat", "-M", "foo.md"]);
        assert!(args.force_bat());
        let args = Args::parse_from(["mdbat", "-l", "python", "foo.md"]);
        assert!(args.force_bat());
    }
}
