// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

//! FinCut's AI page: Claude Code, run on the open project through FinCut's
//! own MCP server (this binary with `--mcp headless`).
//!
//! The window cannot take an edit from outside while it holds a project,
//! so a run saves the project, lets it go, keeps a copy of its document to
//! undo to, and hands the folder to `claude -p`. What Claude says and the
//! tools it calls are read from its stream as they come; when it is done
//! the project is opened again. With an Anthropic API key the same run is
//! billed to the key, and in Terminal it is a conversation the person ends.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

/// The Keychain item an API key is kept under.
const KEYCHAIN_SERVICE: &str = "com.fintonlabs.fincut.anthropic";

/// What the page shows and the run in hand.
#[derive(Default)]
pub struct Ai {
    /// 0 Claude Code, 1 with an API key, 2 in Terminal.
    pub provider: i32,
    /// The folder of the project Claude has, while it has it.
    pub project: Option<String>,
    /// The run in the background, while there is one.
    pub run: Option<Run>,
    /// Claude is at work in Terminal.
    pub in_terminal: bool,
    /// What the page's log shows.
    pub log: String,
    /// One line on where the run is.
    pub status: String,
    /// The project whose document was copied before the last run.
    pub undo_for: Option<String>,
}

/// A `claude -p` at work.
pub struct Run {
    child: Child,
    shared: Arc<Mutex<Shared>>,
}

#[derive(Default)]
struct Shared {
    lines: Vec<String>,
    tool: Option<String>,
    finished: Option<Result<(), String>>,
}

/// How a poll found the run.
pub enum Polled {
    Working,
    Finished(Result<(), String>),
}

impl Run {
    /// What it has said since the last look, the tool it last called, and
    /// whether it is done.
    pub fn poll(&mut self) -> (Vec<String>, Option<String>, Polled) {
        let mut shared = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        let lines = std::mem::take(&mut shared.lines);
        let tool = shared.tool.take();
        let state = match shared.finished.take() {
            Some(result) => Polled::Finished(result),
            None => Polled::Working,
        };
        (lines, tool, state)
    }

    /// Stops it.
    pub fn cancel(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The claude command: on the PATH a login shell has, or where its
/// installers put it, since an app opened from the Finder has neither.
pub fn claude() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let places = [
        home.join(".local/bin/claude"),
        home.join(".claude/local/claude"),
        PathBuf::from("/opt/homebrew/bin/claude"),
        PathBuf::from("/usr/local/bin/claude"),
    ];
    if let Some(found) = places.iter().find(|path| path.is_file()) {
        return Some(found.clone());
    }
    let out = Command::new("/bin/zsh")
        .args(["-lc", "command -v claude"])
        .output()
        .ok()?;
    let path = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (!path.is_empty() && Path::new(&path).is_file()).then(|| PathBuf::from(path))
}

/// The API key kept in the Keychain, if there is one.
pub fn key() -> Option<String> {
    let out = Command::new("/usr/bin/security")
        .args(["find-generic-password", "-s", KEYCHAIN_SERVICE, "-w"])
        .output()
        .ok()?;
    let key = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (out.status.success() && !key.is_empty()).then_some(key)
}

/// Keeps `key` in the Keychain, over any kept before.
pub fn store_key(key: &str) -> Result<(), String> {
    let status = Command::new("/usr/bin/security")
        .args([
            "add-generic-password",
            "-U",
            "-s",
            KEYCHAIN_SERVICE,
            "-a",
            "anthropic",
            "-w",
            key,
        ])
        .status()
        .map_err(|error| error.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err("the Keychain would not keep the key".to_owned())
    }
}

/// Where the copy of a project's document from before Claude's run is kept.
pub fn backup_of(project: &str) -> PathBuf {
    Path::new(project).join("project.before-ai.concat")
}

/// Keeps a copy of the project's document to undo Claude's run to.
pub fn back_up(project: &str) -> Result<(), String> {
    std::fs::copy(Path::new(project).join("project.concat"), backup_of(project))
        .map(|_| ())
        .map_err(|error| format!("could not keep a copy of the project: {error}"))
}

/// Puts the document back as it was before Claude's run.
pub fn restore(project: &str) -> Result<(), String> {
    std::fs::copy(backup_of(project), Path::new(project).join("project.concat"))
        .map(|_| ())
        .map_err(|error| format!("could not put the project back: {error}"))
}

/// The MCP configuration that gives Claude FinCut's tools: this binary as
/// the server, working on files under the project's folder.
fn mcp_config(project: &str) -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    let parent = Path::new(project)
        .parent()
        .unwrap_or(Path::new(project))
        .to_string_lossy()
        .into_owned();
    let config = serde_json::json!({
        "mcpServers": {
            "fincut": {
                "command": exe.to_string_lossy(),
                "args": ["--mcp", "headless"],
                "env": { "CONCAT_MCP_ROOTS": parent },
            }
        }
    });
    let path = std::env::temp_dir().join(format!("fincut-mcp-{}.json", std::process::id()));
    std::fs::write(&path, config.to_string()).map_err(|error| error.to_string())?;
    Ok(path)
}

/// What Claude is told along with the ask.
fn brief(project: &str, ask: &str) -> String {
    format!(
        "You are editing a video project in FinCut, a video editor, through the `fincut` MCP \
         tools. The project folder is:\n\n{project}\n\nPass that folder as the `path` of every \
         tool that takes one. Read the project and its timeline first, then make the edit. Keep \
         what is already there unless asked to change it. When you are done, save the project \
         (project_save) and say in two or three plain sentences what you changed.\n\nThe ask:\n{ask}"
    )
}

/// Starts `claude -p` on `project` with `ask`; with `key`, billed to it.
pub fn start(claude: &Path, project: &str, ask: &str, key: Option<String>) -> Result<Run, String> {
    let config = mcp_config(project)?;
    let mut command = Command::new(claude);
    command
        .args(["-p", "--output-format", "stream-json", "--verbose", "--strict-mcp-config"])
        .arg("--mcp-config")
        .arg(&config)
        .args(["--allowedTools", "mcp__fincut", "--permission-mode", "acceptEdits"])
        .arg(brief(project, ask))
        .current_dir(project)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    match key {
        Some(key) => {
            command.env("ANTHROPIC_API_KEY", key);
        }
        None => {
            command.env_remove("ANTHROPIC_API_KEY");
        }
    }
    let mut child = command
        .spawn()
        .map_err(|error| format!("could not start Claude Code: {error}"))?;
    let shared = Arc::new(Mutex::new(Shared::default()));
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let errors = Arc::new(Mutex::new(String::new()));
    if let Some(stderr) = stderr {
        let errors = errors.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                let mut held = errors.lock().unwrap_or_else(|e| e.into_inner());
                held.push_str(&line);
                held.push('\n');
            }
        });
    }
    let reading = shared.clone();
    std::thread::spawn(move || {
        let mut outcome: Result<(), String> = Err("Claude Code ended without an answer".to_owned());
        if let Some(stdout) = stdout {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let Ok(event) = serde_json::from_str::<serde_json::Value>(&line) else {
                    continue;
                };
                let mut held = reading.lock().unwrap_or_else(|e| e.into_inner());
                match event["type"].as_str() {
                    Some("assistant") => {
                        for part in event["message"]["content"].as_array().into_iter().flatten() {
                            match part["type"].as_str() {
                                Some("text") => {
                                    let text = part["text"].as_str().unwrap_or("").trim();
                                    if !text.is_empty() {
                                        held.lines.push(text.to_owned());
                                    }
                                }
                                Some("tool_use") => {
                                    let name = part["name"].as_str().unwrap_or("a tool");
                                    let name = name.strip_prefix("mcp__fincut__").unwrap_or(name);
                                    held.lines.push(format!("→ {name}"));
                                    held.tool = Some(name.to_owned());
                                }
                                _ => {}
                            }
                        }
                    }
                    Some("result") => {
                        outcome = if event["is_error"].as_bool().unwrap_or(false) {
                            Err(event["result"].as_str().unwrap_or("Claude Code failed").to_owned())
                        } else {
                            Ok(())
                        };
                    }
                    _ => {}
                }
            }
        }
        if outcome.is_err() {
            let said = errors.lock().unwrap_or_else(|e| e.into_inner()).trim().to_owned();
            if !said.is_empty() {
                let last = said.lines().last().unwrap_or("").to_owned();
                outcome = Err(last);
            }
        }
        reading.lock().unwrap_or_else(|e| e.into_inner()).finished = Some(outcome);
    });
    Ok(Run { child, shared })
}

/// Opens Claude Code in Terminal on `project` with FinCut's tools, and
/// `ask` as its first message when there is one.
pub fn open_terminal(claude: &Path, project: &str, ask: &str) -> Result<(), String> {
    let config = mcp_config(project)?;
    let quote = |text: &str| format!("'{}'", text.replace('\'', r"'\''"));
    let first = if ask.trim().is_empty() {
        brief(project, "Ask me what I would like done to the video.")
    } else {
        brief(project, ask)
    };
    let script = format!(
        "#!/bin/zsh\ncd {}\nexec {} --strict-mcp-config --mcp-config {} --allowedTools mcp__fincut {}\n",
        quote(project),
        quote(&claude.to_string_lossy()),
        quote(&config.to_string_lossy()),
        quote(&first),
    );
    let path = std::env::temp_dir().join(format!("fincut-claude-{}.command", std::process::id()));
    std::fs::write(&path, script).map_err(|error| error.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755));
    }
    Command::new("/usr/bin/open")
        .args(["-a", "Terminal"])
        .arg(&path)
        .status()
        .map_err(|error| error.to_string())
        .and_then(|status| {
            if status.success() {
                Ok(())
            } else {
                Err("Terminal would not open".to_owned())
            }
        })
}
