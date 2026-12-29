# Formato de uma gravação

Cada gravação é uma pasta em `filesDir/recordings/<id>/` (armazenamento privado do app; não vai
para backup, `allowBackup=false`). No iOS é `Application Support/tipiti/recordings/<id>/`, também fora
do backup. O id tem a forma `AAAAMMDD-HHMMSS-xxxx` e só aceita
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

No Linux a pasta fica em `$XDG_DATA_HOME/tipiti/recordings/` (ou `$TIPITI_HOME/recordings/`) e pode
ter uma segunda faixa, o som do computador:

```
  sys-0000.pcm          mesmo formato e mesma duração de mic-NNNN.pcm
  transcript-sys/       plan.txt, engine.json e blocos dessa faixa
```

- A amostra N das duas faixas é o mesmo instante. Se um aparelho começa tarde, trava ou não manda
  nada, o tempo que falta vira silêncio.
- A leitura junta os trechos das duas faixas por ordem de início: `mic` é "Eu", `sys` é "Os outros".
- Quem grava mantém uma trava (`flock`) em `recording.lock`; sem ela, a gravação foi interrompida.

## Áudio

- O serviço de gravação (`RecorderService`, foreground service do tipo `microphone`) grava em
  arquivos de 5 min. Os dados vão para o disco a cada segundo e passam por `fsync` a cada 5 s:
  um processo morto perde no máximo alguns segundos.
- `recording.lock` marca a gravação em curso. Se ele existe e nenhum serviço está gravando, a
  gravação foi interrompida; o áudio até ali continua válido e pode ser transcrito.
- Com menos de 64 MiB livres o serviço para sozinho, fecha os arquivos e avisa.
- O motor lê os arquivos em ordem e para no primeiro número que faltar. Um byte ímpar no fim
  (escrita cortada no meio de uma amostra) é ignorado.

### Áudio compactado (só no computador)

Quando as duas faixas terminam de ser transcritas, cada `mic-NNNN.pcm` e `sys-NNNN.pcm` vira um `.flac` de
mesmo nome: as mesmas amostras, em cerca de 60% do espaço. Gravações antigas só mudam a pedido, pelo botão
"Compactar" ou por `tipiti compactar [id]`.

- O `.flac` é escrito como `.flac.part`, vai para o disco, é lido de volta e comparado com o original. Só
  então ganha o nome final, e só depois o `.pcm` é apagado.
- Se os dois existem (o app parou no meio), vale o `.pcm`, e a próxima compactação refaz o `.flac`.
- É um FLAC comum, 16 kHz mono 16 bits, com blocos de 4096 amostras e um índice (`SEEKTABLE`) com todos os
  blocos. O player decodifica só o bloco que precisa, e recusa um arquivo sem esse índice.
- O motor só lê `.pcm`. Para transcrever de novo, apague `transcript/` (e `transcript-sys/`): o app
  descompacta antes e compacta depois.
- Um processo por vez mexe em cada gravação, com uma trava (`flock`) na própria pasta.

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
- Palavras que o modelo coloca sobre silêncio digital são descartadas (motor 0.1.1): ele às vezes
  inventa uma frase ali, e a faixa do computador fica muda boa parte de uma chamada.
- O motor nunca escreve nos arquivos `.pcm`.

## Correções

`edits.json` guarda o texto corrigido por trecho; a chave é o início do trecho em ms, com
`sys-` na frente quando o trecho é da faixa do computador (`"sys-23050"`). Corrigir de
volta para o texto original (ou deixar vazio) remove a correção. O texto do modelo continua em
`transcript/` e nunca é alterado.
