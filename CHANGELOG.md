# Changelog

All notable changes to mdbat will be documented in this file.

The format is based on [Keep a Changelog](http://keepachangelog.com/en/1.0.0/).
This project adheres to [Semantic Versioning](http://semver.org/spec/v2.0.0.html).

## [0.1.0] - 2026-11-29

First public release (alpha stage).

### Added

- mdbat, a tool fusing mdcat and [bat](https://github.com/sharkdp/bat):
  Markdown files (by extension, or with `--markdown`) are rendered with the
  mdcat engine, everything else is shown with the bat engine via
  `PrettyPrinter`.  mdbat shares one pager across all inputs, supports bat's
  themes (`--theme`, `--list-themes`), line numbers (`-n`), plain output
  (`--plain`), language overrides (`-l`), and mdcat's usual output options
  (`-p`, `-c`, `--columns`, `--local-only`, `--fail`, `--completions`).
  In a terminal both engines get bat's exact grid frame (file header, fixed
  line-number panel, `│` gutter border, `┬`/`┼`/`┴` rules); wrapped lines
  keep the frame with an empty number slot, and the markdown engine wraps at
  the reduced width so text never crosses the border.
  See `crates/mdbat/README.md` for details.
- Standalone workspace with vendored `mdcat` and `pulldown-cmark-mdcat`
  crates, carrying the local patches mdbat needs.
- `$MDBAT_PAGER` is honoured for the pager, before `$MDCAT_PAGER`/`$PAGER`.

### Changed

- The whole repository is MPL-2.0 (and Apache-2.0 where noted) now: the
  stray MIT licence file for `crates/mdbat` is replaced by an MPL-2.0 copy,
  and the crate metadata points at the mdbat repository instead of upstream
  mdcat.
- The line-number panel widens when a rendered document has more than
  9,999 lines, so the grid border stays aligned with the numbers.
- `--detect-terminal` reports the terminal that detection finds, instead of
  the pager's ANSI fallback when stdout is a terminal.
- Image rendering is parked for now: the `-P`/`--no-pager` option that
  bypassed the pager is gone (mdbat always pages in a terminal), and
  rendering no longer detects kitty and friends for output, so images
  never render, in a pager or a pipe; an image shows up as its path as a
  clickable link instead.  The rendering code itself stays in place for
  the feature's return, and `sample/showcase.md` and
  `sample/common-mark.md` no longer claim images.

### Fixed

- Wrapped OSC 8 links re-open on the continuation chunk, so the tail of a
  link stays clickable.
- An image shows its path as the text of the link it degrades to, instead
  of its alt text, so you can still see where the image points.  The alt
  text is suppressed; images nested in the alt text produce no output at
  all.
