# mdbat

*markdown for bat* — `cat` with superpowers: [mdcat] and [bat] fused into a single tool.

[mdcat]: https://github.com/swsnr/mdcat
[bat]: https://github.com/sharkdp/bat

```
$ mdbat README.md        # rendered like mdcat does
$ mdbat src/main.rs      # highlighted like bat does
$ mdbat notes.md todo.py # mixed inputs, one pager
```

Markdown files (`.md`, `.markdown`, `.mdown`, `.mkdn`, `.mkd`, `.mdx`) are
rendered with the **mdcat engine**: nice CommonMark rendering for terminals,
inline links, and code block highlighting via syntect.  Everything else is shown with the **bat engine**
(bat as a library): syntax highlighting, line numbers, a file name header, and
a grid, just like `bat` would show it.

Both engines get bat-style decorations in a terminal (or a pager): a
`File: <name>` header and line numbers, framed exactly like bat's grid — a
`│` separator between the number gutter and the content, `┬`/`┼`/`┴`
junctions in the horizontal rules, and wrapped lines keep the frame with an
empty number slot:

```text
─────┬──────────────────
     │ File: sample.md
─────┼──────────────────
   1 │ rendered line one
     │ wrapped continuation
   2 │ next rendered line
─────┴──────────────────
```

Use `--plain` for undecorated output, `-n` to force line numbers, `-c` to
drop all colours.

See [crates/mdbat/README.md](crates/mdbat/README.md) for the full option list,
engine selection rules, and examples.

## Layout

This repository is a standalone Cargo workspace (no dependency on an external
mdcat checkout):

| Crate | Purpose |
|-------|---------|
| [`crates/mdbat`](crates/mdbat) | the `mdbat` tool itself |
| [`crates/mdcat`](crates/mdcat) | vendored mdcat library subset (output/pager, resources), plus local patches |
| [`crates/pulldown-cmark-mdcat`](crates/pulldown-cmark-mdcat) | vendored terminal renderer, plus local patches |

Local patches carried on top of the vendored upstream sources:

- `Settings::mark_wrapped_continuations` lets mdbat tell mdcat-wrapped
  continuation lines apart, so they get bat's empty-number grid slot.
- `Output` honours `$MDBAT_PAGER` before `$MDCAT_PAGER`/`$PAGER`.
- Fix an upstream build failure on current Rust toolchains (`Osc8Links`
  dead code) and current clippy lints.

## Building

Run `cargo build --release`.  Building requires `libcurl` (used by the
markdown engine for remote resources).

Install with:

```console
$ cargo install --path crates/mdbat
```

## Pager

The pager is taken from `$MDBAT_PAGER`, `$MDCAT_PAGER` or `$PAGER`, and
defaults to `less -R -F`.  One pager wraps the output of all inputs, so mixed
invocations page as a single document.

A pager cannot pass terminal-specific protocols through, and mdbat always
pages in a terminal, so **mdbat does not render images**: an image shows up
as its path in a clickable link, so you still see where the image points.
Piped output is plain ANSI as well.  The image rendering code is parked for
now; the `-P`/`--no-pager` option that used to bypass the pager is gone
until the feature returns.

## Licence

The whole repository is MPL-2.0 (and Apache-2.0 where noted), see
[LICENSE](LICENSE); [crates/mdbat](crates/mdbat) carries the same licence, as
it is a derivative of [mdcat].  [mdcat] and [pulldown-cmark-mdcat] are by
Sebastian Wiesner and contributors.  [bat] is used as a library under
MIT OR Apache-2.0.

[pulldown-cmark-mdcat]: https://github.com/swsnr/mdcat
