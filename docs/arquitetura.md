# Arquitetura do código

Como a base está organizada por dentro. O que o produto faz está na [spec da base](specs/2026-12-30-base.md); as regras de trabalho, no `AGENTS.md`.

```
app ──Command──▶ engine ──▶ agent ──ACP──▶ claude-agent-acp ──▶ claude
    ◀──Event───         ──▶ git                                   │
                        ──▶ store                                 │
                        ──▶ update ──▶ releases no GitHub        │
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

Um arquivo por assunto: `repo`, `worktree`, `cleanup`, `diff`, `files`, `deliver`, `remote`, `pull_request`, `note` (resumo no commit do "Push"), `catch_up` (segue com a branch depois da entrega) e `base` (de onde sai o diff).

- `push` nunca força, e recusa commits que levem um `.env`.
- Depois do merge direto, a branch recebe o commit da `main`. Sem isso, a segunda entrega nas mesmas linhas daria conflito com a primeira.

## `store`

SQLite em `<dados>/overworld.db`. Toda linha tem `changed_at`. O caminho do projeto é por PC, e a thread registra o PC dono. As tabelas estão descritas em `crates/store/src/migrations`.

## `agent`

| Arquivo | Papel |
|---|---|
| `adapter` | Baixa, confere e localiza os executáveis |
| `client` | Conexão ACP com o adaptador, uma para todas as threads |
| `session` | Abrir, retomar, enviar, interromper, responder |
| `updates`, `tools`, `form`, `questions` | Traduzem o ACP para os tipos do `core` |
| `gate/` | Regras (`decide`), servidor local e o processo do hook |
| `mcp` | Ferramenta `open_files`, para o agente abrir arquivos no Explorer |
| `process` | Inicia processos marcados e encerra todos |
| `auth` | Login oficial, sem ver a credencial |

`NeedsWorktree` é a primeira alteração de uma thread sem worktree.

## `update`

Qual versão roda, se saiu outra mais nova e a troca do executável.

- A versão vem de `OVERWORLD_VERSION` na compilação. Sem ela, o build é de desenvolvimento e nunca se atualiza: uma release apagaria o build do próprio desenvolvedor.
- Pergunta à API pública de releases do GitHub, sem login. Só existe arquivo para Linux x86-64.
- O novo executável é escrito ao lado do antigo, conferido pelo SHA-256 e renomeado por cima. O processo que roda continua com o antigo até reiniciar.

## Versões

- Cada PR roda os testes no CI (`.github/workflows/ci.yml`).
- Cada merge na `main` vira a release `v0.0.N`, com N um a mais que a última tag (`.github/workflows/release.yml`). As notas listam os PRs.
- O `engine` procura uma release ao abrir e a cada hora. A barra lateral mostra "Update"; depois de instalar, "Restart", que fecha pelo caminho normal do "Quit" e abre a versão nova.
- Instalar pela primeira vez: `scripts/install.sh`, que põe o executável em `~/.local/bin/overworld-ide` (não `overworld`, nome que outro programa já usa) e cria a entrada no menu de aplicativos.

## `engine`

Um `Command` vira trabalho em segundo plano, e a resposta volta como `Event`.

| Arquivo | Papel |
|---|---|
| `commands` | Recebe os comandos, em ordem, e encaminha |
| `core` | O que todos compartilham: dados, portão, conexão, threads |
| `slot` | Uma thread em memória, e quem está trabalhando nela |
| `turn` | Um turno, do envio ao fim, incluindo a mudança para a worktree |
| `connection` | Abre, reaproveita e fecha a sessão da thread |
| `gatekeeper` | Responde ao portão e cria a worktree |
| `transcript` | Transforma o que o agente diz em mensagens salvas e mostradas |
| `connector` | Instalação, login e o adaptador em execução |
| `settings` | As configurações e os modelos conhecidos, cada um em um arquivo da pasta de dados |
| `updates` | Procura a versão nova de hora em hora e a instala quando o usuário pede |
| `projects`, `explorer`, `worktrees`, `delivery`, `note` | Um comando ou tela cada |

### A primeira alteração de uma thread

1. O hook pergunta ao portão, e `decide` devolve `NeedsWorktree`.
2. O `gatekeeper` cria a worktree e recusa a ação, dizendo ao agente que a conversa vai mudar de pasta.
3. O `turn` encerra o turno, fecha a sessão e a retoma na worktree.
4. Uma mensagem que o usuário não vê pede ao agente para continuar. No lugar da ação recusada, o chat mostra "Worktree created".

### Regras que valem para tudo

- Só um trabalho por thread de cada vez: um turno ou uma entrega. Mensagens novas esperam na fila.
- Remover um projeto só o tira das listas, com suas threads. Nada é apagado, e o que ainda chegar das threads é salvo sem avisar a interface.
- Ficam abertas no máximo 6 sessões. A parada há mais tempo é fechada, e retomada quando for usada.
- Falha de entrega, envio, diff ou lista de worktrees vem no próprio evento. O resto vem em `Error`, com o comando que falhou.
- `Quit` bloqueia até os processos terminarem. Uma thread que estava trabalhando volta como falha, com "Try again".

Para testar com o Claude de verdade, sem janela: `scripts/prove-engine.sh`.
