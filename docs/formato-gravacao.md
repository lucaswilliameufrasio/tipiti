# Formato de uma gravação

Cada gravação é uma pasta em `filesDir/recordings/<id>/` (armazenamento privado do app; não vai
para backup, `allowBackup=false`). O id tem a forma `AAAAMMDD-HHMMSS-xxxx` e só aceita
`[A-Za-z0-9_-]{1,64}`; o lado nativo recusa qualquer caminho fora de `filesDir`.

```
recordings/20261224-220547-bcal/
  recording.json        {"version":1,"id":"…","title":"…","createdAt":<ms>}
  recording.lock        existe só enquanto o serviço grava
  mic-0000.pcm          16 kHz, mono, s16le, sem cabeçalho, 5 min por arquivo
  mic-0001.pcm
  transcript/
    plan.txt            divisão em blocos (ver abaixo)
    engine.json         versão do motor e do modelo usados
    block-0000.json     um arquivo por bloco transcrito
  edits.json            correções do usuário: {"<id do trecho>": "texto"}
```

## Áudio

- O serviço de gravação (`RecorderService`, foreground service do tipo `microphone`) grava em
  arquivos de 5 min. Os dados vão para o disco a cada segundo e passam por `fsync` a cada 5 s:
  um processo morto perde no máximo alguns segundos.
- `recording.lock` marca a gravação em curso. Se ele existe e nenhum serviço está gravando, a
  gravação foi interrompida; o áudio até ali continua válido e pode ser transcrito.
- Com menos de 64 MiB livres o serviço para sozinho, fecha os arquivos e avisa.
- O motor lê os arquivos em ordem e para no primeiro número que faltar. Um byte ímpar no fim
  (escrita cortada no meio de uma amostra) é ignorado.

## Transcrição

- `plan.txt`: `tipiti-plan 1`, `samples <N>` e uma linha `<início> <fim>` (em amostras) por bloco.
  Os blocos têm cerca de 60 s e são cortados na janela de 100 ms mais silenciosa dos últimos 8 s.
  Se o áudio mudar (uma gravação interrompida que depois recebeu mais áudio, por exemplo), o plano
  muda e os blocos antigos são descartados.
- `block-NNNN.json`: `{"version":1,"index","startMs","endMs","status","text","segments":[…]}`.
  `status` é `ok`, `truncated` (o modelo bateu no limite de 512 tokens num pedaço e pode faltar
  texto) ou `silence` (bloco digitalmente silencioso, não passa pelo modelo). Cada segmento traz
  `t0`, `t1`, `text` e `words: [[t0, t1, "palavra"], …]`, com tempos em ms desde o início da gravação.
- Cada bloco é escrito num arquivo temporário, `fsync` e `rename`. Cancelar ou matar o processo
  perde só o bloco em decodificação; continuar pula os blocos prontos.
- O motor nunca escreve nos arquivos `.pcm`.

## Correções

`edits.json` guarda o texto corrigido por trecho; a chave é o início do trecho em ms. Corrigir de
volta para o texto original (ou deixar vazio) remove a correção. O texto do modelo continua em
`transcript/` e nunca é alterado.
