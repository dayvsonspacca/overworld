//! Conversations of the demo.

use overworld_core::model::{
    Message, MessageBody, MessageId, Question, QuestionId, QuestionOption, Timestamp,
    ToolCall, ToolKind, ToolState,
};

pub const REPLY: &str = "Done. The form now checks the email before sending and shows the error \
under the field, without clearing what was typed.\n\nThree details:\n\n\
- The **Sign in** button stays off until the answer arrives, so two clicks do not open two \
sessions.\n- The wrong password message does not say which of the two fields is wrong.\n- The new \
test covers both cases:\n\n```rust\n#[tokio::test]\nasync fn wrong_password_opens_no_session() {\n    \
let app = App::for_tests().await;\n    let answer = app.sign_in(\"ana@shop.com\", \"wrong\").await;\n    \
assert_eq!(answer.status(), StatusCode::UNAUTHORIZED);\n}\n```\n\nShould I also handle the \
lockout after five attempts?";

const EXPLANATION: &str = "Login keeps the session in memory today, in `session.rs`. That works with a \
single process, but every restart of the server signs everyone out.\n\n### What I would do\n\n1. Move \
the session to Redis, which is already in `compose.yml`\n2. Keep only the signed identifier in the \
cookie\n3. Renew the session on each visit, up to **30 days**\n\n| Where it lives | Restart ends it | Can \
be ended remotely |\n|---|---|---|\n| Memory | Yes | No |\n| Signed cookie | No | No |\n| \
Redis | No | Yes |\n\nThe main change is small:\n\n```rust\npub async fn login(\n    \
State(app): State<App>,\n    Form(form): Form<LoginForm>,\n) -> Result<(CookieJar, Redirect), \
LoginError> {\n    let user = app.users.authenticate(&form.email, &form.password).await?;\n    let \
session = app.sessions.open(user.id, LIFETIME).await?;\n\n    Ok((cookie_for(&session), \
Redirect::to(\"/account\")))\n}\n```\n\nThe rest of the code keeps calling `Session::current()` and does \
not need to change.";

fn tool(kind: ToolKind, title: &str, state: ToolState, detail: &str) -> ToolCall {
    ToolCall { key: format!("{kind:?}-{title}"), kind, title: title.into(), state, detail: detail.into() }
}

/// Tool calls made before `REPLY`.
pub fn reply_tools() -> Vec<ToolCall> {
    vec![
        tool(ToolKind::Read, "src/screens/login.rs", ToolState::Done, "84 lines"),
        tool(ToolKind::Edit, "src/screens/login.rs", ToolState::Done, "+18 \u{2212}4"),
        tool(ToolKind::Command, "cargo test login", ToolState::Done, "running 6 tests\ntest result: ok. 6 passed; 0 failed"),
    ]
}

fn question() -> Question {
    let option = |key: &str, label: &str, detail: &str| QuestionOption {
        key: key.into(),
        label: label.into(),
        detail: Some(detail.into()),
    };
    Question {
        id: QuestionId::new(),
        text: "How long should people stay signed in?".into(),
        options: vec![
            option("30d", "30 days, renewed on each visit", "Weekly shoppers never have to sign in again"),
            option("session", "Until the browser closes", "Safer on shared computers"),
            option("choice", "Let each person choose", "A \u{201c}Keep me signed in\u{201d} box on the form"),
        ],
        free_text: true,
        answer: None,
    }
}

struct Script {
    at: Timestamp,
    messages: Vec<Message>,
}

impl Script {
    fn say(&mut self, body: MessageBody) -> &mut Self {
        self.at += 4_000;
        self.messages.push(Message { id: MessageId::new(), at: self.at, body });
        self
    }
    fn user(&mut self, text: &str) -> &mut Self {
        self.say(MessageBody::User { text: text.into() })
    }
    fn agent(&mut self, text: &str) -> &mut Self {
        self.say(MessageBody::Agent { text: text.into() })
    }
    fn tool(&mut self, kind: ToolKind, title: &str, state: ToolState, detail: &str) -> &mut Self {
        self.say(MessageBody::Tool(tool(kind, title, state, detail)))
    }
}

/// The conversation of the thread called `title`, ending at `end`.
#[must_use]
pub fn conversation(title: &str, end: Timestamp) -> Vec<Message> {
    use ToolKind::{Command, Edit, Read, Search, Web};
    use ToolState::{Denied, Done, Failed, Running};
    let mut s = Script { at: end - 180_000, messages: Vec::new() };
    match title {
        "Login screen" => {
            s.user("Everyone gets signed out whenever I restart the server. Find out why and tell me what you would do, without changing anything yet.")
                .agent("Let me look at how the session is stored.")
                .tool(Search, "Session::", Done, "src/session.rs:12\nsrc/session.rs:41\nsrc/screens/login.rs:23\nsrc/screens/account.rs:9")
                .tool(Read, "src/session.rs", Done, "112 lines")
                .tool(Read, "src/screens/login.rs", Done, "84 lines")
                .tool(Read, "compose.yml", Done, "31 lines")
                .agent(EXPLANATION)
                .user("Good, go with Redis.")
                .say(MessageBody::Notice { text: "Worktree created at overworld/login-screen. The .env was copied.".into() })
                .tool(Edit, "src/session.rs", Done, "@@ -12,9 +12,14 @@\n-    open: Mutex<HashMap<Id, Session>>,\n+    redis: redis::aio::ConnectionManager,\n+    lifetime: Duration,")
                .tool(Edit, "src/screens/login.rs", Done, "@@ -21,4 +21,6 @@\n-    let session = Session::new(user.id);\n+    let session = app.sessions.open(user.id, LIFETIME).await?;")
                .tool(Command, "git worktree add ../session-test", Denied, "Overworld takes care of worktrees. Keep working in overworld/login-screen.")
                .tool(Command, "cargo test session", Failed, "error[E0433]: failed to resolve: use of undeclared crate or module `redis`\n --> src/session.rs:3:5")
                .tool(Edit, "Cargo.toml", Done, "@@ -14,3 +14,4 @@\n+redis = { version = \"0.32\", features = [\"tokio-comp\"] }")
                .tool(Command, "cargo test session", Done, "running 9 tests\ntest session::expires ... ok\ntest session::renews ... ok\n\ntest result: ok. 9 passed; 0 failed")
                .agent("The session now survives a restart and all 9 tests pass. Before I settle how long it lasts, I need a decision from you.")
                .say(MessageBody::Question(question()));
        }
        "Cart loses items on reload" => {
            s.user("If I reload the page with 3 items in the cart, it sometimes comes back with 2. Can you reproduce it?")
                .tool(Read, "web/cart.ts", Done, "146 lines")
                .tool(Command, "npm run test -- cart", Done, "Tests  1 failed | 11 passed (12)")
                .agent("Yes. Two saves go out almost together, and the second one starts from an old copy of the cart:\n\n```ts\nconst current = cart.value\nawait save({ ...current, items: [...current.items, item] })\n```\n\nWhile `save` waits for the server, another click reads the same `current`. I will queue the saves")
                .tool(Edit, "web/cart.ts", Done, "+22 \u{2212}7")
                .tool(Command, "npm run test -- cart", Running, "");
        }
        "Gate refuses worktrees made by the agent" => {
            s.user("The gate has to refuse `git worktree add` and tell the agent why.")
                .tool(Read, "crates/agent/src/gate.rs", Done, "203 lines")
                .tool(Edit, "crates/agent/src/gate.rs", Done, "+61 \u{2212}8")
                .tool(Command, "scripts/cargo.sh test -p overworld-agent", Done, "test result: ok. 31 passed; 0 failed")
                .agent("Done. The gate refuses `git worktree add` even after a `cd` or inside `sh -c`, and gives the agent the path of the right worktree.\n\nWhat it does **not** catch: a project script that creates a worktree on its own. Those show up in Worktrees.");
        }
        "Pix webhook arrives twice" => {
            s.user("The bank sends the same webhook twice and we credit the customer twice. The second one must do nothing.")
                .tool(Search, "webhook", Done, "src/pix/webhook.rs\nsrc/pix/credit.rs")
                .tool(Web, "Pix: idempotent webhooks", Done, "bcb.gov.br")
                .agent("The identifier that never repeats is `endToEndId`. I will add a unique index on it and");
        }
        "How does Rune draw text?" => {
            s.user("How does Rune draw text? Just the outline.")
                .agent("In three steps:\n\n1. **Shaping:** picks the font and turns letters into glyphs\n2. **Lines:** breaks the paragraph to the width it has\n3. **Painting:** the GPU fills each glyph from its outline, with no stored letter images\n\nThe first two are cached, so resizing the window only breaks the lines again.");
        }
        _ => {
            s.user(title).tool(Read, "README.md", Done, "58 lines").agent(REPLY);
        }
    }
    s.messages
}
