# pulldown-cmark-mdcat

[![Crates.io](https://img.shields.io/crates/v/pulldown-cmark-mdcat)](https://crates.io/crates/pulldown-cmark-mdcat)
[![docs.rs](https://img.shields.io/docsrs/pulldown-cmark-mdcat)](https://docs.rs/pulldown-cmark-mdcat)

Render [pulldown-cmark] events to a TTY.

This library backs the [mdcat] tool, and makes its rendering available to other crates.

It supports:

- All common mark syntax.
- Standard ANSI formatting with OCS-8 hyperlinks.
- Inline images on terminal emulators with either the iTerm2 or the Kitty protocol, as well as on Terminology.
- Jump marks in iTerm2.

It does not support commonmark footnote extension syntax.

[mdcat]: https://github.com/swsnr/mdcat
[pulldown-cmark]: https://github.com/raphlinus/pulldown-cmark

## License

Copyright Sebastian Wiesner <sebastian@swsnr.de>

Binaries are subject to the terms of the Mozilla Public
License, v. 2.0, see [LICENSE](LICENSE).

Most of the source is subject to the terms of the Mozilla Public
License, v. 2.0, see [LICENSE](LICENSE), unless otherwise noted;
some files are subject to the terms of the Apache 2.0 license,
see <http://www.apache.org/licenses/LICENSE-2.0>

## Local patches (mdbat fork)

This crate is vendored into the mdbat repository with small local patches:

- `Settings::mark_wrapped_continuations`: when enabled, every line that
  mdcat itself wrapped gets a `\u{16}` (SYN) marker prefix, so post-processors
  can tell wrapped continuation lines apart from regular lines.  Consumers
  must strip the marker again.  Note that a markdown input containing a raw
  `\u{16}` at the start of a line would be misdetected as a continuation.
- Removed the unused `Osc8Links` struct (upstream 2.7.1 fails to build on
  current Rust toolchains with `deny(warnings)`).
- Clippy fixes for current toolchains (`io::Error::other`,
  `next_back`, `is_some_and`, conditional `ErrorKind` import).

Upstream is unmaintained; the maintained fork lives at
<https://github.com/BIRSAx2/mdcat>.
