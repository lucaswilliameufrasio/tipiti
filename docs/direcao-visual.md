# Direção visual

**Estado: provisória, aguardando escolha.** O app usa a direção 1 porque foi a que pareceu boa pela
descrição; todos os valores estão em `src/theme.ts`, então trocar é mexer num arquivo só.

As três direções comparadas, cada uma com a tela de gravação e a de leitura, estão no canvas
privado: https://claude.ai/artifact/SoCQjAsxWKgxNrXMzngEBT

| | Direção | Ideia | Base |
|---|---|---|---|
| 1 | **Gravador de campo** (em uso) | Escuro, laranja de "gravando", cronômetro e números em mono | canvas `#141619`, texto `#ECEEF0`, destaque `#FF6A1A` |
| 2 | **Clara** | Fundo branco puro, foco na leitura longa | branco, cinza neutro, destaque laranja queimado |
| 3 | **Misto** | Gravação escura; leitura com modo claro | as duas acima, por tela |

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
