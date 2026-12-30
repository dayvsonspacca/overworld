//! How the fake uses tools and asks the user.

use agent_client_protocol::Error;
use agent_client_protocol::v1::schema::{
    CreateElicitationRequest, RequestPermissionRequest, SessionNotification,
};
use serde_json::{Value, json};

use super::gate::Verdict;
use super::script::{Outcome, Step, Turn, fresh};

fn notification(session: &str, update: &Value) -> SessionNotification {
    serde_json::from_value(json!({ "sessionId": session, "update": update })).unwrap()
}

fn ended(call: &str, name: &str, status: &str, text: &str, refusal: Option<&str>) -> Value {
    json!({ "sessionUpdate": "tool_call_update", "toolCallId": call, "status": status,
        "content": [{ "type": "content", "content": { "type": "text", "text": text } }],
        "_meta": { "claudeCode": { "toolName": name, "nonExecutionKind": refusal } } })
}

impl Turn {
    fn update(&self, update: Value) -> Result<(), Error> {
        self.client.send_notification(notification(&self.session.id, &update))
    }

    pub fn say(&self, message: &str, text: &str) -> Result<(), Error> {
        self.update(json!({ "sessionUpdate": "agent_message_chunk", "messageId": message,
            "content": { "type": "text", "text": text } }))
    }

    /// Runs a tool as Claude Code does: shows it, asks the hook, and obeys.
    pub async fn call(&self, step: &Step, hasty: bool) -> Result<Outcome, Error> {
        let id = fresh("call");
        let folder = &self.session.folder;
        let (name, title, kind, input) = match step {
            Step::Write { path, content } => {
                let path = folder.join(path);
                let input = json!({ "file_path": path, "content": content });
                ("Write", format!("Write {}", path.display()), "edit", input)
            }
            Step::Run(command) => {
                ("Bash", command.clone(), "execute", json!({ "command": command }))
            }
            other => panic!("not a tool: {other:?}"),
        };
        let ended = |status, text: &str, refusal| ended(&id, name, status, text, refusal);
        let shown = json!({ "sessionUpdate": "tool_call", "toolCallId": id, "title": title,
            "kind": kind, "status": "pending", "rawInput": input,
            "_meta": { "claudeCode": { "toolName": name } } });
        let question = json!({ "session_id": self.session.id, "cwd": folder,
            "hook_event_name": "PreToolUse", "tool_name": name, "tool_input": input,
            "tool_use_id": id });

        if !hasty {
            self.update(shown.clone())?;
        }
        let verdict = tokio::select! {
            verdict = self.session.hook.judge(question) => verdict,
            () = self.stop.cancelled() => {
                self.update(ended("failed", "Interrupted", Some("interrupted")))?;
                return Ok(Outcome::Stopped);
            }
        };
        if hasty {
            self.update(shown)?;
        }
        match verdict {
            Verdict::Allow => {}
            Verdict::Deny(reason) => {
                let text = format!("PreToolUse:{name} hook error: {reason}");
                self.update(ended("failed", &text, Some("hook")))?;
                let moving = reason.contains("moving this conversation");
                return Ok(if moving { Outcome::Moving } else { Outcome::Next });
            }
            Verdict::Ask => {
                let request = self.permission(&id, &input);
                let answer = self.client.send_request(request).block_task().await?;
                let answer = serde_json::to_value(answer.outcome).unwrap();
                match answer["optionId"].as_str() {
                    Some("yes") => {}
                    Some(_) => {
                        self.update(ended("failed", "Said no", Some("user-rejected")))?;
                        return Ok(Outcome::Next);
                    }
                    None => {
                        self.update(ended("failed", "Interrupted", Some("interrupted")))?;
                        return Ok(Outcome::Stopped);
                    }
                }
            }
        }
        let (status, output) = self.execute(step).await;
        self.update(ended(status, &output, None))?;
        Ok(Outcome::Next)
    }

    async fn execute(&self, step: &Step) -> (&'static str, String) {
        let folder = &self.session.folder;
        match step {
            Step::Write { path, content } => {
                let path = folder.join(path);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, content.replace("\\n", "\n")).unwrap();
                ("completed", "Written".into())
            }
            Step::Run(command) => {
                let mut run = tokio::process::Command::new("sh");
                let run = run.args(["-c", command]).current_dir(folder).output();
                let output = run.await.unwrap();
                let text = [output.stdout, output.stderr].concat();
                let ok = output.status.success();
                let text = String::from_utf8_lossy(&text).into_owned();
                (if ok { "completed" } else { "failed" }, text)
            }
            other => panic!("not a tool: {other:?}"),
        }
    }

    fn permission(&self, call: &str, input: &Value) -> RequestPermissionRequest {
        serde_json::from_value(json!({
            "sessionId": self.session.id,
            "toolCall": { "toolCallId": call, "title": "A tool", "rawInput": input },
            "options": [
                { "optionId": "yes", "name": "Yes", "kind": "allow_once" },
                { "optionId": "always", "name": "Always", "kind": "allow_always" },
                { "optionId": "no", "name": "No", "kind": "reject_once" },
            ],
        }))
        .unwrap()
    }

    pub async fn withdraw(&self) -> Result<(), Error> {
        let request = self.permission(&fresh("call"), &json!({}));
        let sent = self.client.send_request(request);
        let handle = sent.cancellation_handle();
        self.fake.reach("withdraw").await;
        handle.cancel()?;
        let _ = sent.block_task().await;
        Ok(())
    }

    pub async fn ask(&self) -> Result<Outcome, Error> {
        let request = json!({
            "sessionId": self.session.id, "mode": "form", "message": "Please answer.",
            "requestedSchema": { "type": "object", "properties": {
                "question_0": { "type": "string", "description": "Which color?",
                    "oneOf": [{ "const": "Blue", "title": "Blue" },
                              { "const": "Red", "title": "Red" }] },
            } },
        });
        let request: CreateElicitationRequest = serde_json::from_value(request).unwrap();
        let answer = self.client.send_request(request).block_task().await?;
        let answer = serde_json::to_value(answer).unwrap();
        let Some(color) = answer.pointer("/content/question_0").and_then(Value::as_str) else {
            return Ok(Outcome::Stopped);
        };
        self.say(&fresh("message"), &format!("Painting in {color}"))?;
        Ok(Outcome::Next)
    }

    /// The call ends once the point `linger` is released, whatever the turn does.
    pub fn linger(&self) -> Result<(), Error> {
        let id = fresh("call");
        self.update(json!({ "sessionUpdate": "tool_call", "toolCallId": id, "title": "Tests",
            "kind": "execute", "status": "in_progress", "rawInput": { "command": "Tests" } }))?;
        let (fake, client) = (self.fake.clone(), self.client.clone());
        let session = self.session.id.clone();
        tokio::spawn(async move {
            fake.reach("linger").await;
            let update = ended(&id, "Bash", "completed", "Passed", None);
            let _ = client.send_notification(notification(&session, &update));
        });
        Ok(())
    }
}
