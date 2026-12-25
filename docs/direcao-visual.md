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
