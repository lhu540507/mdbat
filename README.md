# mdbat

> [!IMPORTANT]
> This project is highly vibe-coded and is still in the **ALPHA** stage. there might be bugs. but it's still good to use.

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

## Showcase

`mdbat sample/showcase.md` in a terminal: the mdcat engine renders the
markdown, the bat grid frames it — `File:` header, line numbers, and the `│`
gutter; the `Rust` link is an OSC 8 hyperlink:

![Terminal showing mdbat rendering sample/showcase.md in bat's grid frame](showcase.png)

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

## Installing

Requirements:

* A Rust toolchain (`rustup`, or Arch's `rust` package).
* libcurl, for the markdown engine's remote resources — Arch: `curl`
  (`sudo pacman -S curl`), Debian/Ubuntu: `libcurl4-openssl-dev`. The binary
  links libcurl dynamically, so libcurl is also required at run time.
* A C toolchain and `pkg-config` to build the vendored dependencies.

Build from source and install the release binary:

```console
$ git clone https://github.com/lhu540507/mdbat.git
$ cd mdbat
$ cargo build --release
# install the binary somewhere on $PATH
$ install -m755 target/release/mdbat ~/.local/bin/
```

or let cargo copy it into `~/.cargo/bin`:

```console
$ cargo install --path crates/mdbat
```

Verify the install:

```console
$ mdbat --version
$ mdbat README.md
```

There is no distro package yet, so install from source as above. Shell
completions can be generated locally, e.g. `mdbat --completions bash`.

mdbat is **not published to crates.io**: the `mdbat` crate name is taken by
an unrelated project, and the vendored crates in this repository keep their
upstream names (`mdcat`, `pulldown-cmark-mdcat`), which their upstream
projects own — a crates.io release would need all three crates renamed, so
`publish = false` is set. Install from source as above.

## How it works

mdbat maps every input to one of two engines, renders it to ANSI text, adds
bat-style decorations, and streams everything through a single pager.

### Engines

Per input:

* `--markdown` forces the mdcat engine, `--no-markdown`/`--language` the bat
  engine; explicit flags win over detection.
* Standard input (`-`) defaults to the mdcat engine, like mdcat.
* Otherwise the file extension decides: `.md`, `.markdown`, `.mdown`, `.mkdn`,
  `.mkd`, `.mdx` go to the mdcat engine, everything else to the bat engine.

The markdown pipeline is: read the file (invalid UTF-8 becomes replacement
characters) → parse CommonMark (pulldown-cmark) → render to an ANSI string
(pulldown-cmark-mdcat: inline markup, OSC 8 links, syntect-highlighted code
blocks, word wrap) → post-process the rendered lines into bat's grid frame in
mdbat. The frame spans the full terminal width; only the text inside wraps.

The bat pipeline runs bat's `PrettyPrinter` in-process as a library with
settings mirroring bat's CLI (theme, line numbers, header, grid, wrap,
colours), writing into the same output. bat's git integration and application
features are deliberately compiled out, and the regex backend is fancy-regex,
so the whole binary shares one syntect.

### Output and paging

All inputs share one `mdcat::Output`: a single pager is spawned once and every
file streams through it, so mixed invocations page as one document. Paging is
always on with `-p`, and by default only when stdout is a terminal; forcing
`-p` into a pipe still spawns the pager (a real pager like less then just
passes the bytes through), so decorations and colours stay on. Decorations
and colours apply when writing to a terminal or a pager, and are dropped
otherwise; `--plain` disables the decorations explicitly.

### Terminal handling

* `--no-colour` selects the `Dumb` terminal program, `--ansi` or paging
  selects `Ansi` (colours and OSC 8 links, no terminal-specific protocols).
* Otherwise mdbat would detect the terminal program from the environment.
  Detection is parked (see Limitations), so output is always plain ANSI;
  `--detect-terminal` still reports what detection finds, as pure diagnostics.
* Terminal size and cell size are queried from the terminal; they drive wrap
  width and the number gutter. The gutter eats into the render width (markdown
  wraps at `columns - gutter`), and when the terminal is too narrow to fit the
  gutter plus a little content, the gutter is dropped, like bat.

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

## Limitations

* **No image rendering (parked).** Inline images never render, in a pager or
  in a pipe: an image shows up as its path (or URL) as the text of an OSC 8
  link, and no output path emits kitty/iTerm2 image sequences. Both the
  `-P`/`--no-pager` bypass and the terminal detection that would choose an
  image-capable terminal are gone (the detection line is commented out in
  `main.rs`); the rendering code itself stays in place, unit-tested, for the
  feature's return.
* **A pager cannot pass terminal-specific protocols through** — the deeper
  reason for the parking above: in a terminal mdbat always pages, so image
  sequences could never reach it anyway.
* **Piped output without `-p` is plain**: no file header, no grid, no line
  numbers unless `-n`, and the bat engine drops its colours. Markdown still
  renders its own inline styles, since its terminal is ANSI.
* **`--theme` only affects the bat engine**; markdown code blocks always use
  the mdcat default theme.
* **One pager for all inputs** — there is no per-file paging, and `--columns`
  caps the width for every input at once.
* **Remote resources need network access** (the markdown engine can load
  them; `--local-only` forbids them). With images parked, a remote image
  shows its URL as link text instead of being fetched and rendered.
* **Markdown line numbers count rendered lines, not source lines**: the
  markdown engine joins a paragraph's source lines into one rendered line,
  so a paragraph spanning several source lines gets a single number, and the
  terminal rows a wrapped rendered line occupies show the frame with a blank
  number slot (code blocks and list items get one number per rendered line).

## Licence

The whole repository is MPL-2.0 (and Apache-2.0 where noted), see
[LICENSE](LICENSE); [crates/mdbat](crates/mdbat) carries the same licence, as
it is a derivative of [mdcat].  [mdcat] and [pulldown-cmark-mdcat] are by
Sebastian Wiesner and contributors.  [bat] is used as a library under
MIT OR Apache-2.0.

[pulldown-cmark-mdcat]: https://github.com/swsnr/mdcat

## Thanks to

* mdcat: https://github.com/swsnr/mdcat
* bat: https://github.com/sharkdp/bat
