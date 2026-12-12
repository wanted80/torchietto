//! Human-readable command output. Structured responses are formatted separately.
use crate::diagnostic::Diagnostic;
use std::{
    borrow::Cow,
    collections::BTreeMap,
    env,
    ffi::OsStr,
    fmt::Write as _,
    io::{self, IsTerminal, Write as _},
};
use torchietto_model::json::Json;

const BOLD: &str = "1";
const GREEN: &str = "1;32";
const YELLOW: &str = "1;33";
const RED: &str = "1;31";
const VERSION: &str = concat!("Torchietto ", env!("CARGO_PKG_VERSION"));

// Quadrant blocks trace logo.svg, including the sheet's two pilcrow stems.
const PRESS: &[(&str, &str)] = &[
    // The upper-right lever tip is a half-turn of the lower-left tip.
    ("        ▗▄▄██▌", ""),
    ("   ▗▄▄▟██▛▘", ""),
    ("   ▝▀▀ ██▌", ""),
    ("███████████████", ""),
    (" ██▛   ██▌", ""),
    (" ██▌ ▗▟███▄", ""),
    (" ██▌▐███████", "  ▄▄▄▄▄▄"),
    (" ██▌", " ▄▄▄▄▄▄▄▟████▌▐▌"),
    (" ██▙▖", "▀▀▀▀▀▀▀▘ ▀▀▜▌▐▌"),
    ("███████████████", " ▐▌▐▌"),
];

struct CommandHelp {
    name: &'static str,
    summary: &'static str,
    usage: &'static [&'static str],
    detail: &'static str,
}

const COMMANDS: &[CommandHelp] = &[
    CommandHelp {
        name: "init",
        summary: "Initialize a site in the current directory",
        usage: &["init [--json]"],
        detail: "Creates missing starter configuration, content directories, and authoring instructions.",
    },
    CommandHelp {
        name: "new",
        summary: "Create a page or article draft",
        usage: &[
            "new page <slug> [--json]",
            "new article <slug> [--date=YYYY-MM-DD] [--json]",
        ],
        detail: "Articles default to today's date in UTC. Edit the new Markdown file before validating.",
    },
    CommandHelp {
        name: "validate",
        summary: "Check content, links, images, and theme files",
        usage: &["validate [--json]"],
        detail: "Review validation results before previewing or publishing edits.",
    },
    CommandHelp {
        name: "preview",
        summary: "Serve a live local preview",
        usage: &["preview [--host=<host>] [--port=<port>]"],
        detail: "Listens on 127.0.0.1:8080 by default. Use --port=0 to pick a free port.\nThe preview reloads after valid edits.",
    },
    CommandHelp {
        name: "build",
        summary: "Publish the validated site to public/",
        usage: &["build [--json]"],
        detail: "A successful build replaces public/. A failed build keeps the last successful output.",
    },
    CommandHelp {
        name: "theme",
        summary: "Export a bundled theme file for customization",
        usage: &["theme export <path> [--json]"],
        detail: "For example, torchietto theme export layout.html creates site/theme/layout.html.\nUse torchietto inspect theme --json to list bundled files.",
    },
    CommandHelp {
        name: "inspect",
        summary: "Describe commands, content, configuration, theme, and assets",
        usage: &["inspect <subject> [--effective] [--template=<path>] --json"],
        detail: "Subjects are capabilities, config, content, theme, and assets.\nUse --effective with theme or assets to include workspace changes.\nUse --template with theme to inspect a single template.",
    },
];

fn command_help(name: &str) -> Option<&'static CommandHelp> {
    COMMANDS.iter().find(|command| command.name == name)
}

fn interactive(stream: &impl IsTerminal) -> bool {
    let term = env::var_os("TERM");
    stream.is_terminal()
        && term.as_deref() != Some(OsStr::new("dumb"))
        && (!cfg!(windows) || term.is_some() || env::var_os("WT_SESSION").is_some())
}

fn colors(stream: &impl IsTerminal) -> bool {
    interactive(stream) && env::var_os("NO_COLOR").is_none_or(|value| value.is_empty())
}

fn styled<'a>(text: &'a str, style: &str, color: bool) -> Cow<'a, str> {
    if color {
        format!("\x1b[{style}m{text}\x1b[0m").into()
    } else {
        text.into()
    }
}

fn banner(out: &mut String, interactive: bool, color: bool) {
    if !interactive {
        let _ = writeln!(out, "{VERSION}");
        return;
    }
    let columns = |(frame, sheet): &(&str, &str)| frame.chars().count() + sheet.chars().count();
    let width = PRESS.iter().map(columns).max().unwrap_or_default();
    for (row_index, row @ (frame, sheet)) in PRESS.iter().enumerate() {
        out.push_str(&styled(frame, "36", color));
        if !sheet.is_empty() {
            out.push_str(&styled(sheet, "33", color));
        }
        if row_index == PRESS.len() / 2 {
            let _ = write!(
                out,
                "{:padding$}{}",
                "",
                styled(VERSION, BOLD, color),
                padding = width + 3 - columns(row)
            );
        }
        out.push('\n');
    }
}

fn plain(text: &str) -> Cow<'_, str> {
    fn escaped(ch: char) -> bool {
        ch.is_control() || matches!(ch, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    }
    if !text.chars().any(escaped) {
        return text.into();
    }
    let mut out = String::new();
    for ch in text.chars() {
        if escaped(ch) {
            out.extend(ch.escape_default());
        } else {
            out.push(ch);
        }
    }
    out.into()
}

pub(super) fn help(args: &[String]) -> io::Result<bool> {
    let command = match args {
        [arg] if matches!(arg.as_str(), "-h" | "--help" | "help") => None,
        [help, name] if help == "help" => Some(name.as_str()),
        [name, .., flag] if matches!(flag.as_str(), "-h" | "--help") => Some(name.as_str()),
        _ => return Ok(false),
    };
    let stdout = io::stdout();
    let interactive = interactive(&stdout);
    let color = colors(&stdout);
    let mut out = String::new();
    if let Some(name) = command {
        let Some(command) = command_help(name) else {
            return Ok(false);
        };
        if interactive {
            banner(&mut out, interactive, color);
            out.push('\n');
        }
        let _ = writeln!(out, "{}", command.summary);
        usage(&mut out, Some(command), color);
        let _ = writeln!(out, "\n{}", command.detail);
    } else {
        banner(&mut out, interactive, color);
        let _ = writeln!(out, "Publish a Markdown site.");
        overview(&mut out, color);
    }
    write_stdout(&out)?;
    Ok(true)
}

pub(super) fn write_stdout(text: &str) -> io::Result<()> {
    write_output(io::stdout().lock(), text)
}

fn write_output(mut output: impl io::Write, text: &str) -> io::Result<()> {
    match output
        .write_all(text.as_bytes())
        .and_then(|()| output.flush())
    {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        result => result,
    }
}

pub(super) fn output_error(error: io::Error) -> Diagnostic {
    format!("could not write to stdout: {error}").into()
}

fn overview(out: &mut String, color: bool) {
    usage(out, None, color);
    let _ = writeln!(out, "\n{}", styled("Commands", BOLD, color));
    for command in COMMANDS {
        let _ = writeln!(out, "  {:8}  {}", command.name, command.summary);
    }
    let _ = writeln!(
        out,
        "\n{}\n  -h, --help  Show help\n  --version   Show the installed version\n\nRun torchietto <command> --help for command options.",
        styled("Options", BOLD, color),
    );
}

pub(super) fn invalid_command(command: &str) -> String {
    if command == "inspect" {
        "inspect requires a subject and --json".into()
    } else if command_help(command).is_some() || command == "--version" || command == "help" {
        format!("invalid arguments for '{command}'")
    } else {
        format!("unknown command '{command}'")
    }
}

fn usage(out: &mut String, command: Option<&CommandHelp>, color: bool) {
    let _ = writeln!(out, "\n{}", styled("Usage", BOLD, color));
    for line in command.map_or(&["<command>"][..], |command| command.usage) {
        let _ = writeln!(out, "  torchietto {line}");
    }
}

fn count_summary(counts: &BTreeMap<String, Json>) -> String {
    let mut out = String::new();
    for (field, singular) in [
        ("files", "file"),
        ("articles", "article"),
        ("pages", "page"),
        ("tags", "tag"),
        ("assets", "asset"),
    ] {
        let Some(count) = counts.get(field).and_then(|value| value.natural().ok()) else {
            continue;
        };
        if !out.is_empty() {
            out.push_str(", ");
        }
        let label = if count == 1 { singular } else { field };
        let _ = write!(out, "{count} {label}");
    }
    out
}

pub(super) fn result(cmd: &str, data: &BTreeMap<String, Json>) -> io::Result<()> {
    let stdout = io::stdout();
    let color = colors(&stdout);
    let mut out = String::new();
    let paths = data
        .get("created")
        .and_then(|value| value.list().ok())
        .unwrap_or_default();
    match cmd {
        "--version" => {
            banner(&mut out, interactive(&stdout), color);
        }
        "build" | "validate" => {
            let title = if cmd == "build" {
                "Built public/"
            } else {
                "Valid site"
            };
            let _ = writeln!(out, "{}", styled(title, GREEN, color));
            if let Some(counts) = data.get("counts").and_then(|value| value.fields().ok()) {
                let summary = count_summary(counts);
                if !summary.is_empty() {
                    let _ = writeln!(out, "  {summary}");
                }
            }
        }
        "init" if paths.is_empty() => {
            let _ = writeln!(out, "Workspace already initialized.");
        }
        "init" | "new" | "theme" => {
            if cmd == "init" {
                let _ = writeln!(out, "{}", styled("Initialized site", GREEN, color));
            }
            let indent = if cmd == "init" { "  " } else { "" };
            for path in paths.iter().filter_map(|path| path.text().ok()) {
                let _ = writeln!(
                    out,
                    "{indent}{} {}",
                    styled("Created", GREEN, color),
                    plain(path)
                );
            }
            if cmd == "new" {
                let _ = writeln!(
                    out,
                    "  Complete the Markdown draft, then run torchietto validate."
                );
            }
        }
        _ => {}
    }
    write_stdout(&out)?;
    if let Some(message) = data.get("warning").and_then(|value| value.text().ok()) {
        diagnostic("warning", YELLOW, &message.into(), None);
    }
    Ok(())
}

fn format_diagnostic(out: &mut String, label: &str, style: &str, error: &Diagnostic, color: bool) {
    let location = error.location();
    let detail = location.map_or_else(|| error.message(), |(_, _, detail)| detail);
    let _ = writeln!(out, "{}: {}", styled(label, style, color), plain(detail));
    if let Some((path, line, _)) = location {
        let _ = write!(out, "  --> {}", plain(path));
        if let Some(line) = line {
            let _ = write!(out, ":{line}");
        }
        out.push('\n');
    }
}

fn diagnostic(label: &str, style: &str, message: &Diagnostic, note: Option<&str>) {
    let stderr = io::stderr();
    let mut out = String::new();
    format_diagnostic(&mut out, label, style, message, colors(&stderr));
    if let Some(note) = note {
        let _ = writeln!(out, "  {note}");
    }
    let _ = stderr.lock().write_all(out.as_bytes());
}

pub(super) fn failure(cmd: &str, code: u8, message: &Diagnostic) {
    if code != 2 {
        diagnostic("error", RED, message, None);
        return;
    }
    let stderr = io::stderr();
    let color = colors(&stderr);
    let mut out = String::new();
    let command = command_help(cmd);
    if cmd.is_empty() {
        banner(&mut out, interactive(&stderr), color);
        out.push('\n');
    }
    format_diagnostic(&mut out, "error", RED, message, color);
    if cmd.is_empty() {
        overview(&mut out, color);
    } else {
        usage(&mut out, command, color);
        let command = command.map_or("", |command| command.name);
        let space = if command.is_empty() { "" } else { " " };
        let _ = writeln!(out, "\nRun torchietto {command}{space}--help for details.");
    }
    let _ = stderr.lock().write_all(out.as_bytes());
}

pub(super) fn preview_started(url: &str) -> io::Result<()> {
    write_stdout(&format!(
        "Preview at {}\n  Watching for changes. Press Ctrl+C to stop.\n",
        plain(url)
    ))
}

pub(super) fn preview_rebuilt() {
    let stdout = io::stdout();
    preview_update(stdout.lock(), colors(&stdout), preview_warning);
}

fn preview_update(output: impl io::Write, color: bool, warn: impl FnOnce(&Diagnostic)) {
    let message = format!("{}\n", styled("Preview rebuilt.", GREEN, color));
    if let Err(error) = write_output(output, &message) {
        warn(&output_error(error));
    }
}

pub(super) fn preview_failed(message: &Diagnostic) {
    diagnostic(
        "error",
        RED,
        message,
        Some("Serving the last valid preview."),
    );
}

pub(super) fn preview_warning(message: &Diagnostic) {
    diagnostic("warning", YELLOW, message, None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_diagnostics_preserve_quotes_and_escape_control_characters() {
        let mut out = String::new();
        format_diagnostic(
            &mut out,
            "error",
            RED,
            &Diagnostic::at_line("C:\\work\\page.md", 5, "invalid name 'pier'\x1b\n"),
            false,
        );
        assert_eq!(
            out,
            "error: invalid name 'pier'\\u{1b}\\n\n  --> C:\\work\\page.md:5\n"
        );

        out.clear();
        format_diagnostic(
            &mut out,
            "error",
            RED,
            &Diagnostic::at("Notes: winter/page.md", "unreadable"),
            false,
        );
        assert_eq!(out, "error: unreadable\n  --> Notes: winter/page.md\n");
        let opaque = Diagnostic::at("Notes: winter/page.md", "line 7: literal message");
        assert_eq!(
            opaque.location(),
            Some(("Notes: winter/page.md", None, "line 7: literal message"))
        );
    }

    #[test]
    fn diagnostic_locations_leave_prose_and_listener_addresses_intact() {
        for message in [
            "Published successfully. Could not remove /work/public: Permission denied",
            "127.0.0.1:8080: Address already in use",
        ] {
            let mut out = String::new();
            format_diagnostic(&mut out, "error", RED, &message.into(), false);
            assert_eq!(out, format!("error: {message}\n"));
        }
    }

    #[test]
    fn terminal_banner_is_plain_when_colors_are_disabled() {
        let mut out = String::new();
        banner(&mut out, true, false);
        assert!(out.starts_with("        ▗▄▄██▌\n   ▗▄▄▟██▛▘\n   ▝▀▀ ██▌\n"));
        assert!(out.contains(" ▄▄▄▄▄▄▄▟████▌▐▌"));
        assert!(
            out.lines()
                .last()
                .is_some_and(|line| line.ends_with(" ▐▌▐▌"))
        );
        assert!(out.contains(VERSION));
        assert!(!out.contains('\x1b'));
    }

    #[test]
    fn preview_update_warns_when_the_status_stream_fails() {
        #[derive(Default)]
        struct Stream {
            written: Vec<u8>,
            full: bool,
        }
        impl io::Write for Stream {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                self.written.write(bytes)
            }

            fn flush(&mut self) -> io::Result<()> {
                if self.full {
                    Err(io::Error::other("output device is full"))
                } else {
                    Ok(())
                }
            }
        }

        let mut stream = Stream::default();
        let mut warnings = Vec::new();
        let mut warn = |error: &Diagnostic| warnings.push(error.message().to_owned());
        preview_update(&mut stream, false, &mut warn);
        assert_eq!(stream.written, b"Preview rebuilt.\n");
        stream.full = true;
        preview_update(&mut stream, false, &mut warn);
        assert_eq!(
            warnings,
            ["could not write to stdout: output device is full"]
        );
    }
}
