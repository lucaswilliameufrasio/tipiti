<img src="docs/marca/tipiti.svg" alt="Logo do Tipiti: losangos de palha trançada na forma comprida do cesto" width="96">

# Tipiti

Tipiti grava uma aula, palestra ou reunião presencial no celular e transcreve o áudio em português
no próprio aparelho. Não tem conta, nuvem nem telemetria: a internet só é usada uma vez, para baixar
o modelo de fala.

> Estado: MVP para Android, testado em emulador e num celular (POCO F5 Pro). Ainda não está em
> nenhuma loja, e o iOS não foi implementado. Veja [docs/progresso.md](docs/progresso.md).

## Como é

Prints do APK release rodando no emulador Android, com uma palestra de licença aberta
([fontes](docs/audio-de-teste.md)).

| Início | Gravando | Transcrevendo |
|---|---|---|
| ![Tela inicial com duas gravações transcritas e o botão Gravar](docs/prints/inicio.png) | ![Tela de gravação com cronômetro, tempo que ainda cabe no aparelho e o botão Parar e salvar](docs/prints/gravando.png) | ![Transcrição em andamento: barra de progresso, parte atual e o texto já pronto logo abaixo](docs/prints/transcrevendo.png) |

| Leitura | Modelo | Licenças |
|---|---|---|
| ![Leitura com marcação de tempo por trecho; o trecho que está tocando aparece destacado e o player com barra de arrastar embaixo](docs/prints/leitura.png) | ![Tela do modelo de fala: modelo pronto e verificado pelo SHA-256](docs/prints/modelo.png) | ![Tela Sobre e licenças com o texto da licença MIT do transcribe.cpp aberto](docs/prints/licencas.png) |

## Para que serve

- Gravar uma aula inteira (90 min ou mais) com a tela bloqueada e estudar pelo texto depois.
- Achar em que momento o professor falou de um assunto: buscar a palavra e tocar o trecho.
- Corrigir o que o modelo errou ouvindo o trecho, e exportar em TXT, Markdown ou legenda SRT.
- Registrar uma reunião presencial sem mandar a conversa para um serviço de terceiros.

## O que resolve

Transcrever uma aula costuma exigir mandar o áudio para a nuvem, criar conta ou pagar por minuto, e
o áudio de uma sala de aula ou reunião é de outras pessoas também. O Tipiti faz tudo no aparelho:

- a gravação roda como serviço em primeiro plano, aparece na notificação e sobrevive ao app ser
  fechado ou morto pelo sistema (perde no máximo alguns segundos);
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
  segundo plano, player e compartilhamento (Kotlin). iOS ainda não implementado.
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

Linux (em construção, só terminal; precisa de Rust, CMake, Clang e dos headers do PipeWire):

```sh
cd desktop
cargo run --release -- microfones
cargo run --release -- gravar                # microfone + som do computador, até Ctrl+C
cargo run --release -- transcrever <id> --modelo modelo.gguf
cargo run --release -- ler <id>
```

Motor no desktop (testes da camada C e CLI de bancada): ver [docs/motor.md](docs/motor.md).

Validação é local; não há CI hospedado.

## Licenças

O Tipiti é distribuído sob a licença [MIT](LICENSE).

O código de terceiros embutido (transcribe.cpp, ggml, miniz, Silero VAD) e a fonte JetBrains Mono
têm os textos de licença copiados em `src/domain/licenses.generated.ts` por
`scripts/gen-licenses.ts` e aparecem na tela Sobre. Os pesos do modelo (Apache 2.0) não vão no APK.
