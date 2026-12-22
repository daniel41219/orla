<p align="center">
  <img src="logo/orla-icon.svg" width="128" alt="Ícone do Orla">
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="logo/orla-wordmark-dark.svg">
    <img src="logo/orla-wordmark-light.svg" width="180" alt="orla">
  </picture>
</p>

<p align="center"><b>A web, do seu jeito, sem ninguém olhando.</b></p>

---

# Identidade da marca Orla

Este guia define como o Orla se apresenta: nome, conceito, logo, cores, tipografia e tom de voz. Vale para o app, o site, o README, as redes e qualquer material de quem contribui com o projeto.

## 1. Nome

**Orla** é a faixa onde a terra encontra o mar. É um lugar aberto, claro e calmo, e ao mesmo tempo um limite: até aqui vem a onda, daqui pra cá é seu.

É isso que um navegador faz. Ele fica na borda entre você e a internet, deixa você ver o mar inteiro e não deixa a maré levar o que é seu.

- Curto (4 letras), fácil de falar em português, inglês e espanhol.
- Escreve-se **Orla**, com O maiúsculo em texto corrido. O logotipo usa **orla**, tudo minúsculo.
- Nunca: ORLA, Orla Browser (em texto corrido use "o navegador Orla"), Orl@.

> **Antes de lançar:** confira se o nome está livre no INPI (classe 9, software), no GitHub, nas lojas de apps e no domínio (`orla.app`, `orlabrowser.com`, `getorla.com`). Se estiver ocupado, o conceito continua valendo com alternativas como **Maré**, **Raso** ou **Cais**.

## 2. Essência

**Promessa:** um navegador que respeita você por padrão, não por configuração.

### Três pilares

| Pilar | O que significa na prática |
| --- | --- |
| **Privado por padrão** | Bloqueio de rastreadores e fingerprinting já vem ligado. Sem telemetria escondida. Nada sai da máquina sem você saber. |
| **Leve** | Abre rápido, gasta pouca memória, cuida da bateria. Cada recurso precisa justificar o peso que tem. |
| **Calmo** | Interface limpa, poucas decisões, nada piscando. A página é a estrela, o navegador some. |

### Personalidade

O Orla é **sereno, honesto e cuidadoso**. Pense num salva-vidas tranquilo: está sempre atento, mas não fica gritando. Explica sem jargão e não assusta para vender segurança.

| Somos | Não somos |
| --- | --- |
| Claros | Técnicos demais |
| Confiáveis | Paranoicos |
| Gentis | Infantis |
| Diretos | Frios |
| Abertos (código aberto) | Misteriosos |

## 3. Logo

### Símbolo

Um sol se pondo no horizonte, dentro do formato de ícone de app. O sol é a página que você visita. A linha do horizonte é a borda que o Orla protege. Os reflexos na água lembram que o que acontece no navegador fica nele.

| Arquivo | Uso |
| --- | --- |
| [`logo/orla-icon.svg`](logo/orla-icon.svg) | Ícone do app, lojas, avatar do GitHub, redes sociais |
| [`logo/orla-symbol.svg`](logo/orla-symbol.svg) | Versão em uma cor (herda `currentColor`): favicon, barras de ferramentas, marca d'água |
| [`logo/orla-wordmark-light.svg`](logo/orla-wordmark-light.svg) | Nome em fundo claro |
| [`logo/orla-wordmark-dark.svg`](logo/orla-wordmark-dark.svg) | Nome em fundo escuro |
| [`logo/orla-lockup-light.svg`](logo/orla-lockup-light.svg) | Ícone + nome em fundo claro (cabeçalho do site, README) |
| [`logo/orla-lockup-dark.svg`](logo/orla-lockup-dark.svg) | Ícone + nome em fundo escuro |

### Logotipo

O nome **orla** é desenhado com traço geométrico de espessura única e pontas arredondadas. O "o" e o "a" usam o mesmo círculo do símbolo, o que liga o nome ao ícone. O logotipo está em vetor puro, sem depender de fonte instalada.

### Regras

- **Área de respiro:** em volta do logo, deixe livre pelo menos a altura do "o" do logotipo.
- **Tamanho mínimo:** ícone a 16 px (use `orla-symbol.svg` abaixo de 24 px), logotipo a 64 px de largura.
- **Fundos:** ícone colorido em qualquer fundo. Logotipo claro só em fundo claro e escuro só em fundo escuro.

### Não faça

- Não mude as cores do ícone nem troque o gradiente.
- Não estique, gire ou incline o logo.
- Não coloque sombra, contorno ou brilho no logotipo.
- Não troque o logotipo por texto digitado numa fonte qualquer.
- Não use o sol coral sozinho como logo (ele só funciona com o horizonte).

### No README do repositório

Para trocar o logo automaticamente no tema escuro do GitHub:

```html
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="brand/logo/orla-lockup-dark.svg">
  <img src="brand/logo/orla-lockup-light.svg" width="260" alt="Orla">
</picture>
```

## 4. Cores

A paleta sai do próprio símbolo: céu, sol e mar. O **branco** domina, o **Céu** guia as ações e o **Coral** aparece pouco, só quando algo importa.

| Nome | Hex | Papel |
| --- | --- | --- |
| Céu | `#2F6BFF` | Cor principal: links, botões, foco, seleção |
| Céu claro | `#A9D0FF` | Fundos de destaque, fim do gradiente |
| Mar | `#0B2A6B` | Títulos em fundo claro, superfícies escuras |
| Mar profundo | `#05122E` | Fundo do tema escuro |
| Coral | `#FF4D3D` | Acento único: escudo de privacidade, alerta, CTA de download |
| Coral claro | `#FF8A5C` | Coral no tema escuro, início do gradiente do sol |
| Tinta | `#0B0B0F` | Texto principal no tema claro |
| Cinza 500 | `#6E6E7A` | Texto secundário |
| Cinza 200 | `#E4E4EA` | Bordas, divisórias |
| Cinza 100 | `#F3F3F6` | Barras, superfícies |
| Branco | `#FFFFFF` | Fundo do tema claro |

**Proporção sugerida:** 70% neutros, 20% Céu/Mar, até 10% Coral.

O coral é um sinal. Se tudo for coral, nada é importante. Use-o para "o Orla bloqueou 14 rastreadores", não para enfeitar.

Todos os tokens (cores, fontes, raios, espaços, tema escuro) estão prontos em [`tokens/tokens.css`](tokens/tokens.css).

## 5. Tipografia

| Uso | Fonte | Peso |
| --- | --- | --- |
| Títulos e marca | [Inter Tight](https://fonts.google.com/specimen/Inter+Tight) | 600 |
| Interface e texto | [Inter](https://fonts.google.com/specimen/Inter) | 400 e 500 |
| Código e URLs | [JetBrains Mono](https://fonts.google.com/specimen/JetBrains+Mono) | 400 |

Todas são gratuitas e de licença aberta (SIL OFL), então podem ir junto com o navegador.

> **Sobre o "estilo Apple":** a SF Pro, fonte da Apple, só pode ser usada em apps para plataformas da Apple. Inter tem o mesmo espírito (limpa, neutra, ótima em telas pequenas) e pode ser usada em qualquer lugar.

**Escala:** 12 · 13 · 15 · 17 · 20 · 24 · 32 · 44 · 56 px. Texto de interface em 13–15 px, títulos com entrelinha 1.1, texto corrido com 1.5.

## 6. Forma e interface

- **Cantos arredondados** em tudo: 8 px em botões, 12 px em cartões e campos, 20 px em painéis. O ícone segue a proporção de 22,5% do lado.
- **Espaço generoso:** grade de 4 px. Na dúvida, mais espaço.
- **Superfícies leves:** fundos sólidos ou levemente translúcidos com desfoque na barra de abas. Sem sombras pesadas.
- **Ícones de linha** com traço de 1,5 px e pontas arredondadas, combinando com o logotipo. Sugestão: [Lucide](https://lucide.dev) (licença ISC).
- **Movimento curto e suave:** 140–240 ms, com a curva `cubic-bezier(.2,.8,.2,1)`. Animações desligam quando o sistema pede movimento reduzido.

## 7. Tom de voz

Falamos como alguém que entende de segurança e explica para um amigo, com calma, frases curtas e sem medo.

### Princípios

1. **Clareza antes de tudo.** "Rastreadores bloqueados", não "Mitigação de vetores de tracking".
2. **Tranquilizar, não assustar.** Mostre o que foi protegido, não o tamanho da ameaça.
3. **Honestidade total.** Se algo não é privado, diga. Se coletamos algum dado, explique qual e por quê.
4. **Você no controle.** Dê a escolha, explique a consequência, respeite a decisão.

### Exemplos

| Situação | Assim sim | Assim não |
| --- | --- | --- |
| Rastreadores bloqueados | "14 rastreadores bloqueados nesta página." | "ALERTA! 14 ameaças detectadas!!" |
| Site sem HTTPS | "Esta conexão não é segura. Evite digitar senhas aqui." | "Erro SSL_PROTOCOL_ERROR." |
| Primeira abertura | "Bem-vindo ao Orla. A proteção já está ligada, é só navegar." | "Configure suas 37 opções de privacidade." |
| Atualização | "Tem uma versão nova. Ela fecha uma falha de segurança." | "Update disponível. Reinicie." |
| Pedido de permissão | "Este site quer usar sua câmera. Permitir só agora?" | "Conceder acesso ao dispositivo de mídia?" |

### Palavras da casa

- **Usamos:** proteger, bloquear, privado, seu, leve, rápido, claro, aberto.
- **Evitamos:** hacker, ameaça, invasão, militar, blindado, 100% seguro, impenetrável.

Nenhum navegador é 100% seguro, então nunca prometa isso.

## 8. Frases de apresentação

- **Uma linha:** A web, do seu jeito, sem ninguém olhando.
- **Descrição curta (GitHub, lojas):** Navegador leve e de código aberto, com privacidade ligada por padrão.
- **Parágrafo:** O Orla é um navegador gratuito e de código aberto feito para quem quer navegar sem ser rastreado. Ele bloqueia rastreadores e anúncios invasivos desde o primeiro clique, gasta pouca memória e tem uma interface limpa, que deixa o conteúdo em primeiro plano. Sem conta obrigatória e sem telemetria escondida.

## 9. Estrutura desta pasta

```
brand/
├── BRAND.md                 ← este guia
├── logo/
│   ├── orla-icon.svg        ← ícone do app (colorido)
│   ├── orla-symbol.svg      ← símbolo em uma cor
│   ├── orla-wordmark-light.svg
│   ├── orla-wordmark-dark.svg
│   ├── orla-lockup-light.svg
│   └── orla-lockup-dark.svg
└── tokens/
    └── tokens.css           ← cores, fontes, raios, espaços
```

## Licença da marca

O código do Orla pode ser aberto, mas o nome e o logo são a identidade do projeto. Sugestão para o README: *"O código está sob a licença [MPL-2.0 / GPL-3.0 / MIT]. O nome Orla e seus logos não estão incluídos nessa licença. Forks devem usar outro nome e outro logo."* É o que projetos como Firefox e Brave fazem para evitar versões falsas com o mesmo nome.
