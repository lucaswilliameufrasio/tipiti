# Áudio usado nos testes de engenharia

Nenhum desses arquivos está no repositório. Os cortes das duas palestras do archive.org foram
fornecidos para uso local e não devem ser versionados nem redistribuídos. Para repetir: baixar, extrair o áudio com
`ffmpeg -i X.webm -vn -ac 1 -ar 16000 -c:a pcm_s16le X.wav` e seguir [motor.md](motor.md).

| Uso | Gravação | Duração | Licença | Fonte |
|---|---|---|---|---|
| Arquivo longo (medida, cancelar e retomar) | "Palestra Patrimônio Científico de São Carlos", Prof. Marcelo Adorna Fernandes (UFSCar), Museu da Ciência Mário Tolentino, 30/04/2015 | 62 min 50 s | CC BY 3.0 | https://commons.wikimedia.org/wiki/File:Palestra_Patrim%C3%B4nio_Cient%C3%ADfico_de_S%C3%A3o_Carlos.webm |
| Medida com 4 threads; 8 min injetados no app do emulador | "Seminário Pós-Verdade – Conferência de abertura: Pós-Verdade", Oswaldo Giacoia Jr. (IFCH-Unicamp) | 32 min 45 s | CC BY 3.0 | https://commons.wikimedia.org/wiki/File:Semin%C3%A1rio_P%C3%B3s-Verdade_-_Confer%C3%AAncia_de_abertura-_P%C3%B3s-Verdade_-_Oswaldo_Giacoia_Jr..webm |
| Qualidade em palestra real (15 min, minutos 10 a 25) | Palestra do prof. Gilberto Maringoni, Jornadas 2017 | 15 min | CC BY-NC-ND 3.0 | https://archive.org/details/Jornadas2017Maringoni |
| Qualidade em palestra real (15 min, minutos 10 a 25) | Palestra de Mayra Corrêa e Castro no IBRA | 15 min | CC0 | https://archive.org/details/MayraCCastroPalestraIBRA |
| Primeiro teste | Fala sintética (espeak) sobre juros compostos | 14 s | gerada localmente | `~/scratch/pt-br-16k.wav` |

A licença foi lida do campo `LicenseShortName` da API do Commons; os dois arquivos vieram do
YouTube do autor com licença CC BY. Foi usada a cópia de 240p (VP9) servida pelo Commons, cujo
áudio é recodificado. A atribuição deve citar o palestrante e o canal de origem indicados em cada página.

## O que essas gravações dizem, e o que não dizem

São palestras de um só falante, com microfone de palco. Uma leitura por amostragem do texto mostra
pontuação e acentuação boas e erros pontuais de palavra (por exemplo "contra o positivismo, que
permanece **ao resto do** fenômeno" onde o original diz "que permanece no fenômeno"). Isso é uma
impressão de engenharia, não uma medida de WER: não havia transcrição de referência.

As duas palestras reais do archive.org foram avaliadas em [motor.md](motor.md#áudio-real-de-palestra-2026-12-24):
serve para estudar como primeira versão; nomes próprios e termos técnicos precisam ser conferidos.
Uma aula gravada pelo celular de um aluno, numa sala, continua sem teste.
