<img src="docs/marca/tipiti.svg" alt="Logo do Tipiti: losangos de palha trançada na forma comprida do cesto" width="96">

# Tipiti

Tipiti grava uma aula, palestra ou reunião e transcreve o áudio em português no próprio aparelho: no
celular (Android ou iPhone) ou no computador (Linux ou macOS), onde também grava o som das chamadas.
Não tem conta, nuvem nem telemetria: a internet só é usada uma vez, para baixar o modelo de fala.

> Estado: MVP para Android, testado em emulador e num celular (POCO F5 Pro), e versão para Linux com
> pacote para Arch, testada com som simulado e ainda sem chamada real. A versão para macOS gravou e
> transcreveu uma chamada de verdade, com fone. A versão para iOS funciona no simulador e ainda não
> rodou num iPhone. Não está em nenhuma loja. Veja [docs/progresso.md](docs/progresso.md).

## Como é

Prints do APK release rodando no emulador Android, com uma palestra de licença aberta
([fontes](docs/audio-de-teste.md)).

| Início | Gravando | Transcrevendo |
|---|---|---|
| ![Tela inicial com duas gravações transcritas e o botão Gravar](docs/prints/inicio.png) | ![Tela de gravação com cronômetro, tempo que ainda cabe no aparelho e o botão Parar e salvar](docs/prints/gravando.png) | ![Transcrição em andamento: barra de progresso, parte atual e o texto já pronto logo abaixo](docs/prints/transcrevendo.png) |

| Leitura | Modelo | Licenças |
|---|---|---|
| ![Leitura com marcação de tempo por trecho; o trecho que está tocando aparece destacado e o player com barra de arrastar embaixo](docs/prints/leitura.png) | ![Tela do modelo de fala: modelo pronto e verificado pelo SHA-256](docs/prints/modelo.png) | ![Tela Sobre e licenças com o texto da licença MIT do transcribe.cpp aberto](docs/prints/licencas.png) |

No iOS (simulador do iPhone 17, build release, mesmas palestras):

| Início | Transcrevendo | Leitura |
|---|---|---|
| ![Tela inicial no iPhone com quatro gravações e o botão Gravar](docs/prints/ios-inicio.png) | ![Transcrição em andamento no iPhone, com a parte atual e o texto já pronto](docs/prints/ios-transcrevendo.png) | ![Leitura no iPhone com o trecho que está tocando destacado](docs/prints/ios-leitura.png) |

No Linux, o microfone ("Eu") e o som do computador ("Os outros") ficam em faixas separadas. Prints do
app com gravações fictícias:

![Início no Linux: lista de gravações com o estado de cada uma e, ao lado, o painel para começar uma nova](docs/prints/linux-inicio.png)

![Gravação no Linux: duas ondas ao vivo, uma para o microfone e outra para o som do computador, com cronômetro, Pausar e Parar e salvar](docs/prints/linux-gravando.png)

![Leitura no Linux: texto com horário e quem fala, busca com a lista de ocorrências e player embaixo](docs/prints/linux-leitura.png)

## Para que serve

- Gravar uma aula inteira (90 min ou mais) com a tela bloqueada e estudar pelo texto depois.
- Achar em que momento o professor falou de um assunto: buscar a palavra e tocar o trecho.
- Corrigir o que o modelo errou ouvindo o trecho, e exportar em TXT, Markdown ou legenda SRT.
- Registrar uma reunião presencial sem mandar a conversa para um serviço de terceiros.
- No computador, gravar uma chamada e ler depois quem disse o quê: você ou os outros.

## O que resolve

Transcrever uma aula costuma exigir mandar o áudio para a nuvem, criar conta ou pagar por minuto, e
o áudio de uma sala de aula ou reunião é de outras pessoas também. O Tipiti faz tudo no aparelho:

- a gravação continua com a tela bloqueada, e o áudio já gravado sobrevive ao app ser fechado ou
  morto pelo sistema (perde no máximo alguns segundos);
- a transcrição roda depois, no aparelho, com progresso, e pode ser cancelada e retomada de onde
  parou; uma falha nunca apaga o áudio;
- cada palavra tem tempo: tocar num trecho toca o áudio daquele ponto, e arrastar a barra do áudio
  leva o texto junto;
- antes da primeira gravação o app lembra de pedir consentimento a quem vai ser gravado.

## Por que esse nome

Tipiti é o cesto trançado de palha, de origem indígena, usado para espremer a massa da mandioca e
separar o tucupi. O app faz algo parecido com o áudio: espreme a gravação e sobra o texto.

## Como funciona

- **App:** [NitroUI](https://github.com/margelo/nitro-ui) 0.8.0, criado com `create-nitro-ui`. Telas
  em `src/screens`, regras puras (trechos, busca, exportação, estados) em `src/domain` com testes.
- **Módulo nativo** `Modules/Tipiti`: gravação, download e importação do modelo, transcrição em
  segundo plano, player e compartilhamento, em Kotlin (Android) e Swift (iOS).
- **Computador** (`desktop/`): Rust com [Rune](https://github.com/anomalyco/rune) para as telas; o som
  vem do PipeWire no Linux e do Core Audio no macOS. Mesmo motor, mesmo formato de gravação e mesmas
  regras de texto do celular.
- **Motor:** Cohere Transcribe 2 Nano (Q8_0, 528 MB, Apache 2.0) via
  [transcribe.cpp](https://github.com/handy-computer/transcribe.cpp) fixado por commit, com uma camada
  C própria que divide o áudio em blocos e salva cada bloco pronto. Detalhes em
  [docs/motor.md](docs/motor.md) e [docs/formato-gravacao.md](docs/formato-gravacao.md).

## Desenvolvimento

Requisitos: Bun, JDK 17, Android SDK + NDK 27.0.12077973, CMake e Ninja.

```sh
git submodule update --init
bun install
scripts/build-engine-android.sh            # libtipiti_jni.so (arm64-v8a, x86_64)
bun run check                              # lint, typecheck, testes, licenças
JAVA_HOME=… ANDROID_HOME=… bun run android --build-only --release
```

Computador (Linux ou macOS). No Linux, além do Rust e do CMake, precisa de `glslc` e dos cabeçalhos do
PipeWire, do Vulkan e do SPIR-V:

```sh
cd desktop
cargo run --release                          # abre a janela
cargo run --release -- microfones            # ou pelo terminal
cargo run --release -- saidas                # saídas de som, para gravar --saida <nome>
cargo run --release -- gravar                # microfone + som do computador, até Ctrl+C
cargo run --release -- transcrever <id> --modelo modelo.gguf
cargo run --release -- ler <id>
cargo run --release -- compactar             # áudio já transcrito em FLAC, sem perda
cargo test && cargo clippy --all-targets
cargo run -- --scene leitura --snap tela.png --settle   # print de uma tela, sem abrir janela
```

No macOS (14.4 ou mais novo, com Xcode, Rust e CMake), `scripts/build-macos-app.sh` monta o
`build/macos/Tipiti.app`. Na primeira gravação o sistema pergunta pelo microfone e pelo som do
computador; sem um certificado em `TIPITI_SIGN_IDENTITY`, ele pergunta de novo a cada compilação.

Motor no desktop (testes da camada C e CLI de bancada): ver [docs/motor.md](docs/motor.md).

Os checks do dia a dia rodam localmente. Ao enviar uma tag `vX.Y.Z`, o GitHub Actions prepara o
pacote do Arch, o AppImage, o DMG para Apple Silicon, o APK e as somas SHA-256.
Veja [como preparar uma release](docs/releases.md), inclusive a assinatura do Android.

## Licenças

O Tipiti é distribuído sob a licença [MIT](LICENSE).

O código de terceiros embutido (transcribe.cpp, ggml, miniz, Silero VAD) e a fonte JetBrains Mono
têm os textos de licença copiados em `src/domain/licenses.generated.ts` por
`scripts/gen-licenses.ts` e aparecem na tela Sobre. Os pesos do modelo (Apache 2.0) não vão no APK.
A versão para computador também leva a fonte Adwaita Sans (OFL, texto em `desktop/assets`).
