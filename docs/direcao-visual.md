# Direção visual

**Estado: decidida.** O usuário escolheu a direção 1, Gravador, em 2026-12-25, depois de comparar as
três abaixo.

A primeira comparação foi descartada: eram o mesmo desenho em escuro, claro e misturado. As três
abaixo mudam layout, letra e modo de ler, com o mesmo conteúdo ([fonte](direcoes/direcoes.html)).

![Início, gravação e leitura nas três direções](direcoes/tres-direcoes.png)

| | Direção | O que muda | Referência |
|---|---|---|---|
| 1 | **Gravador** (em uso) | escuro, um laranja, cartões, números de visor | TP-7, ProCorder, Gravador do iOS |
| 2 | **Letra de música** | letra enorme, cor na tela inteira, acompanha a fala | letras sincronizadas do Spotify e do Apple Music |
| 3 | **Folha de estudo** | branco, compacto, régua de tempo na margem, marca-texto | transcrição do Otter |

São desenhos, não telas do app. "Buscar em tudo" (3) ainda não existe. A 2 e a 3 mexem nas telas,
não só em `src/theme.ts`.

Nenhuma usa fundo creme, bege, papel ou pastel.

## Logo

**Estado: decidido.** O usuário escolheu a proposta 2, Trançado, em 2026-12-27: losangos de palha na
forma comprida do tipiti ([as três propostas](direcoes/logo.png), [fonte](direcoes/logo.svg)).

O desenho nasce em `scripts/gen-logo.ts`, que gera o [mestre em SVG](marca/tipiti.svg), o ícone do app
(com versão de uma cor para ícones com tema), a tela de abertura, a notificação, o topo do início e, em PNG, o ícone e a
abertura do iOS (precisa do `rsvg-convert`).
Para mudar o logo, mude o script e rode `bun scripts/gen-logo.ts`.

## Linux

**Estado: decidida.** O usuário confirmou esta mistura em 2026-12-27. Dois modelos
fizeram três direções cada, a partir do mesmo pedido e com pesquisa própria. A mistura usa a "Margem"
(painel laranja com o desenho do tipiti, busca ao lado do texto) sem serifa, e a tela de gravação da
"Mesa de som" nas mesmas cores ([fonte](direcoes/linux.html)).

![Início, gravação e leitura no Linux](direcoes/linux.png)

Referências: Apostrophe (foco no trecho atual), oTranscribe (texto e áudio juntos), Audacity (medidores)
e Decibels (cursor de reprodução).

**Interface: Rune**, decidido pelo usuário em 2026-12-27, fixado no commit `3458ffb`. As telas estão em
`desktop/src/ui`. O NitroUI não atende Linux. A tela de gravação, com duas ondas
de 390 barras a 20 quadros por segundo, foi feita em quatro frameworks e medida duas vezes num KWin
virtual com GPU, com a máquina ocupada (diferenças pequenas não significam nada):

| | CPU | Memória (PSS) | Executável | Observação |
|---|---|---|---|---|
| GPUI Kit 1.1 | 2,4 a 4,1% | 109 a 126 MB | 36 MB | negrito só com fontes de peso fixo; sem espaçamento de letras |
| egui 0.38 | 1,8 a 2,0% | 117 a 128 MB | 22 MB | cada peso de letra é uma família à parte |
| Slint 1.19 | 4,2 a 4,4% | 77 a 120 MB | 22 MB | GPLv3 ou licença gratuita que exige crédito ao Slint |
| Iced 0.14 | 1,9% | 113 a 162 MB | 16 MB | sem AccessKit (leitor de tela) nas dependências |

O Rune (commit `3458ffb`) foi feito depois na mesma tela e medido contra o GPUI Kit em três rodadas
alternadas, também com a máquina ocupada:

| | CPU | Memória (PSS) | Executável | Pacotes no `Cargo.lock` |
|---|---|---|---|---|
| Rune | 2,8 a 3,0% | 119 a 129 MB | 54 MB | 100 |
| GPUI Kit 1.1 | 2,4 a 2,5% | 120 a 125 MB | 36 MB | 805 |

O Rune acertou o negrito com a fonte variável do sistema e ajusta o espaço entre letras. Ainda não tem
versão lançada: é preciso fixar um commit. Nas telas prontas, a árvore de
acessibilidade (AT-SPI) mostrou os botões, campos e trechos com nome, e deu para gravar, ouvir e
exportar por ela.

**Fontes:** o app leva a Adwaita Sans variável (a Inter embutida no Rune só vai até o peso 600, e os títulos
usam 800) e a JetBrains Mono do celular para os números. O GPUI ignora o peso de fontes variáveis (testado com a Adwaita Sans). Com
arquivos de peso fixo, 600 e 800 saíram certos.

## Regras que valem para qualquer direção

- Tipografia: sans do sistema para texto; JetBrains Mono (OFL) para tempo, contadores e tamanhos.
- Alvos de toque de pelo menos 48 dp; texto de leitura em 16 sp com entrelinha de 25 (≈1,56).
- A gravação está sempre visível: ponto e rótulo "GRAVANDO" no app, notificação fixa e o indicador
  de microfone do Android.
- Confirmações (apagar gravação, apagar modelo) são inline, nunca diálogos do sistema.
- Barras do sistema com ícones claros, porque o app é sempre escuro (`res/values/styles.xml`).

## Limite conhecido

O NitroUI 0.8 não expõe propriedades de acessibilidade (rótulos para leitor de tela, papéis,
estados). Os botões de ícone não têm rótulo falado. Isso precisa de suporte do framework.
