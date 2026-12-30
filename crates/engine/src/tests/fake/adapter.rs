//! How the fake speaks. On purpose, nothing here looks like a real provider.

use agent_client_protocol::v1::schema::Meta;
use overworld_agent::gate::{Action, Intent, Shell};
use overworld_agent::{Adapter, Briefing, Guard, Refusal};
use serde_json::{Value, json};

pub struct Fake;

impl Adapter for Fake {
    fn can_block(&self) -> bool {
        true
    }

    fn opening(&self, guard: Option<&Guard>, briefing: &Briefing) -> Meta {
        let guard = guard.map(|guard| json!(guard.args));
        Meta::from_iter([("fakeGuard".to_owned(), json!(guard)), ("fakeSkills".to_owned(), json!(briefing.skills))])
    }

    fn skill_call(&self, name: &str) -> String {
        format!("with {name}:")
    }

    fn intent(&self, input: &Value) -> Intent {
        let text = |key: &str| Some(input[key].as_str()?.to_owned());
        let action = match (text("writes"), text("runs")) {
            (Some(path), _) => Action::Write(path),
            (_, Some(command)) => Action::Run(command, Shell::Posix),
            _ => Action::Unreadable,
        };
        Intent {
            call: text("id"),
            folder: text("in"),
            drafts: Vec::new(),
            action,
        }
    }

    fn refusal(&self, meta: Option<&Meta>) -> Option<Refusal> {
        match meta?.get("fakeRefusal")?.as_str()? {
            "user" => Some(Refusal::User),
            "rule" => Some(Refusal::Rule),
            other => panic!("unexpected: {other}"),
        }
    }

    fn refusal_reason<'a>(&self, text: &'a str) -> &'a str {
        text.strip_prefix("Blocked! ").unwrap_or(text)
    }
}
