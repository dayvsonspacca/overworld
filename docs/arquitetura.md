# Arquitetura do código

Como a base está organizada por dentro. O que o produto faz está na [spec da base](specs/2026-12-30-base.md); as regras de trabalho, no `AGENTS.md`.

```
app ──Command──▶ engine ──▶ agent ──ACP──▶ claude-agent-acp ──▶ claude
    ◀──Event───         ──▶ git                                   │
                        ──▶ store                                 │
                        ◀───────────── portão ◀── overworld hook ◀┘
```

## Decisões

| Decisão | Motivo |
|---|---|
| `git` e `store` são síncronos; só `agent` e `engine` usam tokio | Mais simples de testar. O `engine` os chama fora das threads assíncronas |
| Um adaptador para todas as threads, com uma sessão por thread | O adaptador é pesado, e a memória é pouca |
| Sessão aberta só quando há mensagem para enviar | Abrir a IDE com 50 threads não inicia 50 processos |
| O portão é uma função pura, `decide`, e o resto é transporte | Dá para testar as regras sem agente |
| O hook e as ferramentas da IDE são o próprio executável, com outro argumento | Nada a instalar, e o caminho já é conhecido |
| Se a IDE não confirma o hook em 3 s, ele recusa a ação | Travou, bloqueia (RF-24). Depois da confirmação, espera a decisão |
| O merge é calculado com `git merge-tree`, sem tocar em nenhuma pasta | Com conflito, não há nada a desfazer |
| A worktree sai do commit atual da pasta principal | É o código que o agente acabou de ler |
| Processos do agente levam uma marca no ambiente | O Claude Code põe comandos em outros grupos de processos. Com a marca, "Sair" acha todos no Linux. No Windows, o Job Object resolve |

## `git`

```rust
Repo::open(path) -> Result<Repo>                 // a partir de qualquer pasta do repositório
repo.root() / remote_url() / default_branch()
normalize_remote(url) -> String                  // ssh e https dão a mesma identidade

repo.create_worktree(path, branch, from) -> Result<Worktree>        // copia os .env
repo.worktree_from_remote(path, branch) -> Result<Worktree>
repo.worktrees() -> Result<Vec<Worktree>>        // sem a pasta principal
repo.status(&Worktree) -> Result<WorktreeStatus> // sem commit, não enviados, integrada, última atividade
repo.remove_worktree(path, discard) -> Result<()>
dir_size(path) -> u64

diff(dir, base) -> Result<Vec<FileDiff>>         // inclui o que não foi commitado
list_files(dir) -> Result<Vec<FileEntry>>
read_file(dir, relative) -> Result<String>       // nunca sai da pasta

commit_all(dir, message) -> Result<bool>         // nunca inclui .env
repo.squash_merge(branch, message) -> Result<MergeOutcome>
push(dir, branch) -> Result<PushOutcome>         // nunca força
pull(dir, branch) -> Result<PullOutcome>
repo.push_default_branch() -> Result<PushOutcome>
repo.remote_branches() -> Result<Vec<String>>
open_pull_request(dir, branch, title, body) -> Result<PullRequest>  // gh, ou o endereço para abrir
```

## `store`

SQLite em `<dados>/overworld.db`. Toda linha tem `changed_at`. O caminho do projeto é por PC, e a thread registra o PC dono.

```rust
Store::open(path) -> Result<Store>
store.machine() -> Uuid
store.projects() / save_project(&Project)
store.threads() / save_thread(&Thread)
store.session(ThreadId) / set_session(ThreadId, Option<&str>)
store.messages(ThreadId) / save_message(ThreadId, &Message)
```

## `agent`

```rust
// adapter.rs: baixa, confere e localiza os executáveis
ensure(data_dir, on_progress: impl Fn(u8)) -> Result<Adapter>       // síncrono

// client.rs e session.rs
Agent::start(&Adapter) -> Result<Agent>
agent.open(SessionOptions) / agent.resume(id, SessionOptions) -> Result<Opened>
Opened { session: Session, updates: UnboundedReceiver<Update> }
session.prompt(Prompt) -> Result<(), PromptError>                   // termina com o turno
session.cancel() / set_model(id) / answer(QuestionId, String) / close()

enum Update { Text(String), Tool(ToolCall), Question(Question), Models { current, available }, Usage(Usage) }
enum PromptError { SignedOut, Failed(String) }

// auth.rs
signed_in(&Adapter) -> Result<bool>
sign_in(&Adapter) -> Result<()>                                     // `claude auth login`

// process.rs
kill_all()                                                          // tudo o que a IDE iniciou

// gate/
decide(&Value, &Scope) -> Decision
enum Decision { Allow, Deny(String), Ask(String), NeedsWorktree }
Gate::start() -> Result<Gate>
gate.register(handler) -> Ticket                                    // porta e token de uma thread
hook_settings(exe, &Ticket) -> Value
run_hook(args) -> ExitCode
```

`NeedsWorktree` é a primeira alteração de uma thread sem worktree. O `engine` cria a worktree, recusa a ação, encerra o turno, retoma a sessão na pasta nova e pede para continuar.

## `engine`

Um `Command` vira trabalho em segundo plano, e a resposta volta como `Event`. Cada thread com atividade tem uma tarefa própria, que processa uma coisa por vez, com exceção de interromper e responder perguntas.
