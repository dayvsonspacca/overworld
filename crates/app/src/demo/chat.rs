//! Conversations of the demo.

use overworld_core::model::{
    Message, MessageBody, MessageId, Question, QuestionId, QuestionOption, Timestamp,
    ToolCall, ToolKind, ToolState,
};

pub const REPLY: &str = "Feito. O formulário agora valida o e-mail antes de enviar e mostra o erro \
embaixo do campo, sem limpar o que já foi digitado.\n\nTrês detalhes:\n\n\
- O botão **Entrar** fica desligado enquanto a resposta não chega, então dois cliques não abrem \
duas sessões.\n- A mensagem de senha errada não diz qual dos dois campos está errado.\n- O teste \
novo cobre os dois casos:\n\n```rust\n#[tokio::test]\nasync fn senha_errada_nao_abre_sessao() {\n    \
let app = App::de_teste().await;\n    let resposta = app.entrar(\"ana@loja.com\", \"errada\").await;\n    \
assert_eq!(resposta.status(), StatusCode::UNAUTHORIZED);\n}\n```\n\nQuer que eu trate também o \
bloqueio depois de cinco tentativas?";

const EXPLANATION: &str = "O login hoje guarda a sessão em memória, em `sessao.rs`. Funciona com um \
processo só, mas cai toda vez que o servidor reinicia.\n\n### O que eu faria\n\n1. Mover a sessão \
para o Redis, que já está no `compose.yml`\n2. Guardar no cookie só o identificador, assinado\n3. \
Renovar a validade a cada acesso, com limite de **30 dias**\n\n| Onde fica | Reinício derruba | Dá para \
encerrar de longe |\n|---|---|---|\n| Memória | Sim | Não |\n| Cookie assinado | Não | Não |\n| \
Redis | Não | Sim |\n\nA mudança principal fica pequena:\n\n```rust\npub async fn login(\n    \
State(app): State<App>,\n    Form(form): Form<LoginForm>,\n) -> Result<(CookieJar, Redirect), \
LoginError> {\n    let usuario = app.usuarios.autenticar(&form.email, &form.senha).await?;\n    let \
sessao = app.sessoes.abrir(usuario.id, VALIDADE).await?;\n\n    Ok((cookie_de(&sessao), \
Redirect::to(\"/conta\")))\n}\n```\n\nO resto do código continua chamando `Sessao::atual()` e não \
precisa mudar.";

fn tool(kind: ToolKind, title: &str, state: ToolState, detail: &str) -> ToolCall {
    ToolCall { key: format!("{kind:?}-{title}"), kind, title: title.into(), state, detail: detail.into() }
}

/// Tool calls made before `REPLY`.
pub fn reply_tools() -> Vec<ToolCall> {
    vec![
        tool(ToolKind::Read, "src/telas/login.rs", ToolState::Done, "84 linhas"),
        tool(ToolKind::Edit, "src/telas/login.rs", ToolState::Done, "+18 \u{2212}4"),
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
        text: "Por quanto tempo a pessoa continua conectada?".into(),
        options: vec![
            option("30d", "30 dias, renovando a cada acesso", "Quem compra toda semana nunca precisa entrar de novo"),
            option("sessao", "Até fechar o navegador", "Mais seguro em computador compartilhado"),
            option("escolha", "A pessoa escolhe", "Uma caixa \u{201c}Continuar conectado\u{201d} no formulário"),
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
        "Tela de login" => {
            s.user("O login cai toda vez que eu reinicio o servidor. Descobre por quê e me diz o que você faria, sem mexer em nada ainda.")
                .agent("Vou olhar como a sessão é guardada.")
                .tool(Search, "Sessao::", Done, "src/sessao.rs:12\nsrc/sessao.rs:41\nsrc/telas/login.rs:23\nsrc/telas/conta.rs:9")
                .tool(Read, "src/sessao.rs", Done, "112 linhas")
                .tool(Read, "src/telas/login.rs", Done, "84 linhas")
                .tool(Read, "compose.yml", Done, "31 linhas")
                .agent(EXPLANATION)
                .user("Boa, pode ir com o Redis.")
                .say(MessageBody::Notice { text: "Worktree criada em overworld/tela-de-login. O .env foi copiado.".into() })
                .tool(Edit, "src/sessao.rs", Done, "@@ -12,9 +12,14 @@\n-    abertas: Mutex<HashMap<Id, Sessao>>,\n+    redis: redis::aio::ConnectionManager,\n+    validade: Duration,")
                .tool(Edit, "src/telas/login.rs", Done, "@@ -21,4 +21,6 @@\n-    let sessao = Sessao::nova(usuario.id);\n+    let sessao = app.sessoes.abrir(usuario.id, VALIDADE).await?;")
                .tool(Command, "git worktree add ../teste-sessao", Denied, "O Overworld cuida das worktrees. Continue em overworld/tela-de-login.")
                .tool(Command, "cargo test sessao", Failed, "error[E0433]: failed to resolve: use of undeclared crate or module `redis`\n --> src/sessao.rs:3:5")
                .tool(Edit, "Cargo.toml", Done, "@@ -14,3 +14,4 @@\n+redis = { version = \"0.32\", features = [\"tokio-comp\"] }")
                .tool(Command, "cargo test sessao", Done, "running 9 tests\ntest sessao::expira ... ok\ntest sessao::renova ... ok\n\ntest result: ok. 9 passed; 0 failed")
                .agent("A sessão já sobrevive ao reinício e os 9 testes passam. Antes de fechar a validade, preciso de uma decisão sua.")
                .say(MessageBody::Question(question()));
        }
        "Carrinho perde itens ao recarregar" => {
            s.user("Se eu recarrego a página com 3 itens no carrinho, às vezes volta com 2. Consegue reproduzir?")
                .tool(Read, "web/carrinho.ts", Done, "146 linhas")
                .tool(Command, "npm run test -- carrinho", Done, "Tests  1 failed | 11 passed (12)")
                .agent("Consegui. Duas gravações saem quase juntas, e a segunda parte de uma cópia antiga do carrinho:\n\n```ts\nconst atual = carrinho.value\nawait salvar({ ...atual, itens: [...atual.itens, item] })\n```\n\nEnquanto `salvar` espera o servidor, outro clique lê o mesmo `atual`. Vou enfileirar as gravações")
                .tool(Edit, "web/carrinho.ts", Done, "+22 \u{2212}7")
                .tool(Command, "npm run test -- carrinho", Running, "");
        }
        "Portão recusa worktree criada pelo agente" => {
            s.user("O portão precisa recusar `git worktree add` e explicar o motivo pro agente.")
                .tool(Read, "crates/agent/src/gate.rs", Done, "203 linhas")
                .tool(Edit, "crates/agent/src/gate.rs", Done, "+61 \u{2212}8")
                .tool(Command, "scripts/cargo.sh test -p overworld-agent", Done, "test result: ok. 31 passed; 0 failed")
                .agent("Pronto. O portão recusa `git worktree add` mesmo com `cd` antes ou dentro de `sh -c`, e devolve ao agente o caminho da worktree certa.\n\nO que ele **não** pega: um script do projeto que crie a worktree por dentro. Isso aparece na tela de Worktree.");
        }
        "Webhook do Pix chega duplicado" => {
            s.user("O banco manda o mesmo webhook duas vezes e a gente credita em dobro. Preciso que o segundo não faça nada.")
                .tool(Search, "webhook", Done, "src/pix/webhook.rs\nsrc/pix/credito.rs")
                .tool(Web, "Pix: idempotência em webhooks", Done, "bcb.gov.br")
                .agent("O identificador que não se repete é o `endToEndId`. Vou gravar um índice único com ele e");
        }
        "Como o Rune desenha texto?" => {
            s.user("Como o Rune desenha texto? Me explica por cima.")
                .agent("Em três passos:\n\n1. **Forma:** escolhe a fonte e transforma as letras em glifos\n2. **Linhas:** quebra o parágrafo na largura disponível\n3. **Pintura:** a GPU cobre cada glifo a partir do contorno, sem guardar imagem de letra\n\nOs dois primeiros ficam em cache. Por isso, mudar a largura da janela só refaz a quebra.");
        }
        _ => {
            s.user(title).tool(Read, "README.md", Done, "58 linhas").agent(REPLY);
        }
    }
    s.messages
}
