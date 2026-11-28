//! Lint after save (ADR-040, features/code-files.md): runs the linter the user
//! installed on a code file the viewer just saved and turns its output into
//! problems. Ported from the Electron `src/main/code-lint.ts`.
//!
//! Key design:
//! - Nothing is bundled and nothing is installed. A tool on PATH runs first;
//!   ruff and sqlfluff also run through `uvx`; R needs Rscript (PATH or the R
//!   install dir) with the lintr package. A missing tool is reported so the
//!   viewer can show the install command.
//! - Each tool prints machine output (ruff and sqlfluff JSON, lintr tab
//!   separated lines from a one line R script); no human text is parsed.
//! - ruff runs with `--no-cache` so no cache folder appears in the project.
//!   sqlfluff reads the text on stdin, with `--dialect` only when no sqlfluff
//!   config with a dialect sits above the file.
//! - Only `.exe` or extensionless hits run: a `.cmd` shim would need a shell.
//!
//! Do not pass `--fix` or anything that writes files: lint only reads.

use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;

use super::file_viewer::{Linter, code_file_info};

const RUN_TIMEOUT: Duration = Duration::from_secs(60);
/// uvx fetches the tool the first time, which can take a while.
const UVX_TIMEOUT: Duration = Duration::from_secs(180);
const NO_LINTR_MARKER: &str = "CETERIS_NO_LINTR";
const LINTR_SCRIPT: &str = "a <- commandArgs(TRUE); if (!requireNamespace('lintr', quietly = TRUE)) { cat('CETERIS_NO_LINTR\\n'); quit(status = 0) }; for (x in lintr::lint(a[1])) cat(paste(x$line_number, x$column_number, x$type, x$linter, gsub('[\\t\\r\\n]+', ' ', x$message), sep = '\\t'), '\\n', sep = '')";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
    Info,
}

/// One problem. Lines and columns count from 1, as the linters print them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub line: u32,
    pub column: u32,
    pub end_line: u32,
    pub end_column: u32,
    pub severity: Severity,
    /// Rule name such as F401; empty when the tool gives none.
    pub code: String,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LintOutcome {
    Problems(Vec<Problem>),
    /// The tool is not installed; show how to install it.
    NotInstalled(Linter),
    /// The tool ran and failed; the text says why.
    Failed(String),
}

impl Linter {
    pub fn name(self) -> &'static str {
        match self {
            Self::Ruff => "ruff",
            Self::Lintr => "lintr",
            Self::Sqlfluff => "sqlfluff",
        }
    }

    /// The command the user can run to install the tool. Never run by us.
    pub fn install_hint(self) -> &'static str {
        match self {
            Self::Ruff => "uv tool install ruff",
            Self::Lintr => "Rscript -e \"install.packages('lintr')\"",
            Self::Sqlfluff => "uv tool install sqlfluff",
        }
    }
}

fn positive(value: Option<&Value>, fallback: u32) -> u32 {
    value
        .and_then(Value::as_f64)
        .filter(|number| number.is_finite() && *number >= 1.0)
        .map_or(fallback, |number| number as u32)
}

/// JSON from the first `[`: uvx and sqlfluff may print a line before it.
fn json_array(stdout: &str) -> Option<Vec<Value>> {
    let at = stdout.find('[')?;
    match serde_json::from_str::<Value>(&stdout[at..]).ok()? {
        Value::Array(items) => Some(items),
        _ => None,
    }
}

/// `ruff check --output-format json`. Syntax errors and undefined names are
/// errors (the script will not run); everything else is a warning.
pub fn parse_ruff(stdout: &str) -> Option<Vec<Problem>> {
    Some(
        json_array(stdout)?
            .iter()
            .map(|item| {
                let code = item.get("code").and_then(Value::as_str).unwrap_or("").to_owned();
                let line = positive(item.pointer("/location/row"), 1);
                let column = positive(item.pointer("/location/column"), 1);
                let error = code.is_empty()
                    || code == "invalid-syntax"
                    || code.starts_with("E9")
                    || code.starts_with("F82");
                Problem {
                    line,
                    column,
                    end_line: positive(item.pointer("/end_location/row"), line),
                    end_column: positive(item.pointer("/end_location/column"), column),
                    severity: if error { Severity::Error } else { Severity::Warning },
                    code,
                    message: item.get("message").and_then(Value::as_str).unwrap_or("").to_owned(),
                }
            })
            .collect(),
    )
}

/// The tab separated lines of the lintr script; `None` when lintr is missing.
pub fn parse_lintr(stdout: &str) -> Option<Vec<Problem>> {
    if stdout.contains(NO_LINTR_MARKER) {
        return None;
    }
    Some(
        stdout
            .lines()
            .filter_map(|line| {
                let parts: Vec<&str> = line.split('\t').collect();
                if parts.len() < 5 {
                    return None;
                }
                let line_no = parts[0].trim().parse().unwrap_or(1).max(1);
                let column = parts[1].trim().parse().unwrap_or(1).max(1);
                Some(Problem {
                    line: line_no,
                    column,
                    end_line: line_no,
                    end_column: column,
                    severity: match parts[2] {
                        "error" => Severity::Error,
                        "warning" => Severity::Warning,
                        _ => Severity::Info,
                    },
                    code: parts[3].to_owned(),
                    message: parts[4..].join(" ").trim().to_owned(),
                })
            })
            .collect(),
    )
}

/// `sqlfluff lint --format json`; reads the field names of 1.x and 2.x.
pub fn parse_sqlfluff(stdout: &str) -> Option<Vec<Problem>> {
    let files = json_array(stdout)?;
    Some(
        files
            .iter()
            .filter_map(|file| file.get("violations").and_then(Value::as_array))
            .flatten()
            .map(|violation| {
                let line = positive(
                    violation.get("start_line_no").or_else(|| violation.get("line_no")),
                    1,
                );
                let column = positive(
                    violation.get("start_line_pos").or_else(|| violation.get("line_pos")),
                    1,
                );
                let code = violation.get("code").and_then(Value::as_str).unwrap_or("").to_owned();
                Problem {
                    line,
                    column,
                    end_line: positive(violation.get("end_line_no"), line),
                    end_column: positive(violation.get("end_line_pos"), column),
                    severity: if code == "PRS" || code == "TMP" {
                        Severity::Error
                    } else {
                        Severity::Warning
                    },
                    code,
                    message: violation
                        .get("description")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned(),
                }
            })
            .collect(),
    )
}

/// Whether a sqlfluff config with a dialect sits in `dir` or above it. Reads
/// the files sqlfluff itself reads.
pub fn sqlfluff_config_has_dialect(dir: &Path) -> bool {
    let sections: [(&str, &str); 4] = [
        (".sqlfluff", ""),
        ("pyproject.toml", "[tool.sqlfluff"),
        ("setup.cfg", "[sqlfluff"),
        ("tox.ini", "[sqlfluff"),
    ];
    for folder in dir.ancestors() {
        for (name, section) in sections {
            let Ok(text) = std::fs::read_to_string(folder.join(name)) else { continue };
            if section.is_empty() || text.lines().any(|line| line.trim_start().starts_with(section))
            {
                return text.lines().any(|line| {
                    let line = line.trim_start();
                    line.starts_with("dialect") && line[7..].trim_start().starts_with('=')
                });
            }
        }
    }
    false
}

/// First hit of `name` on PATH that starts without a shell.
pub fn find_on_path(name: &str, path_var: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    let path_var = path_var?;
    std::env::split_paths(path_var).find_map(|dir| {
        [format!("{name}.exe"), name.to_owned()]
            .into_iter()
            .map(|file| dir.join(file))
            .find(|candidate| candidate.is_file())
    })
}

fn rscript() -> Option<PathBuf> {
    if let Some(hit) = find_on_path("Rscript", std::env::var_os("PATH").as_deref()) {
        return Some(hit);
    }
    // Where the R installer puts it; newest version last in name order.
    let base = PathBuf::from(std::env::var_os("ProgramFiles")?).join("R");
    let mut versions: Vec<PathBuf> =
        std::fs::read_dir(base).ok()?.filter_map(|entry| entry.ok().map(|e| e.path())).collect();
    versions.sort();
    versions.into_iter().rev().map(|dir| dir.join("bin").join("Rscript.exe")).find(|p| p.is_file())
}

struct Run {
    exe: PathBuf,
    args: Vec<String>,
    timeout: Duration,
    input: Option<String>,
}

fn python_tool(tool: &str, args: Vec<String>) -> Option<Run> {
    let path_var = std::env::var_os("PATH");
    if let Some(exe) = find_on_path(tool, path_var.as_deref()) {
        return Some(Run { exe, args, timeout: RUN_TIMEOUT, input: None });
    }
    let uvx = find_on_path("uvx", path_var.as_deref())?;
    let mut with_tool = vec![tool.to_owned()];
    with_tool.extend(args);
    Some(Run { exe: uvx, args: with_tool, timeout: UVX_TIMEOUT, input: None })
}

/// The linter of `path`, if its type has one.
pub fn linter_for(path: &Path) -> Option<Linter> {
    code_file_info(path).and_then(|info| info.linter)
}

/// Lint one saved file. Blocking: call it on a background thread.
///
/// Never panics on tool trouble: a tool that cannot start, hangs or prints
/// nonsense comes back as [`LintOutcome::Failed`] with the reason.
pub fn lint(path: &Path) -> Option<LintOutcome> {
    let linter = linter_for(path)?;
    let cwd = path.parent().unwrap_or(Path::new("."));
    let file = path.display().to_string();
    let run = match linter {
        Linter::Ruff => python_tool(
            "ruff",
            ["check", "--output-format", "json", "--no-fix", "--no-cache", "--exit-zero", &file]
                .map(str::to_owned)
                .to_vec(),
        ),
        Linter::Sqlfluff => {
            let mut args: Vec<String> =
                ["lint", "-", "--format", "json", "--nocolor"].map(str::to_owned).to_vec();
            if !sqlfluff_config_has_dialect(cwd) {
                let hive = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("hive"));
                args.extend([
                    "--dialect".to_owned(),
                    if hive { "hive" } else { "ansi" }.to_owned(),
                ]);
            }
            match std::fs::read_to_string(path) {
                Ok(text) => {
                    python_tool("sqlfluff", args).map(|run| Run { input: Some(text), ..run })
                },
                Err(error) => return Some(LintOutcome::Failed(format!("read {file}: {error}"))),
            }
        },
        Linter::Lintr => rscript().map(|exe| Run {
            exe,
            args: vec!["-e".to_owned(), LINTR_SCRIPT.to_owned(), file.clone()],
            timeout: RUN_TIMEOUT,
            input: None,
        }),
    };
    let Some(run) = run else {
        log::info!("ceteris lint: no {} for {file}", linter.name());
        return Some(LintOutcome::NotInstalled(linter));
    };
    let started = Instant::now();
    let (stdout, stderr, code) = match execute(&run, cwd) {
        Ok(output) => output,
        Err(error) => {
            log::warn!("ceteris lint: {} failed exe={} {error}", linter.name(), run.exe.display());
            return Some(LintOutcome::Failed(error));
        },
    };
    if linter == Linter::Lintr && stdout.contains(NO_LINTR_MARKER) {
        return Some(LintOutcome::NotInstalled(linter));
    }
    let parsed = match linter {
        Linter::Ruff => parse_ruff(&stdout),
        Linter::Lintr => parse_lintr(&stdout),
        Linter::Sqlfluff => parse_sqlfluff(&stdout),
    };
    Some(match parsed {
        Some(problems) => {
            log::info!(
                "ceteris lint: {} found {} problems in {:?} for {file}",
                linter.name(),
                problems.len(),
                started.elapsed()
            );
            LintOutcome::Problems(problems)
        },
        None => {
            let first = stderr.lines().map(str::trim).find(|line| !line.is_empty());
            let detail = first.map_or_else(
                || format!("{} exited with code {code:?}", linter.name()),
                |line| line.chars().take(300).collect(),
            );
            log::warn!("ceteris lint: {} gave no result: {detail}", linter.name());
            LintOutcome::Failed(detail)
        },
    })
}

/// Run without a shell, feed stdin, collect output, kill on timeout.
fn execute(run: &Run, cwd: &Path) -> Result<(String, String, Option<i32>), String> {
    let mut command = Command::new(&run.exe);
    command
        .args(&run.args)
        .current_dir(cwd)
        .env("PYTHONIOENCODING", "utf-8")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command
        .spawn()
        .map_err(|error| format!("{} could not start: {error}", run.exe.display()))?;
    let mut stdin = child.stdin.take().expect("stdin was piped");
    let input = run.input.clone().unwrap_or_default();
    // A tool that exits before reading stdin breaks the pipe; its output still tells.
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(input.as_bytes());
    });
    let mut stdout = child.stdout.take().expect("stdout was piped");
    let mut stderr = child.stderr.take().expect("stderr was piped");
    let out = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stdout.read_to_string(&mut text);
        text
    });
    let err = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stderr.read_to_string(&mut text);
        text
    });
    let deadline = Instant::now() + run.timeout;
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|error| format!("wait: {error}"))? {
            break status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("took longer than {} s", run.timeout.as_secs()));
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let _ = writer.join();
    let stdout = out.join().unwrap_or_default();
    let stderr = err.join().unwrap_or_default();
    Ok((stdout, stderr, status.code()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ruff_output_maps_syntax_errors_to_errors() {
        let out = r#"warning: x
[{"code":"F401","message":"unused","location":{"row":2,"column":1},"end_location":{"row":2,"column":10}},
 {"code":null,"message":"bad syntax","location":{"row":5,"column":3},"end_location":null}]"#;
        let problems = parse_ruff(out).unwrap();
        assert_eq!(problems[0].severity, Severity::Warning);
        assert_eq!((problems[0].line, problems[0].end_column), (2, 10));
        assert_eq!(problems[1].severity, Severity::Error);
        assert_eq!((problems[1].end_line, problems[1].end_column), (5, 3));
        assert_eq!(parse_ruff("no json"), None);
    }

    #[test]
    fn lintr_lines_and_missing_package() {
        let out =
            "3\t5\tstyle\tobject_name_linter\tUse snake_case.\n1\t1\terror\tparse\tunexpected\n";
        let problems = parse_lintr(out).unwrap();
        assert_eq!(problems.len(), 2);
        assert_eq!(problems[0].severity, Severity::Info);
        assert_eq!(problems[1].severity, Severity::Error);
        assert_eq!(parse_lintr("CETERIS_NO_LINTR\n"), None);
    }

    #[test]
    fn sqlfluff_reads_old_and_new_field_names() {
        let out = r#"[{"filepath":"stdin","violations":[
            {"start_line_no":4,"start_line_pos":2,"code":"LT01","description":"spacing"},
            {"line_no":1,"line_pos":1,"code":"PRS","description":"parse"}]}]"#;
        let problems = parse_sqlfluff(out).unwrap();
        assert_eq!((problems[0].line, problems[0].column), (4, 2));
        assert_eq!(problems[1].severity, Severity::Error);
    }

    #[test]
    fn sqlfluff_config_dialect_is_found_above_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("a/b");
        std::fs::create_dir_all(&sub).unwrap();
        assert!(!sqlfluff_config_has_dialect(&sub));
        std::fs::write(dir.path().join("setup.cfg"), "[sqlfluff]\ndialect = hive\n").unwrap();
        assert!(sqlfluff_config_has_dialect(&sub));
        std::fs::write(dir.path().join("a/.sqlfluff"), "[sqlfluff]\nrules = all\n").unwrap();
        assert!(!sqlfluff_config_has_dialect(&sub));
    }

    #[test]
    fn path_lookup_skips_shell_shims() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("ruff.cmd"), "").unwrap();
        let var = dir.path().as_os_str();
        assert_eq!(find_on_path("ruff", Some(var)), None);
        std::fs::write(dir.path().join("ruff.exe"), "").unwrap();
        assert_eq!(find_on_path("ruff", Some(var)), Some(dir.path().join("ruff.exe")));
    }

    #[test]
    fn only_python_r_and_sql_have_linters() {
        assert_eq!(linter_for(Path::new("a.py")), Some(Linter::Ruff));
        assert_eq!(linter_for(Path::new("a.txt")), None);
        assert_eq!(lint(Path::new("a.txt")), None);
    }
}
