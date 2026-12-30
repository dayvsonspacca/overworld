//! The tools of the IDE for the agent, as an MCP server over stdin and stdout.
//!
//! Claude Code starts it for each session, and it passes the calls on to the running IDE.

use std::io::{self, BufRead, Read, Write, stdin, stdout};
use std::path::Path;
use std::process::ExitCode;

use serde_json::{Value, json};

use crate::McpServer;
use crate::gate::Ticket;
use crate::gate::wire::{Address, OPEN_FILES};

/// Newest first.
const VERSIONS: [&str; 3] = ["2025-11-25", "2025-06-18", "2024-11-05"];
const MAX_MESSAGE: u64 = 4 * 1024 * 1024;

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const UNKNOWN_METHOD: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;

/// For `SessionOptions::mcp_servers`. `exe` is called as `exe mcp --port N --token T`.
pub fn mcp_server(exe: &Path, ticket: &Ticket) -> McpServer {
    McpServer {
        // The gate trusts the tools that start with `mcp__overworld__`.
        name: "overworld".into(),
        command: exe.into(),
        args: ticket.args("mcp"),
    }
}

/// Serves until the input ends, with the arguments that come after `mcp`. Call it before anything
/// else in `main`, since nothing else may write to the output.
pub fn run_mcp(args: impl IntoIterator<Item = String>) -> ExitCode {
    let Some(address) = Address::parse(args) else {
        eprintln!("usage: mcp --port N --token T");
        return ExitCode::from(2);
    };
    let open = |paths: Vec<String>| {
        let body = json!(paths).to_string();
        let answer = address.ask(OPEN_FILES, body.as_bytes()).ok()?;
        Some(answer.get("text")?.as_str()?.to_owned())
    };
    match serve(stdin().lock(), stdout().lock(), open) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

fn serve(
    mut input: impl BufRead,
    mut output: impl Write,
    open: impl Fn(Vec<String>) -> Option<String>,
) -> io::Result<()> {
    loop {
        let mut line = Vec::new();
        let length = input
            .by_ref()
            .take(MAX_MESSAGE)
            .read_until(b'\n', &mut line)?;
        if length == 0 {
            return Ok(());
        }
        if length as u64 == MAX_MESSAGE {
            return Err(io::ErrorKind::InvalidData.into());
        }
        if line.trim_ascii().is_empty() {
            continue;
        }
        let answer = match serde_json::from_slice(&line) {
            Ok(message) => answer(&message, &open),
            Err(_) => Some(error(Value::Null, PARSE_ERROR, "Parse error")),
        };
        if let Some(answer) = answer {
            writeln!(output, "{answer}")?;
            output.flush()?;
        }
    }
}

/// `None` for notifications and for answers, which expect nothing back.
fn answer(message: &Value, open: impl Fn(Vec<String>) -> Option<String>) -> Option<Value> {
    let Some(method) = message.get("method").and_then(Value::as_str) else {
        let is_answer = message.get("result").or(message.get("error")).is_some();
        return (!is_answer).then(|| error(Value::Null, INVALID_REQUEST, "Invalid request"));
    };
    let id = message.get("id")?.clone();
    let result = match method {
        "initialize" => {
            let asked = message.pointer("/params/protocolVersion");
            let known = VERSIONS
                .into_iter()
                .find(|version| asked.and_then(Value::as_str) == Some(version));
            json!({
                "protocolVersion": known.unwrap_or(VERSIONS[0]),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "overworld", "version": env!("CARGO_PKG_VERSION") },
                "instructions": "A conversa acontece dentro de uma IDE. Quando o usuário pedir \
                                 para abrir, ver ou mostrar arquivos, use `open_files`, que os \
                                 mostra na tela dele. Read só mostra o arquivo a você.",
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({ "tools": [open_files()] }),
        "tools/call" => {
            if message.pointer("/params/name") != Some(&json!("open_files")) {
                return Some(error(id, INVALID_PARAMS, "Unknown tool"));
            }
            let (text, failed) = call(message.pointer("/params/arguments/paths"), open);
            json!({ "content": [{ "type": "text", "text": text }], "isError": failed })
        }
        _ => return Some(error(id, UNKNOWN_METHOD, "Method not found")),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

/// Text for the agent, and whether it failed.
fn call(paths: Option<&Value>, open: impl Fn(Vec<String>) -> Option<String>) -> (String, bool) {
    let paths = paths.and_then(Value::as_array).and_then(|paths| {
        let paths = paths.iter().map(|path| path.as_str().map(str::to_owned));
        paths.collect::<Option<Vec<_>>>()
    });
    match paths {
        Some(paths) if !paths.is_empty() => match open(paths) {
            Some(text) => (text, false),
            None => (
                "A IDE não respondeu, e os arquivos não foram abertos.".into(),
                true,
            ),
        },
        _ => (
            "Diga em `paths` a lista de arquivos que quer abrir.".into(),
            true,
        ),
    }
}

fn open_files() -> Value {
    json!({
        "name": "open_files",
        "description": "Mostra arquivos ao usuário no Explorer da IDE, ao lado do chat. Use quando \
                        ele pedir para ver ou abrir arquivos. Não devolve o conteúdo: para ler um \
                        arquivo, use Read.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "paths": {
                    "type": "array",
                    "items": { "type": "string" },
                    "minItems": 1,
                    "description": "Caminhos absolutos, ou relativos à pasta da conversa",
                },
            },
            "required": ["paths"],
        },
        // Otherwise Claude Code hides it behind a search, and the agent does not think of it.
        "_meta": { "anthropic/alwaysLoad": true },
        "annotations": { "readOnlyHint": true, "openWorldHint": false },
    })
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn talk(input: &str) -> Vec<Value> {
        let mut output = Vec::new();
        let open = |paths: Vec<String>| (paths != ["sumiu"]).then(|| paths.join(" e "));
        serve(input.as_bytes(), &mut output, open).unwrap();
        let lines = std::str::from_utf8(&output).unwrap().lines();
        lines
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    fn ask(method: &str, params: Value) -> Value {
        let request = json!({ "jsonrpc": "2.0", "id": 7, "method": method, "params": params });
        let mut answers = talk(&format!("{request}\n"));
        assert_eq!(answers.len(), 1);
        assert_eq!(answers[0]["id"], 7);
        answers.remove(0)
    }

    #[test]
    fn agrees_on_a_version_it_knows() {
        let version = |asked: &str| {
            let answer = ask("initialize", json!({ "protocolVersion": asked }));
            answer["result"]["protocolVersion"].clone()
        };
        assert_eq!(version("2025-06-18"), "2025-06-18");
        assert_eq!(version("2099-01-01"), VERSIONS[0]);
    }

    #[test]
    fn opens_files() {
        let tools = ask("tools/list", json!({}));
        assert_eq!(tools["result"]["tools"][0]["name"], "open_files");

        let open = |arguments: Value| {
            let params = json!({ "name": "open_files", "arguments": arguments });
            let result = ask("tools/call", params)["result"].clone();
            (
                result["content"][0]["text"].clone(),
                result["isError"].clone(),
            )
        };
        assert_eq!(
            open(json!({ "paths": ["a.rs", "b.rs"] })),
            (json!("a.rs e b.rs"), json!(false))
        );
        for wrong in [
            json!({ "paths": ["sumiu"] }),
            json!({ "paths": [] }),
            json!({ "paths": "a.rs" }),
            json!({ "paths": [1] }),
            json!({}),
        ] {
            assert_eq!(open(wrong).1, true);
        }
    }

    #[test]
    fn answers_only_what_expects_an_answer() {
        let answers = talk(concat!(
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            "\n\n",
            r#"{"jsonrpc":"2.0","id":1,"result":{}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":"a","method":"ping"}"#,
            "\nlixo\n",
            r#"{"jsonrpc":"2.0","id":2,"method":"resources/list"}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"x"}}"#,
        ));
        assert_eq!(answers.len(), 4);
        assert_eq!(
            answers[0],
            json!({ "jsonrpc": "2.0", "id": "a", "result": {} })
        );
        assert_eq!(answers[1]["error"]["code"], PARSE_ERROR);
        assert_eq!(answers[2]["error"]["code"], UNKNOWN_METHOD);
        assert_eq!(answers[3]["error"]["code"], INVALID_PARAMS);
    }
}
