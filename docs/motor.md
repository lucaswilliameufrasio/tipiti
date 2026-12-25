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
```

O `CMakeLists.txt` do transcribe.cpp usa `CMAKE_SOURCE_DIR` para achar os próprios headers; como
subprojeto isso falha, então `engine/CMakeLists.txt` acrescenta o include certo ao alvo
`transcribe` em vez de alterar o submódulo.

Android: NDK 27.0.12077973, `c++_static`, API 26, páginas de 16 KB. arm64 com
`armv8.2-a+dotprod+fp16`; x86_64 com `TRANSCRIBE_X86_CONSERVATIVE=ON` (o emulador).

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
