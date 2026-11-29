# mdbat

`cat` with superpowers: [mdcat] and [bat] fused into a single tool.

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

## Engine selection

mdbat picks an engine per input:

1. `--markdown` / `-m` renders every input with the mdcat engine.
2. `--no-markdown` / `-M`, or `--language` / `-l LANG` show every input with
   the bat engine (use `-M` to see markdown sources highlighted, with line
   numbers!).
3. Standard input (`-`) defaults to the mdcat engine.
4. Otherwise the file extension decides: markdown extensions get the mdcat
   engine, everything else the bat engine.

## Options

Engine selection:

* `-m, --markdown` — force the mdcat engine
* `-M, --no-markdown` — force the bat engine
* `-l, --language LANG` — syntax for the bat engine (implies `-M`)

Decorations (both engines):

* `-n, --line-numbers` — show line numbers for rendered Markdown or source code
* `--plain` — no file name header, grid, or line numbers

Highlighting themes (bat engine only; the mdcat engine always uses its default
theme):

* `-t, --theme THEME` — highlighting theme (see `mdbat --list-themes`)
* `--list-themes` — list available themes and exit

mdcat engine:

* `--local-only` — do not load remote resources (e.g. images)
* `--ansi` — skip terminal detection, use plain ANSI output

Output:

* `-p, --paginate` — always page, even into a pipe (default: page only if
  stdout is a terminal; the pager is spawned regardless, and a real pager
  like less just passes the bytes through, keeping decorations and colours)
* `-c, --no-colour` — disable all colours and styles
* `--columns N` — maximum number of columns
* `--detect-terminal` — print the detected terminal and exit
* `--fail` — exit on the first error
* `--completions SHELL` — print shell completions

The pager is taken from `$MDBAT_PAGER`, `$MDCAT_PAGER` or `$PAGER`, and
defaults to `less -R -F`.  One pager wraps the output of all inputs, so mixed
invocations page as a single document.

Markdown input is read as bytes with invalid UTF-8 shown as replacement
characters, so every file renders.

## Examples

```console
# Show a Markdown document, rendered
$ mdbat README.md

# Show Markdown source instead, with line numbers
$ mdbat -M -n README.md

# Read a diff from stdin (stdin defaults to markdown; force the bat engine)
$ git diff | mdbat -M

# Force a language for stdin
$ curl -s https://example.com/some.json | mdbat -l json

# Page everything explicitly
$ mdbat -p notes.md src/
```

## Building

From the repository root: `cargo build -p mdbat`.  Building requires `libcurl`.
See the [repository README](../../README.md#installing) for full install
instructions and [how mdbat works](../../README.md#how-it-works). mdbat is
not published to crates.io (`publish = false`): the crate name is taken and
the vendored crates keep their upstream names, so install from source.

## Licence

Like the rest of this repository: MPL-2.0 (and Apache-2.0 where noted), see
[LICENSE](LICENSE).  mdcat by Sebastian Wiesner and contributors; bat by David
Peter and contributors are used as libraries under their respective licences.
