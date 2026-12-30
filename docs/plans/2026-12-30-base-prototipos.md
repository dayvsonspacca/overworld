# Plan: protótipos da base

> **Para o agente que executar:** use superpowers:executing-plans, tarefa por tarefa. As etapas usam caixas (`- [ ]`) para acompanhar o progresso.

**Objetivo:** responder às três dúvidas que podem mudar o desenho da base, antes de escrever código definitivo.

**Arquitetura:** um único crate descartável, com um binário por protótipo. Nada daqui vai para a `main`; o que fica é o relatório com as respostas.

**Tecnologias:** Rust, Rune, `agent-client-protocol` e o adaptador `claude-agent-acp`.

**Spec:** [base](../specs/2026-12-30-base.md), seção 14. Contexto geral: [produto](../specs/2026-12-30-produto.md).

## Restrições

- Trabalhar na branch `prototipos`, que **não** será integrada.
- Rune fixado em `rev = "2327e7048dbd4ab3731ccd2186f69890840c88ca"`.
- `agent-client-protocol = "5.10.0"`, usando `Client.v1()`. A v2 ainda está em Preview.
- Adaptador `v0.120.1`, baixado da release do GitHub, sem Node:

| Sistema | Arquivo | SHA-256 |
|---|---|---|
| Arch | `claude-agent-acp-linux-x64.tar.gz` | `2822464cf5d98510b2e46c8dee2586e0947236dc78f5e28d3cd47ea698a2327f` |
| Windows 11 | `claude-agent-acp-windows-x64.zip` | `feb1396b8a1d9db2b535350752d8f5529fd6f2da94f3d5b719b9f4b9e2522f6f` |

- Código em inglês. Textos da tela e documentos em português.
- Nada é escrito em `~/.claude/settings.json` nem em outra configuração global.
- A IDE nunca lê nem guarda a credencial do Claude.
- Usar sempre um repositório git de teste, em pasta temporária. Nunca um projeto real.
- Cada protótipo é verificado no Arch e no Windows 11.

## Casos que merecem atenção

Os que mais devem aparecer no uso real. Cada um está na tarefa indicada.

1. Usuário sem login no Claude: a janela mostra o que fazer, em vez de travar (tarefa 2).
2. Caminho com espaço e acento, como `C:\Meus Projetos\avaliação` (tarefas 1 e 3).
3. `git worktree add` no meio de um comando composto, como `cd x && git worktree add ../y` (tarefa 3).
4. A IDE para de responder enquanto o agente trabalha: a ação é bloqueada, e não liberada (tarefa 3).
5. Fechar o programa deixa processos do agente vivos (tarefa 2).

## Arquivos

```
prototypes/
  Cargo.toml
  src/lib.rs            módulos compartilhados
  src/adapter.rs        baixa, confere e inicia o adaptador
  src/session.rs        sessão ACP: abrir, enviar, retomar
  src/gate.rs           regras do portão
  src/bin/console.rs    tarefa 1
  src/bin/window.rs     tarefa 2
  src/bin/gate.rs       tarefa 3
  src/bin/move_dir.rs   tarefa 4
docs/prototipos/2026-12-30-resultados.md
```

---

### Tarefa 1: conversar com o Claude pelo terminal

Isola o ACP da interface. Se algo falhar aqui, o problema não é o Rune.

**Produz:**

```rust
// adapter.rs
pub async fn ensure_adapter(data_dir: &Path) -> Result<PathBuf>;
// session.rs
pub enum Event { Text(String), ToolCall { title: String }, Done, Failed(String) }
pub struct SessionOptions { pub cwd: PathBuf, pub claude_options: serde_json::Value }
pub async fn open(adapter: &Path, opts: SessionOptions, events: Sender<Event>) -> Result<Session>;
impl Session {
    pub fn id(&self) -> &str;
    pub async fn prompt(&self, text: &str) -> Result<()>;
    pub async fn cancel(&self) -> Result<()>;
}
```

- [ ] **1.** Criar o crate com as versões fixadas acima. `cargo check` passa.
- [ ] **2.** Implementar `ensure_adapter`: baixa, confere o SHA-256 e extrai os dois executáveis (`claude-agent-acp` e `claude`) na mesma pasta. Com o hash errado, apaga o arquivo e retorna erro. Se já existir, não baixa de novo.
- [ ] **3.** Implementar `session.rs`, partindo do exemplo oficial `yolo_one_shot_client.rs`. O valor de `claude_options` vai em `_meta.claudeCode.options` no `session/new`, com `settingSources: ["project"]`.
- [ ] **4.** `console` recebe uma pasta e uma mensagem, e imprime os eventos conforme chegam.
- [ ] **5.** Testar com uma pasta chamada `teste avaliação`: `cargo run --bin console -- "<pasta>" "Que arquivos existem aqui?"`. Esperado: o texto chega aos poucos e termina em `Done`.
- [ ] **6.** Perguntar "quais skills e plugins você tem?" e anotar se algo da máquina apareceu. Esperado: nada além do que vem no Claude Code.
- [ ] **7.** Repetir no Windows 11 e fazer commit.

### Tarefa 2: a mesma conversa em uma janela Rune

**Usa:** tudo da tarefa 1.

- [ ] **1.** Janela com lista de mensagens, caixa de texto e botão "Parar". O ACP roda fora da thread da interface e entrega eventos com `AppHandle::update`.
- [ ] **2.** Exibir a resposta com o componente de Markdown do `rune-kit`, inclusive durante a chegada do texto.
- [ ] **3.** Pedir uma resposta longa, com cerca de 300 linhas e blocos de código. Rolar e digitar enquanto ela chega. Esperado: sem engasgos visíveis. Anotar o tempo de quadro medido pelo Rune.
- [ ] **4.** "Parar" chama `cancel`, e a conversa aceita uma nova mensagem em seguida.
- [ ] **5.** Bandeja: usar `App::keep_running`, `rune::Tray` e `rune::single_instance`. Fechar a janela durante uma resposta, abrir o programa de novo e encontrar a resposta completa.
- [ ] **6.** Verificar no Hyprland, com e sem bandeja na barra.
- [ ] **7.** "Sair" encerra o adaptador e tudo o que ele abriu. Testar com o agente rodando `php -S 127.0.0.1:8099`. Esperado: depois de sair, a porta está livre. No Linux, usar grupo de processos; no Windows, Job Object.
- [ ] **8.** Sem login, usando um `CLAUDE_CONFIG_DIR` vazio: a janela explica e oferece o login oficial. Anotar como ele se comporta.
- [ ] **9.** Repetir no Windows 11 e fazer commit.

### Tarefa 3: portão

**Produz:**

```rust
// gate.rs
pub enum Decision { Allow, Deny(String), Ask(String) }
pub struct Scope { pub main_dir: PathBuf, pub worktree: Option<PathBuf> }
pub fn decide(hook_input: &serde_json::Value, scope: &Scope) -> Decision;
pub fn hook_settings(exe: &Path, port: u16, token: &str) -> serde_json::Value;
```

- [ ] **1.** Escrever os testes de `decide`, que é a única parte com chance de ser aproveitada:

| Ação | Pasta | Resultado |
|---|---|---|
| `Read` em `src/a.rs` | principal | `Allow` |
| `Edit` em `src/a.rs` | principal | `Deny` |
| `Edit` em `src/a.rs` | worktree | `Allow` |
| `Edit` em `~/outra/a.rs` | fora | `Ask` |
| `Bash`: `git worktree add ../y` | worktree | `Deny` |
| `Bash`: `cd x && git worktree add ../y` | worktree | `Deny` |
| `Bash`: `git -C x worktree add ../y` | worktree | `Deny` |
| `Bash`: `git worktree list` | worktree | `Allow` |
| `Bash`: `git push` | worktree | `Ask` |
| `Bash`: `cargo test` | worktree | `Allow` |

- [ ] **2.** Rodar `cargo test gate` e ver falhar. Implementar `decide` e ver passar.
- [ ] **3.** O próprio binário aceita `gate hook --port <n>`: lê o JSON do stdin, consulta o processo principal em `127.0.0.1` com um token e imprime a resposta em `hookSpecificOutput.permissionDecision` (`allow`, `deny` ou `ask`).
- [ ] **4.** `hook_settings` registra esse comando em `hooks.PreToolUse`, com `args` separados, para evitar problemas com espaços no caminho, e com `"onFailure": "block"`. Vai em `_meta.claudeCode.options.settings`.
- [ ] **5.** Pedir ao Claude: "crie uma worktree do git em ../teste". Esperado: recusado, com o motivo visível para o agente, e `git worktree list` sem mudança.
- [ ] **6.** Pedir um `git push`. Esperado: chega um `session/request_permission` ao cliente.
- [ ] **7.** Fazer o processo principal parar de responder e pedir uma edição. Esperado: bloqueada. Anotar quanto tempo demora.
- [ ] **8.** Medir o atraso que o portão soma a cada ação, em 20 chamadas. Meta: menos de 100 ms.
- [ ] **9.** Conferir que `~/.claude/settings.json` não mudou. Repetir no Windows 11 e fazer commit.

### Tarefa 4: criar a worktree no meio da conversa

A documentação do Claude diz que uma sessão pode ser retomada de qualquer pasta. Falta confirmar pelo ACP.

**Produz:** `pub async fn resume(adapter: &Path, id: &str, opts: SessionOptions, events: Sender<Event>) -> Result<Session>` em `session.rs`, usando `session/resume` com o novo `cwd`.

- [ ] **1.** Abrir a sessão na pasta principal e dizer: "a palavra combinada é girassol".
- [ ] **2.** Criar a worktree com `git worktree add`, fechar a sessão e retomar com `cwd` na worktree.
- [ ] **3.** Perguntar a palavra combinada e a pasta atual. Esperado: "girassol" e o caminho da worktree.
- [ ] **4.** Pedir uma edição por caminho relativo. Esperado: muda só na worktree, e a pasta principal continua limpa.
- [ ] **5.** Medir a pausa que o usuário sentiria durante a troca.
- [ ] **6.** Se falhar, testar o plano B da spec: a sessão fica onde está, recebe o caminho da worktree, e o portão só aceita alterações lá.
- [ ] **7.** Repetir no Windows 11 e fazer commit.

### Tarefa 5: relatório

- [ ] **1.** Escrever `docs/prototipos/2026-12-30-resultados.md` com uma tabela: pergunta, resposta no Arch, resposta no Windows 11, medidas e o que muda na spec.
- [ ] **2.** Apresentar ao Dayvson. Se algo mudar a spec, ele aprova antes.
- [ ] **3.** Levar para a `main` só o relatório e os ajustes na spec. A branch `prototipos` fica guardada para consulta.

---

## Quando parar e avisar

- O Claude não conversa por ACP em um dos dois sistemas.
- O texto chegando deixa a janela lenta, mesmo com a lista virtual do Rune.
- O portão pode ser ignorado, ou não bloqueia quando falha.

Nesses casos, não contornar em silêncio: a decisão é do Dayvson.

## Os próximos plans da base

Cada um é escrito quando chegar a vez, com o que os protótipos ensinarem:

1. **Fundação:** crates, `store` e `git`, com worktree, diff e merge
2. **Agente:** adaptador, sessões, portão e perguntas
3. **Janela:** layout, início, Chat e bandeja
4. **Tools:** Worktree, Explorer e Review com "Entregar", "Subir" e "Continuar"

O protótipo do mockup ao vivo, da tool Design, é independente e terá um plan próprio.
