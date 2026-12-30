# Overworld: direção visual

Interface de trabalho, usada o dia inteiro. O conteúdo é a conversa e o código; o resto recua.

## A ideia

**Cor diz de quem é a vez.** A interface é neutra. Cor só aparece para dizer em que pé está o trabalho:

| Cor | Token | Significa |
|---|---|---|
| Calêndula | `turn` | É a sua vez. Pergunta, aprovação e a ação que fecha a rodada |
| Azul-céu | `working` | O agente está trabalhando. Também links e foco |
| Verde | `done` | Terminou e você ainda não viu. Linhas adicionadas |
| Vermelho | `failed` | Erro, recusa, linhas removidas |
| Sem cor | `idle` | Parada |

A calêndula é a cor mais forte da tela e, por isso, a mais rara: se nada espera por você, ela não aparece. Nunca use essas cores como enfeite. Cada estado tem também forma própria (`components::state_mark`), porque cor sozinha não basta.

## Superfícies

Grafite puxado para o verde, dois níveis e pouca borda.

- `bg_deep`: sidebar e moldura. `bg_base`: chat e tools. `layer_01`: o que está sobre a página (compositor, mensagem do usuário, blocos de código). `layer_02`: campos e seleção sobre `layer_01`.
- Separação vem do tom. Borda de 1 px (`border_muted`) só entre painéis e em volta de campos.
- Sombra só no que flutua: menu, diálogo, tooltip.
- Nada de cartão dentro de cartão, vidro, gradiente, brilho ou barra colorida na lateral de caixa.

## Tipografia

**Atkinson Hyperlegible Next** para tudo e **JetBrains Mono** para código, caminhos, branches e números de diff. As duas foram desenhadas para não confundir `Il1` e `O0`, o que importa aqui.

| Uso | Token | Tamanho/linha |
|---|---|---|
| Título de tela (só Home, New thread, primeiro uso) | `t.title` | 22/28, 600 |
| Prosa do chat | `ty.body` | 15/24 |
| Interface | `ty.ui`, `ty.ui_medium` | 14/20 |
| Apoio | `ty.text_xsmall` | 12/16 |
| Código | `ty.mono` | 13/20 |

Hierarquia por peso e tom, não por tamanho. Nada abaixo de 12. Prosa com no máximo 720 px de largura. Números que mudam usam algarismos tabulares.

## Espaço e forma

- Passo de 4: 4, 8, 12, 16, 24, 32. Junto o que é junto, longe o que é separado.
- Alturas: linha de lista 32, botão 28 (pequeno) e 32, cabeçalho 48, trilho 52 de largura, sidebar 264.
- Raios: 4 em marcas, 6 em controles e linhas, 10 no compositor e em blocos.
- Ícones de 16 px, traço único, de `icons.rs`. Sem emoji e sem caractere no lugar de ícone.

## Mouse e movimento

- Tudo que é clicável responde: fundo (`hover`), cursor de mão, e a ação secundária da linha aparece no hover.
- Ação escondida no hover precisa existir também em um menu ou atalho.
- Ícone sem texto sempre tem `help(...)`, com o atalho quando houver.
- Transições de 150 a 220 ms, sem balanço. Só para mudança de estado: abrir, recolher, entrar. O anel de "Working" é a única coisa que se move sozinha.
- Foco por teclado sempre visível, em azul-céu.

## Botões

- **Principal** (`ButtonVariant::Contrast`): tinta clara sobre fundo escuro. No máximo um por tela.
- **Sua vez** (`components::turn_button`): calêndula. Só para responder, aprovar e "Deliver".
- **Comum**: `Neutral`. **Discreto**: `Ghost` ou `GhostMuted`. **Perigo**: `Danger`, sempre com o que será perdido escrito ao lado.

## Fora da janela

O ícone da bandeja é um losango, um pedaço de mapa visto de cima. O centro acende em amarelo quando alguma thread espera o usuário: é o mesmo código de cor da janela. Notificação só existe para o que o usuário não está vendo, e some quando ele abre a thread.

## Texto

Inglês, curto e direto, só a primeira palavra com maiúscula. O botão diz o que faz ("Delete 3 worktrees", não "Confirm"). Erro diz o que houve e o que fazer. Vazio diz o próximo passo. Tempo relativo: "just now", "5 min ago", "3 h ago", "on Dec 12"; na barra lateral só "now", "5 min", "3 h", "Dec 12".
