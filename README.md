<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="brand/logo/orla-lockup-dark.svg">
    <img src="brand/logo/orla-lockup-light.svg" width="260" alt="Orla">
  </picture>
</p>

<p align="center"><b>A web, do seu jeito, sem ninguém olhando.</b></p>

O Orla é um navegador leve e de código aberto, com privacidade ligada por padrão. Ele usa o motor que já vem no sistema (WebView2 no Windows), então o instalador fica pequeno e gasta pouca memória.

## Baixar

**[Baixar o Orla para Windows](https://github.com/daniel41219/orla/releases/latest)** (Windows 10 ou 11, 64 bits). Abra o arquivo `Orla_…_x64-setup.exe` e siga os passos.

O instalador ainda não tem assinatura digital paga, então o Windows pode mostrar "O Windows protegeu o seu PC". Se você baixou desta página, clique em **Mais informações** e em **Executar assim mesmo**.

## O que já funciona

- Abas, aba privada, reabrir aba fechada e voltar com as abas da última vez
- Busca no Google (dá para trocar) e endereço que se completa pelo histórico
- Favoritos com pastas: criar, editar, arrastar e apagar. Lista de Leitura e histórico com busca
- Downloads com lista própria, salvar página no PC e instalar um site como app
- Leitor de PDF para estudar: caneta, marca-texto, borracha, linha reta, notas, folha de rascunho, busca, sumário, modo noturno e texto lido em voz alta. As anotações se salvam sozinhas no PC, e dá para baixar o PDF com elas
- Caneta em qualquer site (Ctrl+Shift+E), com a pressão da mesa digitalizadora. Os desenhos de cada página ficam guardados
- Extensões da Chrome Web Store ou de uma pasta, mostrando o que cada uma pede antes de instalar. O WebView2 não aceita todas
- Botão da conta Google: o login é feito na página do próprio Google, e o Orla guarda só o endereço da foto
- Bloqueio de rastreadores e anúncios com o [adblock-rust](https://github.com/brave/adblock-rust), prevenção de rastreamento do WebView2 e sinal Global Privacy Control
- SmartScreen da Microsoft ligado contra sites falsos e downloads perigosos
- Importação de favoritos, histórico e ícones do Brave
- Senhas: importa o arquivo CSV do Brave, Chrome ou Edge e guarda tudo cifrado pela conta do Windows. Uma chave aparece na barra nos sites com senha, e elas só são preenchidas quando você pede. O WebView2 oferece guardar as senhas novas
- Pode ser o navegador padrão do Windows (Configurações > Geral)
- Tema claro e escuro, e fundo da página inicial com foto
- As páginas abertas nas abas não têm acesso a nenhum comando do app

Atalhos: Ctrl+T, Ctrl+W, Ctrl+Shift+T, Ctrl+Shift+N, Ctrl+L, Ctrl+D, Ctrl+H, Ctrl+J, Ctrl+S, Ctrl+P, Ctrl+O (abrir PDF), Ctrl+Shift+E (caneta), Ctrl+Tab, Ctrl+1 a 9.

## Rodar

Precisa de [Node.js](https://nodejs.org), [Rust](https://rustup.rs) e, no Windows, das ferramentas de build do Visual Studio (C++).

```powershell
npm install
npm run dev
```

Para gerar o instalador:

```powershell
./scripts/build-windows.ps1
```

> **Windows:** se a pasta do projeto tiver um caminho muito longo, a compilação falha com `LNK1104`. Use uma pasta curta (como `C:\dev\orla`) ou defina `$env:CARGO_TARGET_DIR = "C:\orla-build"`.

Para um bloqueio mais completo, baixe as listas EasyList e EasyPrivacy antes de compilar:

```powershell
./scripts/update-lists.ps1
```

## Estrutura

```
brand/            identidade visual (logos, cores, tom de voz)
ui/               interface: barra, abas, barra lateral, página inicial e Configurações
ui/estudo/        leitor de PDF (pdf.*) e caneta (ink.js, page.js). Em lib/ ficam o PDF.js e o pdf-lib
src-tauri/src/
  main.rs         janela, abas e navegação
  blocker.rs      bloqueador de rastreadores (WebView2)
  library.rs      favoritos, histórico e importação do Brave
  passwords.rs    senhas importadas: cofre, importação e preenchimento
  engine.rs       ligação com o WebView2 (atalhos, ícones, tela cheia)
  extensions.rs   baixar e conferir extensões
  study.rs        leitor de PDF, anotações e caneta nos sites
  apps.rs         instalar site como app
  settings.rs     configurações
src-tauri/lists/  listas de bloqueio
```

## Próximos passos

- Versões para Linux e macOS

## Licença

O leitor usa o [PDF.js](https://github.com/mozilla/pdf.js) (Apache-2.0) e o [pdf-lib](https://github.com/Hopding/pdf-lib) (MIT), com as licenças em `ui/estudo/lib/`.

O código está sob a licença [MPL-2.0](https://www.mozilla.org/MPL/2.0/). O nome Orla e seus logos não estão incluídos nessa licença: forks devem usar outro nome e outro logo. Veja [brand/BRAND.md](brand/BRAND.md).
