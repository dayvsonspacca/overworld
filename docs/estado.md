# Estado do projeto

Atualizado em 30/12/2026. Leia antes de começar, e atualize ao terminar algo que mude esta lista.

## Pronto

- **Base (etapa 1):** projetos, threads, chat, Explorer, worktrees automáticas, Review, entrega por merge ou PR, continuar de uma branch do remoto, bandeja e notificações.
- **Configurações:** conexões, aparência, modelo padrão e remoção de projetos.
- **Provedores separados:** o que é particular de um agente fica em `crates/agent/src/providers/`. Só existe o do Claude. Um agente que não consegue esperar o bloqueio antes de agir é recusado.
- **Fim de uma thread:** a thread guarda o PR que abriu e consulta o estado dele pelo `gh` ao ser aberta e a cada 5 minutos. Mostra "#N Open/Merged/Closed" no cabeçalho e, depois do merge, oferece "Close thread". Fechar remove a worktree e a branch local e arquiva a thread: ela sai da Home, fica em "Show N closed" na sidebar e volta ao receber uma mensagem ou com "Reopen". Se fechar perderia trabalho, a IDE pergunta antes. "Delete thread…", no menu do cabeçalho, apaga a conversa e a worktree após confirmação.
- **Versões:** cada PR roda os testes no CI, e cada merge na `main` publica a release `v0.0.N` para Linux x86-64. O app procura uma release nova ao abrir e a cada hora, mostra "Update" no topo da barra lateral e, depois de instalar, "Restart". Build feito a partir do código não se atualiza.
- **O Overworld trabalha nele mesmo:** numa cópia, criou a worktree, mudou o código, compilou, rodou os testes do `core` e do `engine` e entregou na `main`.

## Para usar a versão nova

Instale uma vez com `scripts/install.sh`, que baixa a última release para `~/.local/bin/overworld-ide`. Depois, cada PR mergeado vira uma versão que o próprio app oferece em "Update".

Para testar um build local antes do merge: feche o app com Quit, rode `scripts/cargo.sh build -p overworld` e abra `target/debug/overworld`. Não faça esse build com o app aberto.

## Falta na base

- Nunca foi compilada nem testada no Windows 11. Não há release para Windows nem para macOS.
- A atualização nunca rodou contra uma release de verdade: falta o primeiro merge com o fluxo novo.
- Na barra lateral recolhida, "Update" não aparece.
- Não verificados com uso real: bandeja, `gh pr create` e push para um remoto de verdade.
- Não dá para trocar de conta já conectado.
- O ciclo proposta → PR → fechar nunca rodou contra o GitHub de verdade. Um PR criado pela página do site, quando o `gh` não está logado, não fica guardado na thread.
- Só 6 sessões ficam abertas ao mesmo tempo. As outras voltam ao receber mensagem.
- Uma tarefa que o agente deixou em segundo plano não aparece: a thread fica como terminada, e fechar o app interrompe a tarefa sem avisar. O resultado chega sozinho quando ela acaba.
- Ao negar uma permissão, o cartão mostra um texto em inglês do agente em vez de "Denied by you".
- O aviso de arquivo binário ou grande na Review é reconhecido pelo texto. Deveria ser um tipo (`omitted()` em `crates/app/src/screens/review/changes.rs`).
- O portão lê a linha de comando, e não o que scripts, `npm run` ou `make` fazem por dentro.
- Um `.env` que não está no `.gitignore` pode ser commitado pelo agente.

## Próximos passos

1. Ajustes que surgirem do uso.
2. **Etapa 2: Agents & Skills, perfis e Port.** Começa por definir o que um perfil controla. Direção já aceita: modelo, permissões, verificações obrigatórias, Review ligada ou não e limite de gasto. O perfil é escolhido por thread, e todos são globais.
3. Etapa 3: Server e Docs. Depois, Design e, por último, Review de PRs.

Cada etapa segue debate, spec, plano e código.

## Preferências do Dayvson

- Responder em português. Interface, código, comentários e commits em inglês.
- A interface diz "the agent" e não cita o provedor. Nada específico de um desktop, como o Hyprland.
- Zero configuração para quem usa. O bloqueio é de verdade, e não um aviso.
- Os scripts, as specs, este arquivo e o `DESIGN.md` são temporários e vão sair ou ser padronizados.
- As decisões do planejamento estão em `~/Projetos/me/overworld-ideias/02-decisoes.md`.
