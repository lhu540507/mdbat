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
        let output = run_mbat([file.to_str().unwrap()]);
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
        let output = run_mbat(["-n", "-c", file.to_str().unwrap()]);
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
    fn markdown_numbers_rendered_lines_not_source_lines() {
        // Line numbers count the markdown engine's rendered lines, not the
        // file's source lines: a paragraph's source lines are joined into
        // one rendered line, and a rendered line that wraps in the terminal
        // shows the frame with a blank number slot.
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("para.md");
        let paragraph = "one two three four five seven";
        std::fs::write(&file, format!("{paragraph} six\nseven\n\ntail\n")).unwrap();
        let output = run_mbat(["-n", "-c", "--columns", "40", file.to_str().unwrap()]);
        assert!(
            output.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert_eq!(
            stdout.lines().collect::<Vec<_>>(),
            vec![
                "   1 one two three four five seven six",
                "     seven",
                "   2 ",
                "   3 tail",
            ],
            "got: {stdout}"
        );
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
        let output = run_mbat(["-c", file.to_str().unwrap()]);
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
        let output = run_mbat([file.to_str().unwrap(), "-n"]);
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
        let output = run_mbat(["-M", "-n", file.to_str().unwrap()]);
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
        let output = run_mbat(["-l", "python", file.to_str().unwrap()]);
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
        let output = run_mbat(["-n", md.to_str().unwrap(), py.to_str().unwrap()]);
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
        let output = run_mbat(["definitely-missing-file.md"]);
        assert!(!output.status.success());
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("Error:"), "got: {stderr}");
    }

    #[test]
    fn no_pager_flag_is_gone() {
        // image rendering is parked for now so no_pager is gone
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sample.md");
        std::fs::write(&file, "# One\n").unwrap();
        let output = run_mbat(["-P", file.to_str().unwrap()]);
        assert!(!output.status.success(), "-P must not be accepted any more");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("unexpected argument"), "got: {stderr}");
    }

    #[test]
    fn showcase_renders_without_image_protocols() {
        // image rendering is parked for now
        // showcase has no image embeds and no terminal is detected for output
        // so even kitty must not emit APC image sequences
        let showcase = concat!(env!("CARGO_MANIFEST_DIR"), "/../../sample/showcase.md");
        let output = mdbat()
            .arg(showcase)
            .env("TERM", "xterm-kitty")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            !output.stdout.windows(2).any(|w| w == b"\x1b_"),
            "kitty APC image sequence in showcase output"
        );
        // hyperlinks still render like before
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            stdout.contains("rust-lang.org"),
            "expected the hyperlink, got: {stdout}"
        );
    }

    #[test]
    fn parked_images_leave_no_image_sequences() {
        // image rendering is parked for now
        // a file with an image must not emit kitty APC sequences even when
        // the terminal looks like kitty, and the image degrades to its path
        // as link text with the alt text suppressed
        let logo = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../sample/rust-logo-128x128.png"
        );
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("image.md");
        std::fs::write(&file, format!("![ALT-TEXT-MARKER]({logo})\n")).unwrap();
        let output = mdbat()
            .arg(file.to_str().unwrap())
            .env("TERM", "xterm-kitty")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            !output.stdout.windows(2).any(|w| w == b"\x1b_"),
            "kitty APC image sequence in output"
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            stdout.contains("rust-logo-128x128.png"),
            "expected the image path as link text, got: {stdout}"
        );
        assert!(
            !stdout.contains("ALT-TEXT-MARKER"),
            "alt text must stay suppressed, got: {stdout}"
        );
    }

    #[test]
    fn detect_terminal_reports_forced_terminals() {
        // --no-colour and --ansi force Dumb/Ansi for --detect-terminal too,
        // not just for rendering
        for (flag, expected) in [("-c", "dumb"), ("--ansi", "ansi")] {
            let output = mdbat().args([flag, "--detect-terminal"]).output().unwrap();
            assert!(
                output.status.success(),
                "stderr: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(
                stdout.contains(&format!("Terminal: {expected}")),
                "got: {stdout:?}"
            );
        }
    }

    #[test]
    fn completions_generate() {
        let output = run_mbat(["--completions", "bash"]);
        let stdout = std::str::from_utf8(&output.stdout).unwrap();
        assert!(output.status.success());
        assert!(stdout.contains("mdbat"), "got: {stdout}");
    }

    #[test]
    fn detect_terminal_reports_detected_terminal_on_a_tty() {
        // `script` runs mdbat on a pty, so stdout is a terminal and paging
        // turns on; --detect-terminal must still report the terminal that
        // detection finds, not the pager's ANSI fallback.
        let exe = env!("CARGO_BIN_EXE_mdbat");
        let output = Command::new("script")
            .args(["-qec", &format!("{exe} --detect-terminal"), "/dev/null"])
            .env("TERM", "xterm-kitty")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(stdout.contains("Terminal: kitty"), "got: {stdout:?}");
    }

    #[test]
    fn fail_flag_stops_at_first_error() {
        let dir = tempfile::tempdir().unwrap();
        let good = dir.path().join("good.md");
        std::fs::write(&good, "# Good\n").unwrap();
        let good2 = dir.path().join("good2.md");
        std::fs::write(&good2, "# Good two\n").unwrap();
        let output = run_mbat([
            "--fail",
            good.to_str().unwrap(),
            "definitely-missing.md",
            good2.to_str().unwrap(),
        ]);
        assert!(!output.status.success(), "expected a non-zero exit code");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains("Good"), "got: {stdout}");
        assert!(
            !stdout.contains("Good two"),
            "--fail must stop at the first error: {stdout}"
        );
    }

    #[test]
    fn without_fail_all_inputs_are_tried_and_exit_code_is_nonzero() {
        let dir = tempfile::tempdir().unwrap();
        let good = dir.path().join("good.md");
        std::fs::write(&good, "# Good\n").unwrap();
        let good2 = dir.path().join("good2.md");
        std::fs::write(&good2, "# Good two\n").unwrap();
        let output = run_mbat([
            good.to_str().unwrap(),
            "definitely-missing.md",
            good2.to_str().unwrap(),
        ]);
        // Every input is tried despite the failed one...
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains("Good two"), "got: {stdout}");
        // ...and a failed input makes the whole run fail.
        assert!(
            !output.status.success(),
            "expected a non-zero exit code when an input fails"
        );
    }

    #[test]
    fn plain_output_suppresses_decorations() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sample.md");
        std::fs::write(&file, "# Plain\n").unwrap();
        // Paging turns decorations on, so --plain must actively suppress
        // them: no grid border, no header, no line numbers.
        let output = mdbat()
            .args(["-p", "-c", "--plain", file.to_str().unwrap()])
            .env("PAGER", "cat")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(!stdout.contains('│'), "got: {stdout}");
        assert!(!stdout.contains("File: "), "got: {stdout}");
        assert!(!stdout.contains("1 "), "got: {stdout}");
        assert!(stdout.contains("Plain"), "got: {stdout}");
    }

    #[test]
    fn markdown_flag_forces_markdown_engine() {
        let dir = tempfile::tempdir().unwrap();
        // A source file that would normally go to the bat engine.
        let file = dir.path().join("sample.py");
        std::fs::write(&file, "x = 1\n").unwrap();
        let output = run_mbat(["-m", "-c", file.to_str().unwrap()]);
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(stdout.contains("x = 1"), "got: {stdout}");
    }

    #[test]
    fn columns_limit_line_length() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("long.md");
        std::fs::write(&file, format!("{}\n", "word ".repeat(30))).unwrap();
        let output = run_mbat(["-c", "--columns", "20", file.to_str().unwrap()]);
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        for line in stdout.lines() {
            assert!(
                line.chars().count() <= 20,
                "line exceeds --columns 20: {line:?}"
            );
        }
    }

    #[test]
    fn invalid_theme_degrades_to_default() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sample.py");
        std::fs::write(&file, "print(1)\n").unwrap();
        let output = run_mbat(["-t", "definitely-not-a-real-theme", file.to_str().unwrap()]);
        assert!(
            output.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains("print(1)"), "got: {stdout}");
    }
}
