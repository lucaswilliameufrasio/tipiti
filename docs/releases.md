# Releases do Tipiti

O fluxo [Release](../.github/workflows/release.yml) roda quando chega uma tag como `v0.1.0`.
Um push comum em `master` não cria tag nem publica nada.

## Antes da primeira tag

Em **Settings → Secrets and variables → Actions**, configure estes secrets do repositório:

| Nome | Valor |
| --- | --- |
| `ANDROID_KEYSTORE_BASE64` | Keystore de distribuição em Base64, em uma linha |
| `ANDROID_STORE_PASSWORD` | Senha do keystore |
| `ANDROID_KEY_ALIAS` | Alias da chave de distribuição |
| `ANDROID_KEY_PASSWORD` | Senha dessa chave |

Guarde uma cópia segura da chave e das senhas fora do repositório. Use a mesma chave nas próximas
versões para permitir atualizações. O `debug.keystore` do projeto é público e só serve para testes.
O Android não instala o APK de distribuição sobre uma cópia assinada com a chave de debug.
**Antes de desinstalar uma cópia de teste, salve as gravações fora do app e confira a cópia.**

Restrinja a criação e a alteração das tags `v*` a quem publica. Se faltar algum secret, o fluxo
para antes das compilações. Somente a etapa de assinatura recebe os valores da chave e das senhas.

## Preparar uma versão

1. Atualize a versão em `desktop/Cargo.toml`, o `desktop/Cargo.lock` e `pkgver` em
   `packaging/arch/PKGBUILD`. Volte `pkgrel` para `1` ao mudar `pkgver`.
2. Rode `bash scripts/release-version.sh v0.1.0` com a versão pretendida. A tag precisa coincidir
   com o Cargo e o Arch. O Android recebe a mesma versão e o código
   `major × 1000000 + minor × 1000 + patch`. Minor e patch vão de 0 a 999. Use uma versão crescente.
3. Confira os testes locais e envie as mudanças na branch principal. Quando for publicar, crie uma
   tag anotada no commit conferido e envie **apenas essa tag**:

   ```sh
   git tag -a v0.1.0 -m "Tipiti 0.1.0"
   git push origin refs/tags/v0.1.0
   ```

Os quatro builds rodam em paralelo. Só o último job pode criar a release. Ele exige os quatro
pacotes e anexa `SHA256SUMS` com as notas geradas pelo GitHub. Se um build falhar, corrija a
causa antes de tentar novamente. Não mova uma tag já publicada.

## Downloads

- Arch Linux x86-64: `.pkg.tar.zst` para instalar com `pacman -U`.
- Linux x86-64: `.AppImage` compilado no Ubuntu 24.04. Requer AVX2, bibliotecas compatíveis do
  sistema, PipeWire e o carregador Vulkan. Dê permissão de execução com `chmod +x`.
- macOS 14.4 ou superior em Apple Silicon: abra o `.dmg` e arraste o Tipiti para Aplicativos.
  A assinatura é ad hoc, sem notarização. O macOS pode bloquear a abertura.
- Android: `.apk` assinado, com o motor para `arm64-v8a` e `x86_64`.

Para conferir os quatro arquivos juntos, rode `sha256sum -c SHA256SUMS` na pasta dos downloads
ou `shasum -a 256 -c SHA256SUMS` no Mac.
