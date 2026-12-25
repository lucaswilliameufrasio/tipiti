// The speech model and the licences shown in the app.
import { ENGINE_LICENSES } from './licenses.generated'

export const MODEL = {
  name: 'Cohere Transcribe 2 Nano',
  file: 'cohere-transcribe-2.0-nano-Q8_0.gguf',
  quant: 'Q8_0',
  url: 'https://huggingface.co/handy-computer/cohere-transcribe-2.0-nano-gguf/resolve/main/cohere-transcribe-2.0-nano-Q8_0.gguf',
  sha256: '2afb16bce03e75f2c25aefc3dbc0eaba8734a98a6ddb3bba50147d6b6fcbcd89',
  bytes: 527_797_280,
} as const

export type License = { name: string; what: string; license: string; url: string; text: string }

export const LICENSES: License[] = [
  {
    name: 'Cohere Transcribe 2 Nano',
    what: 'Pesos do modelo de fala, baixados no primeiro uso. O arquivo usado é a versão GGUF Q8_0 publicada pela handy-computer, uma quantização (modificação) dos pesos originais. Os pesos não vêm dentro do app.',
    license: 'Apache License 2.0',
    url: 'https://huggingface.co/CohereLabs/cohere-transcribe-2.0-nano',
    text: 'Pesos de Cohere Labs, licenciados sob a Apache License, Version 2.0: https://www.apache.org/licenses/LICENSE-2.0 . Distribuídos "COMO ESTÃO", sem garantias ou condições de qualquer tipo. "Cohere" é marca da Cohere; o Tipiti não é afiliado a ela.',
  },
  ...ENGINE_LICENSES,
]
