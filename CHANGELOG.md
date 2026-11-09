# Changelog

All notable changes to mdbat will be documented in this file.

The format is based on [Keep a Changelog](http://keepachangelog.com/en/1.0.0/).
This project adheres to [Semantic Versioning](http://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- mdbat, a tool fusing mdcat and [bat](https://github.com/sharkdp/bat):
  Markdown files (by extension, or with `--markdown`) are rendered with the
  mdcat engine, everything else is shown with the bat engine via
  `PrettyPrinter`.  mdbat shares one pager across all inputs, supports bat's
  themes (`--theme`, `--list-themes`), line numbers (`-n`), plain output
  (`--plain`), language overrides (`-l`), and mdcat's usual output options
  (`-p`/`-P`, `-c`, `--columns`, `--local-only`, `--fail`, `--completions`).
  In a terminal both engines get bat's exact grid frame (file header, fixed
  line-number panel, `│` gutter border, `┬`/`┼`/`┴` rules); wrapped lines
  keep the frame with an empty number slot, and the markdown engine wraps at
  the reduced width so text never crosses the border.
  See `crates/mdbat/README.md` for details.
- Standalone workspace with vendored `mdcat` and `pulldown-cmark-mdcat`
  crates, carrying the local patches mdbat needs.
- `$MDBAT_PAGER` is honoured for the pager, before `$MDCAT_PAGER`/`$PAGER`.
