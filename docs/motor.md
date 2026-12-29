# Motor de transcrição

- **Modelo:** Cohere Transcribe 2 Nano, GGUF Q8_0 (527 797 280 bytes, SHA-256
  `2afb16bce03e75f2c25aefc3dbc0eaba8734a98a6ddb3bba50147d6b6fcbcd89`), publicado em
  `huggingface.co/handy-computer/cohere-transcribe-2.0-nano-gguf`. Pesos sob Apache 2.0. Não vai
  no APK: é baixado no primeiro uso (com retomada e conferência do SHA-256) ou importado de um arquivo.
- **Runtime:** [transcribe.cpp](https://github.com/handy-computer/transcribe.cpp) (MIT, sobre
  ggml), fixado como submódulo em `third_party/transcribe.cpp` no commit
  `fcdf11ce393741db1bf7a84c9d3b6d74c6684866` (release 0.6.0). Idioma fixo em `pt`, timestamps por
  palavra, estilo de transcrição "clean". Sem streaming e sem diarização.
- **Camada própria** (`engine/`): API C em `engine/include/tipiti_engine.h`. Divide o áudio em
  blocos de ~60 s cortados em pausas, transcreve um bloco por vez, grava cada bloco pronto em disco
  e aceita cancelar a qualquer momento (o callback de abort do transcribe.cpp é checado a cada
  passo de decodificação). Dentro de cada bloco o próprio transcribe.cpp divide em pedaços de até 35 s.
  O formato em disco está em [formato-gravacao.md](formato-gravacao.md).

## Compilar

```sh
git submodule update --init
# desktop: testes da camada própria e a CLI de bancada
cmake -S engine -B build/engine -G Ninja -DCMAKE_BUILD_TYPE=Release -DTIPITI_BUILD_TOOLS=ON
ninja -C build/engine test_plan tipiti-engine && ./build/engine/test_plan
# Android: libtipiti_jni.so para arm64-v8a e x86_64, em Modules/Tipiti/android/jniLibs/
scripts/build-engine-android.sh
# iOS (num Mac): TipitiEngine.xcframework em Modules/Tipiti/ios-engine/
scripts/build-engine-ios.sh
```

O `CMakeLists.txt` do transcribe.cpp usa `CMAKE_SOURCE_DIR` para achar os próprios headers; como
subprojeto isso falha, então `engine/CMakeLists.txt` acrescenta o include certo ao alvo
`transcribe` em vez de alterar o submódulo.

Android: NDK 27.0.12077973, `c++_static`, API 26, páginas de 16 KB. arm64 com
`armv8.2-a+dotprod+fp16`; x86_64 com `TRANSCRIBE_X86_CONSERVATIVE=ON` (o emulador).

iOS: biblioteca estática arm64 para iPhone e simulador, iOS 16, também `armv8.2-a+dotprod+fp16`. Isso
pede iPhone 11 ou mais novo; nos anteriores o app grava e toca, e avisa que não transcreve. Só CPU,
porque o iOS não deixa usar a GPU com o app em segundo plano.

macOS: arm64, macOS 14.4, com a GPU (Metal) ligada; o `desktop/build.rs` compila junto com o app.

## CLI de bancada

```sh
# converte um WAV 16 kHz mono numa pasta de gravação (mic-NNNN.pcm)
./build/engine/tipiti-engine import aula.wav /tmp/rec
# transcreve; Ctrl+C cancela e o mesmo comando continua de onde parou
python3 scripts/measure.py ./build/engine/tipiti-engine transcribe modelo.gguf /tmp/rec --threads 4
# exporta com o mesmo código de domínio do app
bun scripts/export-recording.ts /tmp/rec md
```

## Medidas (desktop, não é celular)

Máquina: Linux x86_64, 24 threads, 61 GiB de RAM. `pico_rss` é o RSS máximo do processo filho.

| Áudio | Threads | Tempo de parede | Pico de RAM | Observação |
|---|---|---|---|---|
| Fala sintética, 14 s | padrão | 0,7 s | 632 MiB | primeiro teste |
| Palestra São Carlos, 62,8 min | padrão | 9,5 s + 131,6 s | 861 / 878 MiB | cancelada após 5 blocos e retomada; 68 blocos, nenhum truncado |
| Palestra Giacoia, 32,7 min | 4 | 98,9 s | 872 MiB | 35 blocos |

No emulador x86_64 (`tipiti_api35`, 4 threads, CPU do host) o app transcreveu 8 min de palestra
em cerca de 70 s somando as duas metades (antes e depois de cancelar). **Isso não diz nada sobre
um celular:** velocidade, bateria e aquecimento num aparelho real não foram testados.

A RAM fica perto de 0,9 GiB com o modelo carregado, independente da duração (o áudio é lido bloco
a bloco). Em celulares com 4 GB ou menos isso precisa ser medido.

## Áudio real de palestra (2026-12-24)

Duas palestras reais em pt-BR, 15 min cada (minutos 10 a 25 do original), 16 kHz mono, fornecidas
para uso local. **Os arquivos não estão no repositório e não devem ser redistribuídos**; as fontes
e licenças estão em [audio-de-teste.md](audio-de-teste.md). Medido com a CLI de bancada, 4 threads,
no commit `28b93d3` (motor sem mudanças desde `6f19a0c`).

| Palestra | Blocos | Tempo de parede (2 execuções) | Pico de RAM | Truncados |
|---|---|---|---|---|
| Gilberto Maringoni, Jornadas 2017 (economia e ditadura) | 16 | 60,4 s / 76,7 s | 897 / 891 MiB | 0 |
| Mayra Corrêa e Castro, palestra no IBRA (aromaterapia) | 16 | 89,7 s / 82,9 s | 872 / 866 MiB | 0 |

A máquina estava sendo usada por outros processos (load average ~23 em 24 threads), por isso os
tempos variam entre execuções; fica entre ~10x e ~15x mais rápido que o tempo real **neste
desktop**. O texto saiu idêntico byte a byte nas duas execuções.

### No celular (2026-12-25)

POCO F5 Pro (23013PC75G, 12 GB de RAM, Android 15), a palestra do Maringoni de 15 min, com o mesmo
motor compilado para arm64 e rodado pelo `adb shell` — **fora do app**, sem o serviço em segundo plano.

| Threads | Tempo | Pico de RAM | Bateria | Temperatura |
|---|---|---|---|---|
| 4 | 118,8 s (~7,6x o tempo real) | 802 MiB | 85% → 84% | 36,2 °C → 38,0 °C |
| 6 | 212,2 s (~4,2x) | 802 MiB | 84% → 83% | 38,9 °C → 41,0 °C |

O texto saiu igual nas duas. A rodada de 6 threads começou com o aparelho mais quente, então parte
da diferença pode ser aquecimento; mesmo assim não há motivo para passar das 4 que o app já usa. O
celular estava no USB, carregando, e com outro app aberto. Aula de 90 min não foi medida.

### No Mac: GPU ou processador (2026-12-28)

Mac mini M2 Pro (10 núcleos, 32 GB, macOS 27.3), a palestra do Maringoni de 15 min, duas rodadas de cada, com
o Mac em uso por outros processos. O tempo é o da transcrição; a primeira rodada com Metal levou mais 6 s
para carregar.

| Motor | Tempo | Tempo de processador | Memória do processo |
|---|---|---|---|
| Metal | 11,2 s / 10,0 s | cerca de 2 s | 291 a 305 MB |
| Processador | 35,0 s / 34,2 s | cerca de 210 s | 445 MB |

As 2 317 palavras saíram iguais; só os tempos de alguns trechos mudaram. O app usa Metal: é mais de três
vezes mais rápido e deixa o processador livre durante uma chamada.

### No Linux: GPU ou processador (2026-12-28)

Ryzen 9 7900 (24 threads) e GeForce RTX 3070 Ti, a mesma palestra de 15 min, CLI de bancada:

| Motor | Tempo | Pico de RAM |
|---|---|---|
| Vulkan | 4,5 a 4,9 s | 370 MiB |
| Vulkan, na primeira vez | 19,3 s | 387 MiB |
| Processador (threads no padrão) | 28,3 / 29,8 s | 874 MiB |

- Na primeira vez a placa ainda prepara os programas dela; o driver guarda o resultado.
- O texto saiu igual, menos uma palavra ("a") em 2 317.
- 8 ou 12 threads não ganharam do padrão, que usa todas.
- No app, uma gravação de 30 min (duas faixas de 15) levou 9,7 s.
- **Sem placa, ou se ela falhar**, o motor segue no processador. Conferido sem driver, com o modelo sem
  caber na placa e com uma falha provocada no 5º bloco: os 16 blocos saíram nos três casos.
- Placas AMD e Intel, e placas integradas, não foram testadas.

### Leitura da qualidade

Não há transcrição de referência, então **não há WER**. Li os dois textos inteiros (2 387 e
2 130 palavras), mas **não ouvi o áudio**: os erros abaixo são os que dá para reconhecer pelo
contexto ou por conhecer o nome certo. Um erro que forma uma frase plausível passa despercebido
nessa leitura, então a taxa real de erro é maior do que a lista sugere.

**O que funciona bem**

- O raciocínio do palestrante dá para acompanhar do começo ao fim. A pontuação, os acentos e a
  divisão em frases são bons, e o vocabulário comum quase não tem erro. Exemplo (Maringoni, 0:02:00):
  "Ela demandou eletrificação do Estado, demandou estradas, demandou um investimento pesado em
  infraestrutura, mas ela demanda importações pesadas de máquinas e equipamentos".
- Datas, números e siglas comuns saem certos: "a partir de 1890 até 1920", "Geisel toma posse em
  março de 74", "Embrapa", "CNPq", "BNDES", "Anvisa", "CNPJ".
- Nenhum bloco truncado, nenhum trecho inventado ou repetido em loop.

**Onde erra: nomes próprios e termos técnicos**, justamente o que um estudante anota.

| Palestra | Transcrito | Provável | Observação |
|---|---|---|---|
| Maringoni | "o gás", "do gás no CPDOC" | Geisel | várias vezes; "Geisel" também aparece certo |
| Maringoni | "o Hélio Gás parece citar" | o Elio Gaspari cita | |
| Maringoni | "Reiseluz", "Resveloso" | Reis Velloso | também sai "Reis Veloso"; grafia inconsistente |
| Maringoni | "política de arroz salarial", "impõe o arroz salarial" | arrocho salarial | "arrocho" também aparece certo |
| Maringoni | "Eugênio Goudin" · "Moca, do Braz" · "da Filco" | Eugênio Gudin · Mooca, Brás · Philco | |
| Maringoni | "nobreza é oblige" | noblesse oblige | |
| Mayra | "Lazula", "Laszlo", "LASLO", "Lasdo", "Laslo", "Lázaro" | uma única marca | seis grafias para o mesmo nome |
| Mayra | "Shiley Price", "Chile Price" | Shirley Price | |
| Mayra | "Robert Serran" · "Paul Belach" · "Daniel Penuel" | Robert Tisserand · Paul Belaiche · Daniel Pénoël | autores de referência da área |
| Mayra | "carbono hipercrítico" · "cromaterapia" | CO₂ supercrítico · cromoterapia | |

Outros padrões:

- Hesitações ficam no texto ("o o o golpe", "da da da da empresa nacional", "e e e"), apesar do
  estilo "clean".
- Algumas frases saem truncadas ou emendadas. Exemplo (Maringoni, 0:12:26): "a ditadura cai por força
  de uma campanha democrática nossa, e a gente não percebia, acho eu, liberal do empresariado."
  Aparecem maiúsculas no meio da frase onde o modelo partiu um pedaço ("quanto mais ela desenvolve,
  Mas ela demanda").

### Veredito

**Serve para estudar como primeira versão, não como texto final.** Nas duas palestras dá para
entender e resumir o conteúdo sem reescrever metade: o grosso do texto está certo e legível, e os
erros se concentram em poucas palavras. O custo real está nos nomes de autores, marcas, lugares e
termos técnicos, que saem errados ou com grafias diferentes no mesmo texto. Quem for citar ou
pesquisar um nome precisa conferir no áudio (tocar o trecho) ou numa fonte. A busca também perde
força: procurar "Geisel" não acha os trechos onde saiu "gás".

Limites deste veredito:

- As duas são palestras de um falante só, com áudio de evento. Uma sala de aula gravada pelo
  celular do aluno (microfone longe, eco, perguntas da turma) ainda não foi testada e deve ser pior.
- Sem ouvir o áudio e sem referência não dá para quantificar; uma revisão humana de alguns
  minutos contra o áudio daria um número honesto.

Melhorias possíveis, ainda não feitas: um glossário por gravação (nomes que o usuário corrige uma
vez e o app sugere trocar no resto do texto) e remover repetições curtas ("o o o") na exibição,
mantendo o texto original intacto.
