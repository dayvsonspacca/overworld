//! Files and diffs of the demo.

use overworld_core::model::{FileDiff, FileEntry};

const SESSAO_BEFORE: &str = r#"use std::collections::HashMap;
use std::sync::Mutex;

use crate::usuario::Id;

/// Quem está conectado agora.
#[derive(Default)]
pub struct Sessoes {
    abertas: Mutex<HashMap<Token, Id>>,
}

impl Sessoes {
    pub fn abrir(&self, usuario: Id) -> Token {
        let token = Token::novo();
        self.abertas.lock().unwrap().insert(token.clone(), usuario);
        token
    }

    pub fn atual(&self, token: &Token) -> Option<Id> {
        self.abertas.lock().unwrap().get(token).copied()
    }

    pub fn encerrar(&self, token: &Token) {
        self.abertas.lock().unwrap().remove(token);
    }
}
"#;

const SESSAO_AFTER: &str = r#"use std::time::Duration;

use redis::AsyncCommands;
use redis::aio::ConnectionManager;

use crate::usuario::Id;

/// Quem está conectado agora. Fica no Redis para sobreviver a um reinício.
#[derive(Clone)]
pub struct Sessoes {
    redis: ConnectionManager,
    validade: Duration,
}

impl Sessoes {
    pub async fn abrir(&self, usuario: Id) -> redis::RedisResult<Token> {
        let token = Token::novo();
        let mut redis = self.redis.clone();
        let _: () = redis.set_ex(token.chave(), usuario, self.validade.as_secs()).await?;
        Ok(token)
    }

    /// Devolve o dono da sessão e renova a validade dela.
    pub async fn atual(&self, token: &Token) -> redis::RedisResult<Option<Id>> {
        let mut redis = self.redis.clone();
        redis.get_ex(token.chave(), redis::Expiry::EX(self.validade.as_secs())).await
    }

    pub async fn encerrar(&self, token: &Token) -> redis::RedisResult<()> {
        self.redis.clone().del(token.chave()).await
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
    senha: String,
}

pub async fn login(
    State(app): State<App>,
    jar: CookieJar,
    Form(form): Form<LoginForm>,
) -> Result<(CookieJar, Redirect), LoginError> {
    let usuario = app.usuarios.autenticar(&form.email, &form.senha).await?;
    let token = app.sessoes.abrir(usuario.id);

    Ok((jar.add(token.cookie()), Redirect::to("/conta")))
}
"#;

const LOGIN_AFTER: &str = r#"use axum::extract::{Form, State};
use axum::response::Redirect;
use axum_extra::extract::CookieJar;

use crate::App;

#[derive(serde::Deserialize)]
pub struct LoginForm {
    email: String,
    senha: String,
}

pub async fn login(
    State(app): State<App>,
    jar: CookieJar,
    Form(form): Form<LoginForm>,
) -> Result<(CookieJar, Redirect), LoginError> {
    let email = form.email.trim().to_lowercase();
    let usuario = app.usuarios.autenticar(&email, &form.senha).await?;
    let token = app.sessoes.abrir(usuario.id).await?;

    Ok((jar.add(token.cookie()), Redirect::to("/conta")))
}
"#;

const CARGO_BEFORE: &str = "[package]\nname = \"loja-web\"\nversion = \"0.8.2\"\nedition = \"2024\"\n\n[dependencies]\naxum = \"0.8\"\naxum-extra = { version = \"0.10\", features = [\"cookie\"] }\nserde = { version = \"1\", features = [\"derive\"] }\ntokio = { version = \"1\", features = [\"full\"] }\n";
const CARGO_AFTER: &str = "[package]\nname = \"loja-web\"\nversion = \"0.8.2\"\nedition = \"2024\"\n\n[dependencies]\naxum = \"0.8\"\naxum-extra = { version = \"0.10\", features = [\"cookie\"] }\nredis = { version = \"0.32\", features = [\"tokio-comp\", \"connection-manager\"] }\nserde = { version = \"1\", features = [\"derive\"] }\ntokio = { version = \"1\", features = [\"full\"] }\n";

const TESTE: &str = r#"use loja_web::App;

#[tokio::test]
async fn sessao_sobrevive_ao_reinicio() {
    let app = App::de_teste().await;
    let token = app.entrar("ana@loja.com", "correta").await;

    let outra = App::de_teste().await;
    assert!(outra.sessoes.atual(&token).await.unwrap().is_some());
}
"#;

const README: &str = "# loja-web\n\nLoja em Rust com Axum. A página de produto e o carrinho ficam em `web/`.\n\n```sh\ndocker compose up -d\ncargo run\n```\n\nAbra http://localhost:3000.\n";

const CARRINHO: &str = "import { signal } from '@preact/signals'\n\nexport type Item = { sku: string; quantidade: number }\n\nexport const carrinho = signal<{ itens: Item[] }>({ itens: [] })\n\n/** Grava uma mudança por vez, na ordem em que foram pedidas. */\nlet fila: Promise<void> = Promise.resolve()\n\nexport function adicionar(item: Item): Promise<void> {\n  fila = fila.then(async () => {\n    const itens = [...carrinho.value.itens, item]\n    await fetch('/carrinho', { method: 'PUT', body: JSON.stringify({ itens }) })\n    carrinho.value = { itens }\n  })\n  return fila\n}\n";

const FILES: [(&str, &str); 7] = [
    ("Cargo.toml", CARGO_AFTER),
    ("README.md", README),
    ("compose.yml", "services:\n  redis:\n    image: redis:8-alpine\n    ports: [\"6379:6379\"]\n  banco:\n    image: postgres:18\n    environment:\n      POSTGRES_PASSWORD: local\n"),
    ("src/sessao.rs", SESSAO_AFTER),
    ("src/telas/login.rs", LOGIN_AFTER),
    ("tests/sessao.rs", TESTE),
    ("web/carrinho.ts", CARRINHO),
];

/// Files that exist but have no content in the demo.
const OTHERS: [&str; 14] = [
    ".env.example", "Cargo.lock", "assets/logo.svg", "migrations/0001_usuarios.sql",
    "migrations/0002_pedidos.sql", "src/erro.rs", "src/main.rs", "src/pedidos.rs",
    "src/telas/conta.rs", "src/telas/mod.rs", "src/telas/produto.rs", "src/usuario.rs",
    "web/estilo.css", "web/produto.ts",
];

pub fn entries() -> Vec<FileEntry> {
    let mut paths: Vec<&str> = FILES.iter().map(|f| f.0).chain(OTHERS).collect();
    paths.sort_unstable();
    let mut entries: Vec<FileEntry> = ["assets", "migrations", "src", "src/telas", "tests", "web"]
        .map(|p| FileEntry { path: p.into(), is_dir: true })
        .into();
    entries.extend(paths.into_iter().map(|p| FileEntry { path: p.into(), is_dir: false }));
    entries
}

pub fn content(path: &str) -> Result<String, String> {
    match FILES.iter().find(|f| f.0 == path) {
        Some((_, text)) => Ok((*text).into()),
        None if path.ends_with(".svg") => Err("Este arquivo não é texto.".into()),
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
        diff("src/sessao.rs", SESSAO_BEFORE, SESSAO_AFTER, 22, 15),
        diff("src/telas/login.rs", LOGIN_BEFORE, LOGIN_AFTER, 3, 2),
        diff("tests/sessao.rs", "", TESTE, 10, 0),
    ]
}
