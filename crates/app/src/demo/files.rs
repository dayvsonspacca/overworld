//! Files and diffs of the demo.

use overworld_core::model::{FileDiff, FileEntry};

const SESSION_BEFORE: &str = r#"use std::collections::HashMap;
use std::sync::Mutex;

use crate::user::Id;

/// Who is signed in now.
#[derive(Default)]
pub struct Sessions {
    open: Mutex<HashMap<Token, Id>>,
}

impl Sessions {
    pub fn open(&self, user: Id) -> Token {
        let token = Token::new();
        self.open.lock().unwrap().insert(token.clone(), user);
        token
    }

    pub fn current(&self, token: &Token) -> Option<Id> {
        self.open.lock().unwrap().get(token).copied()
    }

    pub fn close(&self, token: &Token) {
        self.open.lock().unwrap().remove(token);
    }
}
"#;

const SESSION_AFTER: &str = r#"use std::time::Duration;

use redis::AsyncCommands;
use redis::aio::ConnectionManager;

use crate::user::Id;

/// Who is signed in now. Lives in Redis to survive a restart.
#[derive(Clone)]
pub struct Sessions {
    redis: ConnectionManager,
    lifetime: Duration,
}

impl Sessions {
    pub async fn open(&self, user: Id) -> redis::RedisResult<Token> {
        let token = Token::new();
        let mut redis = self.redis.clone();
        let _: () = redis.set_ex(token.key(), user, self.lifetime.as_secs()).await?;
        Ok(token)
    }

    /// Returns the owner of the session and renews it.
    pub async fn current(&self, token: &Token) -> redis::RedisResult<Option<Id>> {
        let mut redis = self.redis.clone();
        redis.get_ex(token.key(), redis::Expiry::EX(self.lifetime.as_secs())).await
    }

    pub async fn close(&self, token: &Token) -> redis::RedisResult<()> {
        self.redis.clone().del(token.key()).await
    }
}
"#;

const LOGIN_BEFORE: &str = r#"use axum::extract::{Form, State};
use axum::response::Redirect;
use axum_extra::extract::CookieJar;

use crate::App;

#[derive(serde::Deserialize)]
pub struct LoginForm {
    email: String,
    password: String,
}

pub async fn login(
    State(app): State<App>,
    jar: CookieJar,
    Form(form): Form<LoginForm>,
) -> Result<(CookieJar, Redirect), LoginError> {
    let user = app.users.authenticate(&form.email, &form.password).await?;
    let token = app.sessions.open(user.id);

    Ok((jar.add(token.cookie()), Redirect::to("/account")))
}
"#;

const LOGIN_AFTER: &str = r#"use axum::extract::{Form, State};
use axum::response::Redirect;
use axum_extra::extract::CookieJar;

use crate::App;

#[derive(serde::Deserialize)]
pub struct LoginForm {
    email: String,
    password: String,
}

pub async fn login(
    State(app): State<App>,
    jar: CookieJar,
    Form(form): Form<LoginForm>,
) -> Result<(CookieJar, Redirect), LoginError> {
    let email = form.email.trim().to_lowercase();
    let user = app.users.authenticate(&email, &form.password).await?;
    let token = app.sessions.open(user.id).await?;

    Ok((jar.add(token.cookie()), Redirect::to("/account")))
}
"#;

const CARGO_BEFORE: &str = "[package]\nname = \"web-shop\"\nversion = \"0.8.2\"\nedition = \"2024\"\n\n[dependencies]\naxum = \"0.8\"\naxum-extra = { version = \"0.10\", features = [\"cookie\"] }\nserde = { version = \"1\", features = [\"derive\"] }\ntokio = { version = \"1\", features = [\"full\"] }\n";
const CARGO_AFTER: &str = "[package]\nname = \"web-shop\"\nversion = \"0.8.2\"\nedition = \"2024\"\n\n[dependencies]\naxum = \"0.8\"\naxum-extra = { version = \"0.10\", features = [\"cookie\"] }\nredis = { version = \"0.32\", features = [\"tokio-comp\", \"connection-manager\"] }\nserde = { version = \"1\", features = [\"derive\"] }\ntokio = { version = \"1\", features = [\"full\"] }\n";

const TEST: &str = r#"use web_shop::App;

#[tokio::test]
async fn session_survives_a_restart() {
    let app = App::for_tests().await;
    let token = app.sign_in("ana@shop.com", "right").await;

    let other = App::for_tests().await;
    assert!(other.sessions.current(&token).await.unwrap().is_some());
}
"#;

const README: &str = "# web-shop\n\nA shop in Rust with Axum. The product page and the cart live in `web/`.\n\n```sh\ndocker compose up -d\ncargo run\n```\n\nOpen http://localhost:3000.\n";

const CART: &str = "import { signal } from '@preact/signals'\n\nexport type Item = { sku: string; quantity: number }\n\nexport const cart = signal<{ items: Item[] }>({ items: [] })\n\n/** Saves one change at a time, in the order they were asked for. */\nlet queue: Promise<void> = Promise.resolve()\n\nexport function add(item: Item): Promise<void> {\n  queue = queue.then(async () => {\n    const items = [...cart.value.items, item]\n    await fetch('/cart', { method: 'PUT', body: JSON.stringify({ items }) })\n    cart.value = { items }\n  })\n  return queue\n}\n";

const FILES: [(&str, &str); 7] = [
    ("Cargo.toml", CARGO_AFTER),
    ("README.md", README),
    ("compose.yml", "services:\n  redis:\n    image: redis:8-alpine\n    ports: [\"6379:6379\"]\n  database:\n    image: postgres:18\n    environment:\n      POSTGRES_PASSWORD: local\n"),
    ("src/session.rs", SESSION_AFTER),
    ("src/screens/login.rs", LOGIN_AFTER),
    ("tests/session.rs", TEST),
    ("web/cart.ts", CART),
];

/// Files that exist but have no content in the demo.
const OTHERS: [&str; 14] = [
    ".env.example", "Cargo.lock", "assets/logo.svg", "migrations/0001_users.sql",
    "migrations/0002_orders.sql", "src/error.rs", "src/main.rs", "src/orders.rs",
    "src/screens/account.rs", "src/screens/mod.rs", "src/screens/product.rs", "src/user.rs",
    "web/style.css", "web/product.ts",
];

pub fn entries() -> Vec<FileEntry> {
    let mut paths: Vec<&str> = FILES.iter().map(|f| f.0).chain(OTHERS).collect();
    paths.sort_unstable();
    let mut entries: Vec<FileEntry> = ["assets", "migrations", "src", "src/screens", "tests", "web"]
        .map(|p| FileEntry { path: p.into(), is_dir: true })
        .into();
    entries.extend(paths.into_iter().map(|p| FileEntry { path: p.into(), is_dir: false }));
    entries
}

pub fn content(path: &str) -> Result<String, String> {
    match FILES.iter().find(|f| f.0 == path) {
        Some((_, text)) => Ok((*text).into()),
        None if path.ends_with(".svg") => Err("This file is not text.".into()),
        None => Ok(format!("// {path}\n")),
    }
}

pub fn diffs() -> Vec<FileDiff> {
    let diff = |path: &str, before: &str, after: &str, added, removed| FileDiff {
        path: path.into(),
        before: before.into(),
        after: after.into(),
        added,
        removed,
    };
    vec![
        diff("Cargo.toml", CARGO_BEFORE, CARGO_AFTER, 1, 0),
        diff("src/session.rs", SESSION_BEFORE, SESSION_AFTER, 22, 15),
        diff("src/screens/login.rs", LOGIN_BEFORE, LOGIN_AFTER, 3, 2),
        diff("tests/session.rs", "", TEST, 10, 0),
    ]
}
