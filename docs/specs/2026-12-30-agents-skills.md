# Overworld: spec de Agents & Skills

| Campo | Valor |
|---|---|
| Data | 2026-12-30 |
| Status | Aprovada pelo Dayvson em 2026-12-30 |
| Origem | Debate de 2026-12-30 |

**Como ler:** item com **[P]** nasceu como proposta do Claude e foi aprovado junto com a spec. O que não tem marca foi decidido ou aceito pelo Dayvson no debate, ou já estava na [spec do produto](2026-12-30-produto.md).

## 1. Objetivo

Escrever os próprios agentes e skills no Overworld e usá-los nas threads. É a etapa 2 inteira: a Port ficou para depois.

**Critério de sucesso [P]:** o Dayvson escreve um agente de setup e uma skill, arrasta o agente para uma thread de um projeto e entrega o que ele fez, no Arch e no Windows 11.

## 2. Escopo

**Entra:** criar, editar, apagar, importar e versionar agentes e skills; usar skills na conversa; delegar uma tarefa a um agente arrastado.

**Não entra:**

- Perfis e agente padrão por projeto. O que um projeto tem de particular fica nas instruções do repositório.
- Agentes ou skills que já vêm com o app. Ele começa vazio.
- Sincronização. Até o server existir, na etapa 3, tudo fica só no PC.
- Permissões por comando, e testes de skill com e sem ela.
- O agente principal delegar por conta própria, ou um agente delegar a outro. [P]
- Worktree própria para o agente arrastado, prevista na spec do produto. Nesta etapa, ele usa a da thread. [P]

## 3. Conceitos

- **Skill** é *como se faz*. Uma pasta no [padrão aberto](https://agentskills.io/specification).
- **Agente** é *quem faz*. Um especialista com instruções, modelo, permissão e skills.
- Os dois são globais: valem para todos os projetos.

### Skill

| Campo | Regra |
|---|---|
| Nome | Obrigatório. Até 64 caracteres: minúsculas, números e hífens. Único |
| Descrição | Obrigatória. Até 1024 caracteres. Diz o que faz e quando usar |
| Texto | O corpo do `SKILL.md`. A tela avisa acima de 500 linhas, mas não impede [P] |
| Arquivos | Opcionais: scripts, referências e modelos |

### Agente

| Campo | Regra |
|---|---|
| Nome | Obrigatório e único |
| Descrição | Obrigatória. Uma frase sobre para que serve |
| Modelo | Um dos oferecidos pelo agente conectado, ou o padrão do app |
| Permissão | Read, Read and run ou Edit. Um agente novo começa em Read [P] |
| Skills | As marcadas. Ele não vê as outras |
| Instruções | Obrigatórias |

## 4. Tela

- **AS-01** Uma página inteira, aberta pela sidebar, lista agentes e skills à esquerda e mostra o escolhido à direita.
- **AS-02** Vazia, a página explica em uma frase o que é cada um e oferece criar ou importar. [P]
- **AS-03** Salvar é um botão. Sair com mudanças não salvas pede confirmação. [P]
- **AS-04** Cada vez que salva, guarda uma versão. "History" lista as anteriores, mostra o conteúdo e permite voltar. Voltar cria uma versão nova, sem apagar nenhuma. [P]
- **AS-05** Apagar pede confirmação. Uma skill em uso mostra quais agentes a usam, e sai deles. [P]
- **AS-06** Os arquivos de uma skill aparecem em uma lista, onde dá para adicionar do PC e remover. [P]

### Importar

- **AS-07** O usuário escolhe a pasta de uma skill ou o arquivo Markdown de um agente. A IDE copia, sem ligação com a origem.
- **AS-08** O agente importado começa em Read, e a tela mostra os campos que não foram aproveitados. Nenhuma permissão vem do arquivo. [P]

## 5. Skills na conversa

- **AS-09** A conversa principal pode usar todas as skills. O agente vê nome e descrição, e lê o resto só quando precisa.
- **AS-10** Digitar `/` na caixa de texto lista as skills, para pedir uma diretamente. [P]
- **AS-11** O chat mostra quando uma skill foi usada. [P]
- **AS-12** Uma skill nunca dá permissão. O campo `allowed-tools` do padrão é ignorado, e os scripts passam pelo portão como qualquer comando.
- **AS-13** Uma skill salva vale a partir da próxima vez que a sessão da thread abrir. [P]

## 6. Delegar a um agente

- **AS-14** Os agentes ficam em uma fila acima da caixa de texto. Arrastar um para o chat, ou clicar nele, o escolhe, e a próxima mensagem é a tarefa dele.
- **AS-15** O agente aparece como um cartão no chat, com estado, progresso e resultado. Clicar no cartão abre a conversa dele, onde dá para falar direto.
- **AS-16** Por baixo, é uma thread filha. Ela não aparece no Início nem solta na sidebar.
- **AS-17** O agente recebe a tarefa e um resumo da conversa, não a conversa inteira. O resumo é o mesmo que o "Subir" já escreve. [P]
- **AS-18** O resultado entra na conversa principal junto da próxima mensagem do usuário. Não inicia um turno sozinho. [P]
- **AS-19** Se o agente fizer uma pergunta, o cartão mostra que ele espera, e a notificação segue a regra das outras threads. [P]
- **AS-20** O agente termina com a versão com que começou, mesmo que seja editado ou apagado.
- **AS-21** Interromper a conversa principal não interrompe o agente. O cartão tem o próprio botão de parar. [P]

### Quem altera a worktree

- **AS-22** O agente usa a worktree da thread. Se ela não tiver uma e ele for alterar algo, a IDE a cria para a thread. As mudanças aparecem na Review dela.
- **AS-23** Um agente Edit e a conversa principal não trabalham ao mesmo tempo: quem chega depois espera o turno do outro. Read e Read and run podem trabalhar em paralelo. [P]
- **AS-24** "Entregar" e "Subir" esperam os agentes Edit terminarem, como já fazem com a conversa principal. [P]

## 7. Permissões

As regras do portão da [base](2026-12-30-base.md) valem para todos. O nível só acrescenta recusas:

| Ação | Read | Read and run | Edit |
|---|---|---|---|
| Ler, buscar e pesquisar na web | Aceita | Aceita | Aceita |
| Rodar comando que não altera arquivos | Recusa | Aceita | Aceita |
| Editar arquivo, ou comando que altera arquivos | Recusa | Recusa | Regras da base |
| O que hoje pergunta, como `git push` | Recusa | Recusa [P] | Pergunta |

- **AS-25** A recusa diz ao agente qual é o nível dele e que deve relatar o que faltou, em vez de insistir.
- **AS-26** Em Read e Read and run, a primeira alteração é recusada, e não cria worktree. [P]
- **Limite aceito:** o portão lê a linha de comando. Em Read and run, um script ou os próprios testes podem gravar arquivos. O que mudar aparece na Review, se a thread tiver worktree. Sem ela, a mudança cai na pasta principal.

## 8. Como construir [P]

| Crate | O que muda |
|---|---|
| `core` | Tipos de agente, skill, versão e permissão, e os comandos e eventos deles |
| `store` | Tabelas com identificador único, data e versões, prontas para sincronizar |
| `agent` | O nível entra no portão. Instruções e skills entram na abertura da sessão, pelo `Adapter` |
| `engine` | Threads filhas, resumo, resultado e a espera entre quem altera |
| `app` | A página, a fila de agentes e o cartão |

As skills ficam em arquivos na pasta de dados, porque os scripts precisam existir no disco. Agentes e versões ficam no banco.

**Ordem:** skills (tela e uso na conversa), depois agentes (tela), depois delegar. Cada parte já é útil sozinha.

## 9. A testar antes

Respondido em 2026-12-30, no Arch: os três são viáveis. O resultado está no [plano](../plans/2026-12-30-agents-skills.md).

1. **Entregar as skills à sessão.** Hoje ela não carrega nada instalado na máquina, e isso deve continuar. Falta confirmar se o adaptador aceita uma pasta de skills só daquela sessão. Plano B: uma ferramenta da IDE que lista e lê as skills.
2. **Dar instruções próprias a uma sessão** sem perder as do projeto. Também depende do adaptador.
3. **A worktree criada pelo agente arrastado.** A conversa principal estará aberta na pasta antiga e precisa mudar de pasta antes do próximo turno.

## 10. Testes

- **Portão:** cada nível contra os mesmos comandos, nos dois sistemas.
- **`engine`:** com o agente falso, delegar, esperar a vez, perguntar, falhar, parar e devolver o resultado.
- **`app`:** imagens da página vazia, preenchida e do cartão em cada estado.

## 11. Pontos para o Dayvson conferir

1. O resultado do agente espera a sua próxima mensagem, em vez de fazer o principal reagir sozinho (AS-18)
2. Agente Edit e conversa principal se revezam (AS-23), e a worktree própria do agente fica para depois
3. Só você delega: o agente principal não chama os seus agentes
4. `/` para pedir uma skill (AS-10)
