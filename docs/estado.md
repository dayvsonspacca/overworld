# Estado do projeto

Atualizado em 30/12/2026. Leia antes de começar, e atualize ao terminar algo que mude esta lista.

## Pronto

- **Base (etapa 1):** projetos, threads, chat, Explorer, worktrees automáticas, Review, entrega por merge ou PR, continuar de uma branch do remoto, bandeja e notificações.
- **Configurações:** conexões, aparência, modelo padrão e remoção de projetos.
- **Provedores separados:** o que é particular de um agente fica em `crates/agent/src/providers/`. Só existe o do Claude. Um agente que não consegue esperar o bloqueio antes de agir é recusado.
- **O Overworld trabalha nele mesmo:** numa cópia, criou a worktree, mudou o código, compilou, rodou os testes do `core` e do `engine` e entregou na `main`.

## Para usar a versão nova

Feche o app com Quit, rode `scripts/cargo.sh build -p overworld` em `~/Projetos/me/overworld` e abra `target/debug/overworld`. Não faça esse build com o app aberto.

## Falta na base

- Nunca foi compilada nem testada no Windows 11.
- Não verificados com uso real: bandeja, `gh pr create` e push para um remoto de verdade.
- Não dá para colar imagem no chat, só anexar.
- Não dá para apagar uma thread, nem trocar de conta já conectado.
- Só 6 sessões ficam abertas ao mesmo tempo. As outras voltam ao receber mensagem.
- Uma tarefa que o agente deixou em segundo plano não aparece: a thread fica como terminada, e fechar o app interrompe a tarefa sem avisar. O resultado chega sozinho quando ela acaba.
- Ao negar uma permissão, o cartão mostra um texto em inglês do agente em vez de "Denied by you".
- O aviso de arquivo binário ou grande na Review é reconhecido pelo texto. Deveria ser um tipo (`omitted()` em `crates/app/src/screens/review/changes.rs`).
- O portão lê a linha de comando, e não o que scripts, `npm run` ou `make` fazem por dentro.
- Um `.env` que não está no `.gitignore` pode ser commitado pelo agente.

## Próximos passos

1. Ajustes que surgirem do uso.
2. **Etapa 2: Agents & Skills, verificações por projeto e Port.** Em debate. Decidido: não há perfis nem agente padrão. A conversa principal usa todas as skills, e os agentes escritos são especialistas arrastados para a thread. O app não vem com nenhum agente ou skill: o Dayvson cria os dele, inclusive o de setup, e eles vêm do server. Até a etapa 3, eles ficam só no PC. A skill segue o padrão aberto, e o agente tem três níveis de permissão (spec do produto, seção 5). Próximo ponto: a tela de Agents & Skills e as verificações. Depois, a spec.
3. Etapa 3: Server e Docs. Depois, Design e, por último, Review de PRs.

Cada etapa segue debate, spec, plano e código.

## Preferências do Dayvson

- Responder em português. Interface, código, comentários e commits em inglês.
- A interface diz "the agent" e não cita o provedor. Nada específico de um desktop, como o Hyprland.
- Zero configuração para quem usa. O bloqueio é de verdade, e não um aviso.
- Os scripts, as specs, este arquivo e o `DESIGN.md` são temporários e vão sair ou ser padronizados.
- As decisões do planejamento estão em `~/Projetos/me/overworld-ideias/02-decisoes.md`.
