# Plan: Agents & Skills

**Objetivo:** escrever os próprios agentes e skills e usá-los nas threads.

**Spec:** [Agents & Skills](../specs/2026-12-30-agents-skills.md). Os códigos `AS-nn` são dela.

São três entregas. Cada uma compila, passa nos testes e pode ser usada sem a seguinte.

| Entrega | O que você passa a ter |
|---|---|
| **A. Skills** | Criar, importar e versionar skills, e usá-las na conversa |
| **B. Agentes** | Criar, importar e versionar agentes, ainda sem uso |
| **C. Delegar** | Arrastar um agente para a thread e receber o resultado |

## O que os testes mostraram

Testado em 2026-12-30 no Arch, com o adaptador `v0.120.1` e conversas reais curtas. No Windows 11, ainda não.

| Dúvida da spec | Resposta |
|---|---|
| Entregar skills só a uma sessão | Funciona: `options.plugins: [{ "type": "local", "path": … }]`. O agente leu a skill e um arquivo de apoio. O plano B não é necessário |
| Dar instruções próprias sem perder as do projeto | Funciona: `_meta.systemPrompt.append`. O `CLAUDE.md` continuou valendo |
| Worktree criada pelo agente arrastado | Pela leitura do código, `Slot::connect` já reabre a sessão quando a pasta muda. Falta avisar o agente principal, e um teste (tarefa C3) |

Quatro cuidados que apareceram:

1. **As skills embutidas no agente conectado aparecem junto.** `disableBundledSkills: true` tira quase todas, e `skillOverrides: { "plugin-authoring": "off" }` tira a que sobra.
2. **Uma conversa retomada guarda a lista e as instruções antigas.** `systemPrompt.snapshot: false` resolve.
3. **Uma skill pode trazer mais do que texto.** Campos como `allowed-tools` e `hooks` dão poderes, e o corpo pode ter comandos que rodam ao carregar. Só nome, descrição e corpo chegam à sessão, e `disableSkillShellExecution: true` desliga os comandos. Testado: o comando não roda.
4. **O portão responde "aceita" tanto para `cargo test` quanto para editar na worktree.** O nível precisa entrar em `Ground`, onde os dois ainda são distintos, e não depois de `decide`.

## Decisões

- **Nome no código:** `Specialist`, porque `Agent` já é a conexão com o agente. Na interface é sempre "agent".
- **Versões imutáveis.** Salvar cria uma linha e, nas skills, uma pasta `skills/<id>/<versão>/`. Voltar copia a antiga como nova. Nada é sobrescrito.
- **Pasta da sessão.** A IDE monta `sessions/<thread>/skill/skills/<nome>/` com cópias das skills permitidas. Na conversa principal, a cada abertura. No agente arrastado, só na primeira, o que mantém a versão com que começou (AS-20).
- **A worktree é da thread mãe.** `Slot::worktree()` da filha responde a da mãe. Só um registro existe, e Review, entrega e limpeza não mudam.
- **O revezamento usa a trava que já existe.** Um turno Edit da filha segura `work` da mãe, sempre depois da própria. "Entregar" já espera por ela.

## Regras para executar

- As do `AGENTS.md`: `scripts/cargo.sh`, um crate por vez, `check` enquanto escreve, commits por caminho.
- O que é particular do agente conectado fica em `providers/claude/`. O resto fala em skills e instruções.
- Cada tarefa termina com os testes do crate passando, os dos crates que dependem dele e um commit.
- Marque as caixas aqui e atualize `docs/estado.md` ao fim de cada entrega.

---

## Entrega A: skills

### A1. Tipos e contrato (`core`)

Arquivos: `src/skill.rs` (novo), `src/engine.rs`, `src/lib.rs`.

```rust
pub struct Skill { pub id: SkillId, pub version: u32, pub name: String, pub description: String,
                   pub body: String, pub files: Vec<String>, pub changed_at: Timestamp }
pub struct SkillDraft { pub id: Option<SkillId>, pub name: String, pub description: String,
                        pub body: String, pub add: Vec<PathBuf>, pub remove: Vec<String> }
pub struct Version { pub number: u32, pub at: Timestamp }
```

- Comandos: `SaveSkill`, `DeleteSkill`, `ImportSkill { path }`, `ListVersions`, `ReadVersion`, `RestoreVersion`.
- Eventos: `Skills(Vec<Skill>)`, `Versions`, `VersionContent`.

- [x] Validação do nome (1 a 64, minúsculas, números e hífens, sem hífen nas pontas nem dobrado, e sem nomes reservados do Windows, como `con`) e da descrição (1 a 1024), com testes
- [x] `check` em `core` e em `app` e `engine`, que tratam os eventos novos

### A2. Guardar (`store` e `engine`)

Arquivos: `store/src/migrations/4.sql`, `store/src/skills.rs`, `engine/src/skills.rs`, `engine/src/skills/files.rs`.

- [x] Tabelas `skills` e `skill_versions`, com UUID, data e `deleted`. Nome único entre as não apagadas
- [x] Salvar grava a pasta da versão inteira antes da linha no banco. Se falhar no meio, a versão anterior continua valendo
- [x] Ler e escrever o cabeçalho do `SKILL.md` com uma biblioteca de YAML mantida, porque skills reais usam aspas e texto em várias linhas
- [x] Importar: copia a pasta, ignora campos extras e links que saem dela, e recusa nome repetido com um erro claro
- [x] Testes: salvar, voltar, apagar, nome repetido, importar com acento e espaço no caminho, link para fora da pasta

### A3. Entregar à sessão (`agent` e `engine`)

Arquivos: `agent/src/adapter.rs`, `agent/src/session.rs`, `agent/src/providers/claude/mod.rs`, `engine/src/skills/session.rs`, `engine/src/connection.rs`.

```rust
/// What the IDE gives to a session besides the project's own.
pub struct Briefing { pub instructions: Option<String>, pub skills: Option<PathBuf> }
fn opening(&self, guard: Option<&Guard>, briefing: &Briefing) -> Meta;
```

- [x] `SessionOptions` recebe o `Briefing`, em `open` e em `resume`
- [x] `opening` envia `plugins`, `systemPrompt` com `snapshot: false` e as três opções dos cuidados 1 e 3
- [x] Montar a pasta da sessão com `SKILL.md` só de nome, descrição e corpo
- [x] Teste: `opening` com e sem skills, e a pasta montada sem `allowed-tools` nem `hooks`
- [x] Teste real com o exemplo `gated`: a skill é usada, um script dela passa pelo portão, um comando embutido no corpo **não** roda, e uma skill criada depois aparece na conversa retomada

### A4. Página e uso no chat (`app`)

Arquivos: `screens/library.rs` e `screens/library/{list,skill,history,remove,samples}.rs`, `screens/chat/skills.rs`, `state.rs`, `screens/shell/sidebar.rs`, `scenes.rs`, `demo/`.

- [x] `Route::Library`, aberta pela sidebar como "Skills". Passa a "Agents & Skills" na entrega B (AS-01)
- [x] Lista, estado vazio, editor, arquivos, salvar e confirmação ao trocar de skill com mudanças. Sair da página guarda o rascunho, e por isso não pergunta (AS-02, 03, 06)
- [x] History e apagar (AS-04, 05). Importar (AS-07)
- [x] `/` na caixa de texto lista as skills, reaproveitando a lista do `@` (AS-10). O `Adapter` traduz o nome para o comando do agente
- [x] O chat mostra o nome da skill usada (AS-11)
- [x] Cenas `library-empty`, `library-skill` e `chat-skills`, com imagem conferida nos temas claro e escuro

**Pronto quando:** você cria uma skill, e uma thread nova a usa sem você pedir. Provado em 2026-12-30 no Arch, sem janela, com o agente de verdade e uma skill importada.

O que mudou ao fazer:

- O portão trata um script da skill como qualquer comando da thread: roda sem perguntar na worktree. Alterar a cópia da skill continua perguntando.
- Uma sessão aberta fica com as skills que tinha. Chamar uma com `/` a reabre, se alguma mudou.

---

## Entrega B: agentes

### B1. Tipos e armazenamento (`core`, `store`, `engine`)

Arquivos: `core/src/specialist.rs`, `store/src/migrations/5.sql`, `store/src/specialists.rs`, `engine/src/specialists.rs`.

```rust
pub enum Access { Read, ReadAndRun, Edit }
pub struct Specialist { pub id: SpecialistId, pub version: u32, pub name: String,
                        pub description: String, pub model: Option<String>, pub access: Access,
                        pub skills: Vec<SkillId>, pub instructions: String, pub changed_at: Timestamp }
```

- [ ] Salvar, apagar, versões e voltar, como nas skills
- [ ] Apagar uma skill a tira dos agentes, criando uma versão de cada um (AS-05)
- [ ] Importar um Markdown: nome, descrição, modelo conhecido e texto. Começa em Read e devolve a lista do que não foi aproveitado (AS-08)

### B2. Tela (`app`)

Arquivos: `screens/library/{agent,access}.rs`.

- [ ] Editor com modelo, os três níveis e as skills marcadas
- [ ] Aviso dos campos ignorados na importação e agentes que usam a skill ao apagar
- [ ] Cenas `library-agent` e `library-import`, conferidas

**Pronto quando:** você cria um agente, muda, volta uma versão e nada se perde ao reabrir o app.

---

## Entrega C: delegar

### C1. Níveis no portão (`agent`)

Arquivos: `gate/mod.rs`, `gate/ground.rs`, `gate/decide.rs`, `gate/tests/access.rs`.

`Scope` ganha `access: Access`. A conversa principal usa `Edit`, e nada muda para ela.

| Caso | Read | Read and run |
|---|---|---|
| `Run` | Recusa | Segue para as regras |
| `Ground::change` na worktree ou na pasta principal | Recusa | Recusa |
| `Ground::run` na pasta principal, sem worktree | Não chega | Aceita, sem criar worktree |
| Rascunhos e pasta temporária | Recusa | Aceita |
| Qualquer `Ask` | Recusa | Recusa |

O terceiro caso é o limite aceito na seção 7 da spec: os testes de uma thread sem worktree rodam na pasta principal.

- [ ] A recusa diz o nível e manda relatar o que faltou (AS-25)
- [ ] Os mesmos comandos contra os três níveis, com as regras do Linux e do Windows: `cargo test`, `git diff`, `git commit`, `sed -i`, `echo x > a`, `rm`, `git push`, e comandos compostos
- [ ] Todos os testes atuais do portão passam sem mudança de resultado

### C2. A thread filha (`core`, `store`, `engine`)

Arquivos: `core/src/model.rs`, `store/src/migrations/6.sql`, `engine/src/delegation.rs`, `engine/src/slot.rs`, `engine/src/connection.rs`, `engine/src/gatekeeper.rs`.

- [ ] Comando `Delegate { thread, specialist, task }` e mensagem `MessageBody::Delegation { thread, name }`, que é o cartão
- [ ] `Thread` guarda qual versão do agente usa. A sessão abre com instruções, modelo, skills e nível dela
- [ ] A primeira mensagem leva a tarefa e o resumo de `note`, separado do formato de commit (AS-17)
- [ ] A filha não aparece em listas, no limite das 5 nem em "esperando" duas vezes (AS-16)
- [ ] Remover o projeto e sair do app incluem as filhas
- [ ] Testes com o agente falso: delegar, perguntar, falhar, parar, falar direto e reabrir o app no meio

### C3. Worktree, vez e resultado (`engine`)

Arquivos: `engine/src/turn.rs`, `engine/src/slot.rs`, `engine/src/delivery.rs`, `engine/src/gatekeeper.rs`.

- [ ] `worktree()` da filha é a da mãe, e criar uma grava na mãe
- [ ] A mãe é avisada da mudança de pasta na próxima mensagem dela, com o texto que já existe
- [ ] Turno Edit espera a vez, mostra que espera e pode ser parado enquanto isso (AS-21, 23). Read e Read and run não esperam
- [ ] "Entregar", "Subir" e limpar a worktree contam as filhas Edit em andamento (AS-24)
- [ ] O resultado vai junto da próxima mensagem do usuário, uma vez só, mesmo se o app reabrir (AS-18)
- [ ] Testes: a filha cria a worktree e a mãe continua nela; duas filhas Edit; mãe trabalhando quando a filha chega; dois resultados na mesma mensagem

### C4. Fila e cartão (`app`)

Arquivos: `screens/chat/agents.rs`, `screens/chat/delegation.rs`, `screens/shell/header.rs`.

- [ ] Fila acima da caixa de texto, com arrastar (`drag_payload` e `accepts_payload`), clique e teclado (AS-14)
- [ ] O agente escolhido aparece na caixa de texto, e dá para desistir antes de enviar
- [ ] Cartão: esperando a vez, trabalhando (com a última ação), esperando você, terminou (com o resultado), parado e erro (AS-15, 19)
- [ ] Clicar abre a conversa da filha, com um caminho de volta para a mãe
- [ ] Uma cena por estado do cartão, conferidas

**Pronto quando:** o critério da spec passa. Você escreve um agente de setup e uma skill, arrasta o agente e entrega o que ele fez.

---

## Verificação final

- [ ] Testes de todos os crates, um por vez
- [ ] O critério da spec com o agente de verdade, em um repositório de teste
- [ ] O mesmo no Windows 11. A base também nunca foi testada lá, então conte com ajustes que não são desta etapa
- [ ] `docs/estado.md` e `docs/arquitetura.md` atualizados

## Riscos

1. **Pergunta parada segura a thread.** Um agente Edit que espera sua resposta mantém a vez, e a conversa principal fica na fila. O cartão precisa deixar isso evidente.
2. **Limite de 6 sessões.** Cada agente arrastado conta como uma. Sessões paradas já fecham e voltam sozinhas.
3. **Opções do adaptador.** `snapshot`, `plugins` e `skillOverrides` dependem da versão fixada. O teste real da A3 deve rodar de novo a cada atualização dele.
