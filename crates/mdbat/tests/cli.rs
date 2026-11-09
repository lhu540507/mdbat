// Copyright 2020 Sebastian Wiesner <sebastian@swsnr.de>
// Fused for mdbat.

// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Test the command line interface of mdbat.

#![deny(warnings, clippy::all)]

mod cli {
    use std::io::Write as _;
    use std::process::{Command, Output, Stdio};

    fn mdbat() -> Command {
        Command::new(env!("CARGO_BIN_EXE_mdbat"))
    }

    fn run_mbat<I, S>(args: I) -> Output
    where
        I: IntoIterator<Item = S>,
        S: AsRef<std::ffi::OsStr>,
    {
        mdbat().args(args).output().unwrap()
    }

    #[test]
    fn show_help() {
        let output = run_mbat(["--help"]);
        let stdout = std::str::from_utf8(&output.stdout).unwrap();
        assert!(
            output.status.success(),
            "non-zero exit code: {:?}",
            output.status,
        );
        assert!(output.stderr.is_empty());
        assert!(stdout.contains("Usage:"));
        assert!(stdout.contains("mdcat") && stdout.contains("bat"));
    }

    #[test]
    fn list_themes() {
        let output = run_mbat(["--list-themes"]);
        let stdout = std::str::from_utf8(&output.stdout).unwrap();
        assert!(
            output.status.success(),
            "non-zero exit code: {:?}",
            output.status
        );
        assert!(!stdout.is_empty(), "expected at least one theme");
    }

    #[test]
    fn renders_markdown_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sample.md");
        std::fs::write(&file, "# Hello mdbat\n\nSome *markdown* text.\n").unwrap();
        let output = run_mbat([file.to_str().unwrap(), "-P"]);
        let stdout = std::str::from_utf8(&output.stdout).unwrap();
        assert!(
            output.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(stdout.contains("Hello mdbat"), "got: {stdout}");
        assert!(stdout.contains("markdown"), "got: {stdout}");
    }

    #[test]
    fn markdown_line_numbers() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sample.md");
        std::fs::write(&file, "# One\n\nTwo\n").unwrap();
        let output = run_mbat(["-n", "-c", file.to_str().unwrap(), "-P"]);
        let stdout = std::str::from_utf8(&output.stdout).unwrap();
        assert!(
            output.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        // Rendered markdown, numbered like bat does.  mdcat prefixes a
        // heading with a visible heading marker, so check number and content
        // independently instead of assuming source-like text.
        assert!(stdout.contains("1 "), "got: {stdout}");
        assert!(stdout.contains("3 Two"), "got: {stdout}");
    }

    #[test]
    fn markdown_file_header() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sample.md");
        std::fs::write(&file, "# One\n").unwrap();
        // -p forces paging; PAGER=cat keeps the test hermetic and passes
        // everything straight through.
        let output = mdbat()
            .args(["-p", file.to_str().unwrap()])
            .env("PAGER", "cat")
            .output()
            .unwrap();
        let stdout = std::str::from_utf8(&output.stdout).unwrap();
        assert!(
            output.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(stdout.contains("File: "), "got: {stdout}");
        assert!(stdout.contains("sample.md"), "got: {stdout}");
    }

    #[test]
    fn mbat_pager_env_is_honoured() {
        // $MDBAT_PAGER takes precedence over $PAGER; a broken command must
        // fail loudly instead of silently printing to stdout.
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sample.md");
        std::fs::write(&file, "# One\n").unwrap();
        let output = mdbat()
            .args(["-p", file.to_str().unwrap()])
            .env("MDBAT_PAGER", "definitely-not-a-real-pager-command")
            .env("PAGER", "cat")
            .output()
            .unwrap();
        assert!(
            !output.status.success(),
            "expected failure with broken pager"
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("Failed to spawn pager"), "got: {stderr}");
    }

    #[test]
    fn invalid_utf8_markdown_still_renders() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("binary-ish.md");
        std::fs::write(&file, b"# Title\n\ninvalid: \xff\xfe bytes\n").unwrap();
        let output = run_mbat(["-c", "-P", file.to_str().unwrap()]);
        let stdout = std::str::from_utf8(&output.stdout).unwrap();
        assert!(
            output.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(stdout.contains("Title"), "got: {stdout}");
        assert!(
            stdout.contains('\u{fffd}'),
            "expected replacement characters, got: {stdout}"
        );
    }

    #[test]
    fn markdown_grid_vertical_line() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sample.md");
        std::fs::write(&file, "# One\nTwo\n").unwrap();
        // Decorations on (paging), uncoloured so the grid characters are
        // easy to assert on.
        let output = mdbat()
            .args(["-p", "-c", file.to_str().unwrap()])
            .env("PAGER", "cat")
            .output()
            .unwrap();
        let stdout = std::str::from_utf8(&output.stdout).unwrap();
        assert!(
            output.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            stdout.contains('\u{2502}'),
            "expected vertical grid line, got: {stdout}"
        );
        assert!(
            stdout.contains('\u{252c}'),
            "expected header junction, got: {stdout}"
        );
        assert!(
            stdout.contains('\u{2534}'),
            "expected footer junction, got: {stdout}"
        );
    }

    #[test]
    fn markdown_text_stays_inside_grid() {
        // A long paragraph that the markdown engine must wrap; every wrapped
        // line must keep its gutter, so nothing crosses the grid.
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("long.md");
        std::fs::write(&file, format!("{}\n", "word ".repeat(60))).unwrap();
        let output = mdbat()
            .args(["-p", "-c", file.to_str().unwrap()])
            .env("PAGER", "cat")
            .output()
            .unwrap();
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert!(
            output.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        for line in stdout.lines() {
            let inside = line.starts_with('\u{2500}') // grid rules
                || line.starts_with("    \u{2502} ")  // header File line
                || line.contains(" \u{2502} ")        // numbered content
                || line.trim().is_empty();
            assert!(inside, "text crossed the grid: {line:?}");
        }
    }

    #[test]
    fn stdin_defaults_to_markdown() {
        let mut child = mdbat()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(b"# From stdin\n")
            .unwrap();
        let output = child.wait_with_output().unwrap();
        let stdout = std::str::from_utf8(&output.stdout).unwrap();
        assert!(
            output.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(stdout.contains("From stdin"), "got: {stdout}");
    }

    #[test]
    fn highlights_code_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sample.py");
        std::fs::write(&file, "print('hello mdbat')\n").unwrap();
        // Piped output: no decorations, so pass -n explicitly to check the
        // bat engine ran.
        let output = run_mbat([file.to_str().unwrap(), "-n", "-P"]);
        let stdout = std::str::from_utf8(&output.stdout).unwrap();
        assert!(
            output.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(stdout.contains("hello mdbat"), "got: {stdout}");
        assert!(
            stdout.contains('1'),
            "expected a line number, got: {stdout}"
        );
    }

    #[test]
    fn no_markdown_shows_markdown_source() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("plain.md");
        std::fs::write(&file, "# Just text\n").unwrap();
        let output = run_mbat(["-M", "-n", file.to_str().unwrap(), "-P"]);
        let stdout = std::str::from_utf8(&output.stdout).unwrap();
        assert!(
            output.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        // Markdown source, highlighted like any other file
        assert!(stdout.contains("# Just text"), "got: {stdout}");
        assert!(
            stdout.contains('1'),
            "expected a line number, got: {stdout}"
        );
    }

    #[test]
    fn language_forces_bat_engine() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("script"); // no extension
        std::fs::write(&file, "x = 1\n").unwrap();
        let output = run_mbat(["-l", "python", file.to_str().unwrap(), "-P"]);
        let stdout = std::str::from_utf8(&output.stdout).unwrap();
        assert!(
            output.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(stdout.contains("x = 1"), "got: {stdout}");
    }

    #[test]
    fn mixed_inputs_use_both_engines() {
        let dir = tempfile::tempdir().unwrap();
        let md = dir.path().join("doc.md");
        std::fs::write(&md, "# The heading\n").unwrap();
        let py = dir.path().join("code.py");
        std::fs::write(&py, "print('code')\n").unwrap();
        let output = run_mbat(["-n", md.to_str().unwrap(), py.to_str().unwrap(), "-P"]);
        let stdout = std::str::from_utf8(&output.stdout).unwrap();
        assert!(
            output.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(stdout.contains("The heading"), "got: {stdout}");
        assert!(stdout.contains("code"), "got: {stdout}");
    }

    #[test]
    fn missing_file_fails_gracefully() {
        let output = run_mbat(["-P", "definitely-missing-file.md"]);
        assert!(!output.status.success());
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("Error:"), "got: {stderr}");
    }

    #[test]
    fn completions_generate() {
        let output = run_mbat(["--completions", "bash"]);
        let stdout = std::str::from_utf8(&output.stdout).unwrap();
        assert!(output.status.success());
        assert!(stdout.contains("mdbat"), "got: {stdout}");
    }
}
