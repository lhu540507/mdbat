// Copyright 2018-2020 Sebastian Wiesner <sebastian@swsnr.de>
// Fused with bat for mdbat.

// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

#![deny(warnings, clippy::all)]
#![forbid(unsafe_code)]

//! mdbat: show anything in the terminal.
//!
//! mdbat fuses [mdcat] and [bat]: it renders markdown files like `mdcat` does,
//! and shows every other file like `bat` does, with syntax highlighting.
//!
//! [mdcat]: https://github.com/swsnr/mdcat
//! [bat]: https://github.com/sharkdp/bat

use std::io::IsTerminal;

use clap::{CommandFactory, Parser};
use clap_complete::generate;
use mdcat::output::Output;
use pulldown_cmark_mdcat::terminal::{TerminalProgram, TerminalSize};
use pulldown_cmark_mdcat::{Settings, Theme};
use syntect::parsing::SyntaxSet;
use tracing::event;
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::EnvFilter;

mod args;
mod render;

use args::Paging;
use render::{BatOptions, Engine};

fn main() {
    // Initialize curl for remote resources of the markdown engine
    curl::init();

    // Setup tracing; disabled by default to keep the regular output clean.
    let filter = EnvFilter::builder()
        .with_default_directive(LevelFilter::OFF.into())
        .with_env_var("MDBAT_LOG")
        .from_env_lossy();
    tracing_subscriber::fmt::Subscriber::builder()
        .pretty()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();

    let args = args::Args::parse();
    event!(target: "mdbat::main", tracing::Level::TRACE, ?args, "mdbat arguments");

    if let Some(shell) = args.completions {
        let mut command = args::Args::command();
        generate(shell, &mut command, "mdbat", &mut std::io::stdout());
        std::process::exit(0);
    }

    if args.list_themes {
        let printer = bat::PrettyPrinter::new();
        for theme in printer.themes() {
            println!("{theme}");
        }
        std::process::exit(0);
    }

    if args.detect_and_exit {
        // Pure diagnostics: report the terminal that detection finds, not
        // the pager's ANSI fallback that rendering falls back to on a
        // terminal.
        let detected = if args.no_colour {
            TerminalProgram::Dumb
        } else if args.ansi_only {
            TerminalProgram::Ansi
        } else {
            TerminalProgram::detect()
        };
        println!("Terminal: {detected}");
        std::process::exit(0);
    }

    let stdout_is_tty = std::io::stdout().is_terminal();
    let paging = match args.paging() {
        Paging::Always => true,
        Paging::Auto => stdout_is_tty,
    };

    let terminal = if args.no_colour {
        TerminalProgram::Dumb
    } else if paging || args.ansi_only {
        // A pager won't support any terminal-specific features
        TerminalProgram::Ansi
    } else {
        // image rendering is parked for now
        // uncomment detect() when it comes back
        // until then always use plain ANSI so no path emits image protocols
        // hyperlinks still work
        // TerminalProgram::detect()
        TerminalProgram::Ansi
    };

    // Enable ANSI color processing on Windows
    #[cfg(windows)]
    anstyle_query::windows::enable_ansi_colors();

    let terminal_size = TerminalSize::detect().unwrap_or_default();
    let terminal_size = if let Some(max_columns) = args.columns {
        terminal_size.with_max_columns(max_columns)
    } else {
        terminal_size
    };

    let exit_code = match Output::new(paging) {
        Ok(mut output) => {
            let settings = Settings {
                terminal_capabilities: terminal.capabilities(),
                terminal_size,
                syntax_set: &SyntaxSet::load_defaults_newlines(),
                theme: Theme::default(),
                mark_wrapped_continuations: false,
            };
            event!(
                target: "mdbat::main",
                tracing::Level::TRACE,
                ?settings.terminal_size,
                ?settings.terminal_capabilities,
                "settings"
            );
            let resource_handler = match mdcat::create_resource_handler(args.resource_access()) {
                Ok(handler) => handler,
                // Without a resource handler we cannot render at all; exit
                // cleanly instead of panicking.
                Err(error) => {
                    eprintln!("Error: {error:#}");
                    std::process::exit(128);
                }
            };
            // Decorations for the bat engine: like bat, show them when we
            // write to a terminal or to a pager, unless --plain was given.
            let decorations = (stdout_is_tty || paging) && !args.plain;
            let single_stdin = args.filenames.len() == 1
                && args.filenames.first().map(String::as_str) == Some("-");
            let bat_options = BatOptions {
                language: args.language.as_deref(),
                theme: args.theme.as_deref(),
                line_numbers: args.line_numbers || decorations,
                header: decorations && !single_stdin,
                grid: decorations,
                rule: decorations && args.filenames.len() > 1,
                colored: !args.no_colour && (stdout_is_tty || paging),
                wrap: stdout_is_tty || paging,
                term_width: args.columns.map(usize::from),
            };
            // The markdown gutter eats into the render width: shrink the
            // columns the markdown engine wraps at, so gutter + wrapped text
            // never exceeds the terminal width (bat wraps at term_width
            // minus its panel, too).  Like bat, drop the panel entirely when
            // the terminal is too narrow to fit it plus a little content.
            let md_gutter =
                render::markdown_gutter_width(bat_options.line_numbers, bat_options.grid)
                    .filter(|&width| usize::from(terminal_size.columns) >= width + 10)
                    .unwrap_or(0);
            let md_line_numbers = md_gutter > 0;
            let md_grid = md_gutter > 0 && bat_options.grid;
            let md_settings = Settings {
                terminal_capabilities: settings.terminal_capabilities,
                terminal_size: terminal_size
                    .with_max_columns(terminal_size.columns.saturating_sub(md_gutter as u16)),
                syntax_set: settings.syntax_set,
                theme: settings.theme,
                // mdbat post-processes the render into bat's numbered grid
                // frame, so it needs to know which lines mdcat wrapped.
                mark_wrapped_continuations: true,
            };
            event!(target: "mdbat::main", tracing::Level::TRACE, md_gutter, ?md_settings.terminal_size, "markdown settings");
            args.filenames
                .iter()
                .try_fold(0, |code, filename| {
                    let engine = render::engine_for(filename, args.force_markdown(), args.force_bat());
                    event!(target: "mdbat::main", tracing::Level::DEBUG, filename, ?engine, "rendering");
                    let result = match engine {
                        Engine::Markdown => {
                            // Keep every error in `result` so the common
                            // error handler below prints the file name and
                            // honours --fail, just as it does for bat.
                            render::render_markdown_to_buffer(
                                filename,
                                &md_settings,
                                &resource_handler,
                            )
                            .and_then(|rendered| {
                                // Markdown gets bat-style decorations, too:
                                // a file header and line numbers for the
                                // rendered output, using the same colour
                                // policy as the bat engine.  The frame spans
                                // the full terminal width; only the text
                                // inside wraps narrower.
                                let decorations = render::MarkdownDecorations {
                                    header: if bat_options.header {
                                        Some(filename.as_str())
                                    } else {
                                        None
                                    },
                                    line_numbers: md_line_numbers,
                                    grid: md_grid,
                                    colored: bat_options.colored,
                                    term_width: usize::from(terminal_size.columns),
                                    cell: terminal_size.cell.map(|cell| (cell.x, cell.y)),
                                };
                                render::write_decorated_markdown(
                                    rendered,
                                    &decorations,
                                    output.writer(),
                                )
                                .or_else(|error| {
                                    if error.kind() == std::io::ErrorKind::BrokenPipe {
                                        event!(target: "mdbat::main", tracing::Level::TRACE, "Ignoring broken pipe");
                                        Ok(())
                                    } else {
                                        Err(error)
                                    }
                                })
                                .map_err(anyhow::Error::from)
                            })
                        }
                        Engine::Bat => {
                            render::print_with_bat(
                                output.writer(),
                                std::slice::from_ref(filename),
                                &bat_options,
                            )
                        }
                    };
                    result
                        .map(|_| code)
                        .or_else(|error| {
                            eprintln!("Error: {filename}: {error:#}");
                            if args.fail_fast {
                                Err(error)
                            } else {
                                Ok(1)
                            }
                        })
                })
                .unwrap_or(1)
        }
        Err(error) => {
            eprintln!("Error: {error:#}");
            128
        }
    };
    event!(target: "mdbat::main", tracing::Level::TRACE, "Exiting with final exit code {}", exit_code);
    std::process::exit(exit_code);
}
