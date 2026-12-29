# Progresso

Última atualização: 2026-12-28, com o iOS; o macOS é de 2026-12-29. O resto é de 2026-12-24 (qualidade em palestras reais no fim do dia). Evidências amarradas ao commit `c65653e`
(`c65653eebbef7a88e897607b781759f3ecc7adf0`); o APK testado foi compilado desse código (depois dele
só mudou documentação).

## Checks locais (sem CI hospedado)

| Check | Comando | Resultado |
|---|---|---|
| Lint | `bun run lint` (oxlint 1.99.0, `--deny-warnings`) | 0 avisos, 0 erros |
| Typecheck do app | `bun run typecheck` | limpo |
| Typecheck de testes e scripts | `bun run typecheck:test` | limpo |
| Testes de domínio | `bun run test` | 21 passam, 0 falham |
| Licenças embutidas iguais às fontes | `bun run licenses:check` | ok |
| Testes da camada C | `ninja -C build/engine test_plan && ./build/engine/test_plan` | `test_plan: ok` |
| APK release | `bun run android --build-only --release` | BUILD SUCCESSFUL, 56,9 MB, `libtipiti_jni.so` para arm64-v8a e x86_64, sem o modelo |

## Critérios de pronto

Legenda: ✅ feito e verificado · 🟡 feito, verificado só em parte · ⬜ não feito

### Gravação

- ✅ Lembrete de consentimento antes da primeira gravação (emulador).
- ✅ Foreground service do tipo microfone, com notificação fixa e ação Parar; segue gravando com a
  tela apagada (`dumpsys`: `isForeground=true types=0x80` com `mWakefulness=Asleep`).
- ✅ Sobrevive ao processo morto: `kill -9` no meio da gravação deixou 83,8 s em `mic-0000.pcm`; o app
  reabre mostrando "Gravação interrompida — áudio salvo", e esse áudio foi transcrito.
- ✅ Parar pelo botão fecha os arquivos e remove o `recording.lock`.
- ✅ **90 min com a tela bloqueada:** no POCO F5 Pro, no cabo, uma gravação começou em 2026-12-25 às
  20:14:50 e só foi parada às 16:40:04 do dia seguinte. O áudio salvo tem 20:25:14, igual ao tempo de
  relógio, então nada se perdeu. Nos primeiros 90 min, em 46 checagens, o processo foi o mesmo, a tela
  ficou bloqueada e o microfone não foi silenciado. A permissão era "Apenas esta vez".
- 🟡 **Mais de 6 h fora do cabo:** o wake lock de `RecorderService` vence em 6 h e não é renovado. No
  cabo a gravação seguiu além disso; na bateria, não foi testado e pode falhar.
- ✅ **Captação real do microfone:** no POCO F5 Pro, uma gravação de 95 s foi salva com sinal normal
  (RMS 2252 nos primeiros 41 s; no emulador o áudio vinha zerado).

### Transcrição

- ✅ No aparelho, com timestamps por palavra (`block-NNNN.json`).
- ✅ Progresso na tela e na notificação ("4 min de 8 min · parte 4 de 9").
- ✅ Cancelar e continuar: no app parou em 5 de 9 partes e continuou dali até 9/9; na CLI, 62,8 min
  cancelados após 5 blocos e retomados sem refazer nada.
- ✅ Falha não apaga áudio: o motor nunca escreve nos `.pcm`; blocos vão por arquivo temporário e rename.
- ✅ Bloco silencioso é marcado `silence` e a tela explica que não houve fala.
- ✅ Arquivo longo medido no desktop: 62,8 min em ~141 s, pico de 878 MiB; 32,7 min com 4 threads
  em 98,9 s, pico de 872 MiB ([motor.md](motor.md)).

### Leitura

- ✅ Ler por trechos com marcação de tempo; tocar num trecho toca o áudio dali e destaca o trecho.
- ✅ Arrastar ou tocar na barra do player leva o áudio até o ponto, parado ou tocando; −10 s e +10 s
  fazem o ajuste fino. Conferido no emulador (Android 15) com uma gravação fictícia de 30 min. A barra
  fica afastada das bordas porque começar o arraste ali acionava o gesto de voltar do Android.
- ✅ O texto acompanha o áudio: rola só quando o trecho que toca sai da tela, para de seguir quando a
  pessoa rola com o dedo e volta com "Ir para o trecho". Conferido no emulador com uma palestra de 15 min,
  junto com busca, correção e transcrição ao vivo.
- ✅ Relógio e bateria legíveis com o telefone em tema claro.
- ✅ Corrigir (toque longo): salvo em `edits.json`, marcado como "corrigido", reversível.
- ✅ Buscar sem acento ("reflexao" acha "reflexão").
- ✅ Exportar TXT, Markdown e SRT pela folha de compartilhamento do Android (`FileProvider`).

### Modelo

- ✅ Baixado no primeiro uso, com tamanho visível, progresso e SHA-256 conferido.
- ✅ Retomada: processo morto com 64,7 MB baixados; "Continuar download" seguiu dali e terminou verificado.
- ✅ Importar de arquivo pelo seletor do sistema, com SHA-256 conferido durante a cópia.
- ✅ Pouco espaço: com 165 MB livres o app avisa antes e recusa o download, sem deixar arquivo parcial.
- ✅ Fora do APK (o APK não contém nenhum `.gguf`).

### Outros

- ✅ Licenças do transcribe.cpp, ggml, miniz, Silero VAD, JetBrains Mono e dos pesos (Apache 2.0) na
  tela Sobre, com o texto completo.
- ✅ Sem diálogos do navegador ou do sistema para confirmar: apagar gravação e apagar modelo são inline.
- 🟡 **Linux desktop** (`desktop/`, Rust): grava, transcreve e lê, pela janela ou pelo terminal, com pacote para Arch.
  - ✅ Janela com início, gravação e leitura, usada de ponta a ponta com som simulado: gravar as duas
    faixas, pausar (o arquivo não cresce), parar, transcrever, ouvir, buscar, corrigir e exportar SRT
    pelo diálogo do KDE. Fechar a janela gravando salva a gravação.
  - ✅ TXT, Markdown e SRT idênticos, byte a byte, aos do código do Android numa palestra de 15 min.
  - ✅ Num KWin virtual com GPU: 0% de CPU parado (medido no Xvfb), 1% gravando, 4% ouvindo e 187 MB.
  - ✅ Modelo baixado pela janela até o fim, conferido, e a transcrição que esperava começou sozinha.
  - ✅ Apagar manda a gravação para a lixeira do sistema, depois de confirmar na própria linha, e dali
    ela pode ser restaurada. Se não der para mover, ela fica onde está.
  - ✅ Microfone retirado no meio: a gravação passou para o microfone padrão, com as faixas alinhadas.
  - ✅ Microfone e som do computador em duas faixas com a mesma duração. Com aparelhos virtuais, uma
    fala tocada no segundo 18 saiu no segundo 18, e a leitura juntou as duas faixas em ordem.
  - ✅ Escolher a saída de som gravada, na janela ou com `gravar --saida` (`saidas` lista os nomes). Sem
    escolha, segue a padrão do sistema. Com um tom diferente em cada saída, só o da escolhida foi gravado.
  - ✅ `kill -9` no meio deixa o áudio salvo e a gravação aparece como interrompida.
  - ✅ Transcrição cancelada e continuada: texto idêntico, bloco a bloco, ao do motor anterior.
    15 min em cerca de 50 s neste PC (depois de 1 bloco já pronto).
  - ✅ Os trechos saem idênticos aos do código do Android numa palestra de 15 min (65 trechos).
  - ✅ Gravação de 4h22 com som simulado: faixas do mesmo tamanho e memória estável em 48 MB. Achou um
    defeito: com o PC sem memória e o disco atrasado, entraram cerca de 2 min de silêncio a mais.
  - ✅ Corrigido: com cada `fdatasync` atrasado em 4 s, 75 s de gravação davam 82,8 s; agora dão 74,8 s,
    alinhados com a fonte do começo ao fim. A gravação de horas não foi repetida depois da correção.
  - ⬜ Chamada real e microfone de verdade.
  - ⬜ Com caixa de som em vez de fone, o microfone também ouve os outros e a fala pode sair repetida.
  - ✅ Motor compilado para AVX2, não só para este PC, sem perder velocidade: 2 min de áudio em 4,7 s,
    contra 4,6 s da versão só para este processador. Sem AVX2, o app avisa em vez de fechar.
  - ✅ Transcrição na placa de vídeo (Vulkan): 15 min em menos de 5 s, contra cerca de 29 s no processador, que
    continua servindo quando não há placa ou ela falha ([motor.md](motor.md)). Só testado com NVIDIA.
  - ✅ Executável compilado para ocupar menos: 54 MB em vez de 81. Os programas da placa de vídeo somam 38 MB,
    e o total fica em 92 MB.
  - ✅ Áudio compactado sem perda (FLAC) depois de transcrever, e botão para as gravações antigas. Com 30 min de
    palestra (duas faixas de 15), 57,6 MB viraram 35 MB, e os 8 arquivos voltaram idênticos pelo `flac` oficial.
    Transcrever de novo a partir do compactado deu o mesmo texto. Um app interrompido no meio não perde
    áudio (25 mortes com `kill -9` em pontos diferentes, nenhum arquivo perdido) e um arquivo corrompido vira erro.
  - ⬜ Pacote para outras distribuições (o do Arch compila na máquina de quem instala).
- 🟡 **iOS:** funciona no simulador; falta um iPhone de verdade ([abaixo](#ios-no-simulador-2026-12-28)).
- 🟡 **macOS:** grava, transcreve e lê; faltam os casos de troca de aparelho e uma reunião longa ([abaixo](#macos-2026-12-28)).

## Num celular de verdade (2026-12-25)

POCO F5 Pro, Android 15, 12 GB de RAM, ligado no USB. O APK era o mesmo código, só marcado como
depurável para receber a palestra de 15 min do Maringoni.

- ✅ Transcrição pelo app em 111 s (~8x o tempo real), texto idêntico ao da CLI no mesmo aparelho.
- ✅ Cancelar em 6 de 16 partes, continuar, `kill -9` em 9 de 16, reabrir e continuar até o fim: os
  blocos prontos não foram refeitos e o texto final saiu idêntico. A última parte rodou com o app
  em segundo plano.
- ✅ Buscar "cronico" acha "crônico"; tocar num trecho destaca e avança o tempo; corrigir marca
  "corrigido"; o TXT exportado leva a correção. Markdown e SRT não foram abertos ali.
- ✅ O player ficava escondido atrás do teclado na busca; corrigido em `Screen` e conferido no aparelho.

## iOS no simulador (2026-12-28)

iPhone 17 com iOS 27, Xcode 27.3, build release. O app também compila para iPhone (arm64, 27 MB, sem
assinatura), mas não foi instalado em nenhum.

- ✅ Gravar: lembrete, permissão, cronômetro certo, 45 s com o app em segundo plano sem perder tempo, parar
  e abrir. App morto no meio: 91 s salvos e a gravação aparece como interrompida.
- ✅ Modelo: download real de 528 MB, pausa, app morto com 117 MB e retomada até o fim, SHA-256 conferido.
  Importar pelo seletor de arquivos aceita o certo e recusa um arquivo cortado.
- ✅ Transcrever: 2min30 em cerca de 9 s no Mac; texto igual ao do Linux, menos uma palavra (um nome
  próprio). Cancelar e continuar não refaz o que está pronto. Com o app em segundo plano seguiu por 40 s,
  mais devagar. Pico de 318 MB de memória, sem contar o arquivo do modelo mapeado.
- ✅ Ouvir: tocar no trecho, arrastar a barra, −10 s, +10 s, pausa, fim do áudio e texto que acompanha.
- ✅ Buscar, corrigir, exportar Markdown pela folha do iOS e apagar gravação e modelo.
- ⬜ Num iPhone: voz real no microfone, tela bloqueada por muito tempo, ligação no meio da gravação,
  fone, velocidade, memória, bateria e a transcrição em segundo plano (iOS 26 ou mais novo; antes disso o
  iOS pausa e ela continua quando o app volta).

No caminho, dois defeitos do código comum foram corrigidos: um toque se perdia quando a tela se redesenhava
naquele instante (acontecia com o progresso na tela), e no iOS `navigation.replace` do NitroUI 0.8 voltava
para o início. Conferido também no emulador Android (API 35, APK release): lembrete, permissões, gravar,
parar, abrir, voltar, toque longo para corrigir, arquivo de modelo recusado e 20 toques seguidos em
Transcrever e Cancelar com o progresso correndo, sem perder nenhum.

## macOS (2026-12-28)

Mac mini M2 Pro, macOS 27.3. Mesmas telas do Linux; `scripts/build-macos-app.sh` monta o `Tipiti.app`.

- ✅ Compila sem avisos do clippy e passa nos 45 testes, no Mac e no Linux.
- ✅ No app de verdade, com uma palestra colocada na pasta de gravações: importar o modelo, transcrever as
  duas faixas, ouvir a partir de um trecho, pausar, mudar a velocidade, buscar, corrigir, exportar TXT,
  Markdown e SRT, e mandar para a Lixeira do Finder. Os seletores de arquivo abriram, mas a escolha do
  arquivo foi feita pelo programa de teste.
- ✅ Lista os microfones e as saídas do sistema, com o padrão marcado.
- 🟡 Som do computador negado: o app avisa onde ligar e não começa. A resposta do macOS foi simulada.
- ✅ **Chamada de verdade, com fone (2026-12-29).** Feita e conferida pelo dono do projeto: as vozes saíram
  separadas em "Eu" e "Os outros" e a transcrição errou uma palavra.
- ✅ Duração: numa gravação de 5min27, as duas faixas têm 327 s, o mesmo que o relógio marcou.
- ⬜ Ainda na gravação: escolher outra saída, trocar a saída ou retirar um aparelho no meio, a pausa, fechar
  gravando, as permissões negadas de verdade e uma reunião longa.
- ⬜ Baixar o modelo pelo app no Mac, com a porcentagem andando na tela.
- ✅ Botões de janela do próprio macOS, à esquerda, com tela cheia pelo botão verde. O menu do topo da tela está em
  português, menos "Services", "Hide Others" e "Show All", que o Rune não deixa traduzir nesta versão.
- ✅ O app compilado com as otimizações de tamanho (de 70 MB para 46 MB): transcreveu duas faixas de 2 min em 9 s
  pela GPU e compactou o áudio.
- ⬜ A volta para o processador se a GPU falhar, que só foi testada no Linux.

A gravação do som usa um *process tap* do Core Audio, que só copia o que os apps mandam para a saída. O aviso
de permissão do som do computador usa funções internas do macOS (TCC), porque não há uma pública. Se a
Apple as tirar, o app grava do mesmo jeito, mas sem o aviso: uma permissão negada vira silêncio.

## Não testado

- RAM em aparelhos de 4 GB ou menos, bateria fora do carregador, e se fabricantes que matam apps em
  segundo plano respeitam o foreground service por muito tempo e com a tela bloqueada.
- Qualidade numa sala de aula gravada pelo celular de um aluno. Palestras reais já foram avaliadas
  ([motor.md](motor.md#áudio-real-de-palestra-2026-12-24)), sem WER por falta de referência.
- Acessibilidade: o NitroUI 0.8 não expõe rótulos para leitor de tela.

## Precisa de quem usa

1. Se possível, alguns minutos de uma aula gravada no celular de um aluno, e alguém que revise um
   trecho contra o áudio para medir a taxa de erro.
2. ~~Escolher a direção visual~~: decidida, a 1 ([direcao-visual.md](direcao-visual.md)).
3. Atualizar o catálogo `project-names` com o Tipiti (não mexi: o repositório tinha mudanças de
   outra sessão e a regra era não tocar em outros repositórios).
4. ~~Criar o repositório no GitHub~~: público desde 2026-12-25. O app não está em nenhuma loja.
5. ~~Definir a licença do próprio Tipiti~~: MIT.

## Próximos passos

- Teste num Android físico: gravação longa na bateria, e transcrição de uma aula de 90 min medida (tempo, bateria, temperatura).
- No Mac: trocar de fone ou de saída no meio de uma gravação, e uma reunião longa.
- Teste num iPhone: gravação longa bloqueada, ligação no meio e transcrição em segundo plano.
- Som de outros apps no celular, a decidir. No Android dá para captar mídia (vídeo, música) com
  `MediaProjection`, mas não o som que o app marca como chamada, e durante uma chamada o microfone costuma
  chegar mudo ao segundo app. No iOS 27 o ScreenCaptureKit capta o som do sistema, com relato de silêncio
  em Zoom e Teams. Nada disso foi testado aqui.
- Realçar o termo buscado dentro do trecho (hoje a busca filtra os trechos, mas não marca a palavra).
