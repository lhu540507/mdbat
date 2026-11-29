# mdcat (vendored library subset)

This is a vendored, trimmed copy of [mdcat](https://github.com/swsnr/mdcat)
2.7.1 by Sebastian Wiesner and contributors (MPL-2.0, parts Apache-2.0),
carrying the library parts that [mdbat](../mdbat) builds on:

- `mdcat::output::Output` — stdout/pager handling (`$MDBAT_PAGER`, `$MDCAT_PAGER`, `$PAGER`, `less -R -F`)
- `mdcat::args::ResourceAccess` — local vs remote resource access flag type
- `mdcat::create_resource_handler` / `read_input` — resource plumbing

The `mdcat` command line binary is not part of this subset.  Local patches on
top of upstream 2.7.1:

- `Output` also honours `$MDBAT_PAGER` before `$MDCAT_PAGER`/`$PAGER`.

Upstream is unmaintained; the maintained fork lives at
<https://github.com/BIRSAx2/mdcat>.  Licence: MPL-2.0 (see the repository root
`LICENSE`), some files Apache-2.0.
- Default pager is `less -R -F` (ANSI-safe, exit when content fits one
  screen); upstream passes `-r`, which breaks `less`'s display tracking on
  coloured output — scrolling then appears to do nothing.
