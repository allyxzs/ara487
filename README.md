<p align="center">
  <img src="assets/demo.gif" alt="ARA 487 Bateria em ação: dois frascos de vidro de pilha voltaica na bancada de madeira, bolhas subindo no líquido, placas de cobre e zinco e a agulha do voltímetro assentando em 11,482 V" width="820">
</p>

<p align="center">
  <img src="assets/logo.svg" alt="Logo do ARA 487 — Bateria: frasco de vidro com placas de cobre e zinco e rótulo manuscrito BAT0 78,0%, ligado por fios a um voltímetro analógico de latão" width="440">
</p>

<h1 align="center">ARA 487 · Bateria</h1>

<p align="center"><em>Saúde da bateria, lida no frasco.</em></p>

O **Bateria** é um laboratório **local** de **saúde da bateria** do seu
notebook. Ele lê o `/sys/class/power_supply` do Linux (somente leitura)
e mostra, para cada bateria: **carga**, **saúde e desgaste**
(`charge_full / charge_full_design`), **ciclos**, **tensão**, **corrente**,
**potência**, **temperatura** e **estimativas de tempo** restante ou até
encher — com diagnósticos curtos e uma **nota de 0 a 100** por frasco.

Ele **nunca manda nada para a nuvem**: não há rede, não há conta, não há
telemetria. O histórico é um arquivo TSV na sua máquina, e o laboratório
web escuta só em `127.0.0.1:4870`. Roda em **Rust, só com a stdlib** —
zero crates externas.

<p align="center">
  <img src="assets/print.png" alt="Bancada do Bateria: frasco BAT0 com 78,0% descarregando, frasco BAT1 com 64,0% carregando, voltímetro marcando 11,482 V e caderno com saúde 83,3%, 412 ciclos e nota 76/100" width="820">
</p>

## O que ele mede

| Medida | De onde vem | O que significa |
|---|---|---|
| carga % | `charge_now / charge_full` (ou energia, ou `capacity`) | quanto suco ainda há no frasco |
| saúde % | `charge_full / charge_full_design` | quanto da capacidade de fábrica ainda existe |
| desgaste % | `100 − saúde` | o que o tempo já levou |
| ciclos | `cycle_count` | quantas vidas de carga/descarga já passaram |
| tensão / corrente | `voltage_now`, `current_now` | o pulso elétrico do momento |
| potência W | `power_now`, ou tensão × corrente | o ritmo do consumo (ou da recarga) |
| tempo estimado | carga ÷ corrente (ou energia ÷ potência) | projeção pelo ritmo atual — não é promessa |
| nota /100 | 70% da saúde + 30% de um termo de ciclos | resumo honesto do frasco |

Nem toda bateria expõe todos os arquivos do sysfs. Quando falta
`charge_*`, o Bateria usa o par em energia (`energy_*`, em µWh); quando
falta a capacidade de projeto, ele admite que a saúde **não é calculável**
em vez de chutar um número. Adaptadores de tomada (`type=Mains`) não são
bateria e ficam fora da bancada.

## A demonstração

`ara487 demo` usa dois frascos de exemplo embutidos — determinísticos,
iguais em qualquer máquina e dentro de qualquer clone, **sem ler `/sys`**:

```
ARA 487 · Bateria — demonstração (dados de exemplo embutidos)
fonte: exemplo determinístico embutido — não lê /sys
baterias: 2 · nota geral: 82/100

[BAT0] Li-ion · Descarregando
  frasco: ARA Labs Pilha-4610
  carga: 78,0% (2.997 de 3.842 mAh)
  saúde: 83,3% (3.842 de 4.610 mAh de projeto) · desgaste: 16,7%
  ciclos: 412 · tensão: 11,482 V · corrente: 1,240 A · potência: 14,24 W · temperatura: 31,4 °C
  tempo estimado restante: 2h25
  nota: 76/100
  !  saúde de 83,3% — desgaste visível, acompanhe no histórico
  ·  412 ciclos acumulados

[BAT1] Li-ion · Carregando
  frasco: ARA Labs Mini-2200
  carga: 64,0% (1.347 de 2.105 mAh)
  saúde: 95,7% (2.105 de 2.200 mAh de projeto) · desgaste: 4,3%
  ciclos: 87 · tensão: 7,612 V · corrente: 0,850 A · potência: 6,47 W · temperatura: 28,9 °C
  tempo estimado até encher: 54 min
  nota: 94/100
  ok nenhum sinal de alerta neste frasco
```

Repare nas contas: a saúde do BAT0 é `3.842 / 4.610 = 83,3%`; o tempo
restante é `2.997 mAh / 1.240 mA ≈ 2h25`; a potência é
`11,482 V × 1,240 A = 14,24 W`; a nota geral (82) é a média das notas
ponderada pela capacidade de projeto de cada frasco.

## Como rodar

Pré-requisito: Rust (`cargo`) no PATH. Sem crates externas, nada é
baixado na compilação.

```sh
cargo build --release
./bin/ara487 demo          # frascos de demonstração
./bin/ara487 scan          # varredura curta das baterias reais
./bin/ara487 analise       # relatório completo, com diagnósticos
./bin/ara487 serve         # laboratório web em http://127.0.0.1:4870/
```

Ou pelo Makefile: `make demo`, `make scan`, `make serve`, `make test`,
`make check` (testes + gráfico conferido byte a byte).

### Comandos

| Comando | O que faz |
|---|---|
| `demo [--json]` | demonstração determinística (nunca lê `/sys`) |
| `scan [--raiz DIR] [--json]` | uma linha por bateria real |
| `analise [--raiz DIR] [--json]` | relatório completo com diagnósticos e nota |
| `registrar [--raiz DIR] [--historico ARQ]` | grava um retrato no histórico local |
| `historico [--historico ARQ] [--json]` | tendência: saúde, carga e ciclos |
| `grafico [ARQ]` | escreve o SVG de desgaste (padrão `assets/grafico.svg`) |
| `serve [--porta N]` | laboratório web, só em `127.0.0.1` (padrão 4870) |
| `help` | ajuda completa |

A pasta `exemplo/` é uma árvore `power_supply` de mentirinha, com os
mesmos valores da demo (inclusive um adaptador `AC` que deve ser
ignorado) — ótima para experimentar sem bateria de verdade:

```sh
./bin/ara487 scan --raiz exemplo
# BAT0  Descarregando  carga  78,0% · saúde  83,3% · ciclos   412 · nota 76/100
# BAT1  Carregando     carga  64,0% · saúde  95,7% · ciclos    87 · nota 94/100
# nota geral: 82/100
```

## Histórico local

`registrar` acrescenta uma linha por bateria num arquivo TSV local
(padrão: `~/.local/share/ara487/historico.tsv`, trocável com
`--historico` ou com a variável `ARA487_HISTORICO`):

```
# ARA 487 Bateria — histórico local (epoch, nome, carga %, saúde %, ciclos, estado)
1797289650	BAT0	78.0	83.3	412	Discharging
1797289650	BAT1	64.0	95.7	87	Charging
```

`historico` resume a tendência de cada frasco: saúde do primeiro ao
último retrato (em pontos percentuais), faixa de carga observada e
ciclos acumulados no período. Linhas quebradas são puladas e contadas —
o arquivo é seu, pode editar à mão. Rode `registrar` de tempos em tempos
(ou agende no cron do seu usuário) e o desgaste vira uma curva, não um
susto.

## O gráfico de desgaste

<p align="center">
  <img src="assets/grafico.svg" alt="Gráfico em papel pautado: saúde do frasco BAT0 caindo de 99,2% com 18 ciclos para 83,3% com 412 ciclos, acima da linha tracejada do limiar de troca de 80%" width="820">
</p>

O SVG é desenhado pelo próprio código (`ara487 grafico`) a partir do
histórico de demonstração — 12 retratos mensais de 2026, saúde de 99,2%
para 83,3% em 412 ciclos — e é conferido **byte a byte** em teste e no
CI contra `assets/grafico.svg`. A linha tracejada marca o limiar
clássico de troca de 80%.

## Laboratório web e API

`ara487 serve` sobe a bancada em **http://127.0.0.1:4870/** — só nesta
máquina, nunca em `0.0.0.0`. A página é um laboratório de pilha voltaica
desenhado à mão em CSS/SVG, sem fontes nem CDN externos (funciona
offline): bancada de madeira escura, frascos de vidro com líquido no
nível da carga, placas de cobre e zinco, bolhas subindo, rótulos
manuscritos, voltímetro analógico de latão com agulha e caderno de
anotações com carimbo de nota. Clique num frasco para ligar o
voltímetro nele, agite o frasco, alterne entre demonstração e leitura
real, e grave retratos no histórico pelo botão.

| Rota | Método | Resposta |
|---|---|---|
| `/` | GET | a bancada (HTML) |
| `/api/demo` | GET | JSON da demonstração determinística |
| `/api/baterias` | GET | JSON da leitura real de `/sys/class/power_supply` |
| `/api/historico` | GET | JSON da tendência do histórico local |
| `/api/grafico.svg` | GET | SVG de desgaste da demonstração |
| `/api/registrar` | POST | grava um retrato real no histórico |

Erros são JSON com status honesto: `400` para pedido inválido (ex.:
`?formato=xml`, ou registrar sem bateria na máquina), `404` para caminho
desconhecido e `405` (com `Allow`) para método errado.

```sh
curl -s http://127.0.0.1:4870/api/demo
# {"agente":"ARA 487 · Bateria","fonte":"demonstração (dados de exemplo embutidos)",
#  "total":2,"nota_geral":82,"baterias":[{"nome":"BAT0",...,"carga_pct":78.0,
#  "saude_pct":83.3,...,"tempo_horas":2.417,"nota":76,...}]}
```

## Testes

```sh
cargo test
```

20 testes de integração cobrem: âncoras da demo (carga, saúde, desgaste,
potência, tempos, notas), determinismo, JSON, leitura da fixture
`exemplo/` ignorando o adaptador de tomada, bateria só com `energy_*`,
corrente negativa, ausência de capacidade de projeto, limiares de
diagnóstico, formatação pt-BR, histórico (gravar/ler/tendência/linhas
quebradas), datas epoch↔civil, gráfico byte a byte contra o asset,
página sem recursos externos, API com 200/400/404/405 (incluindo
registrar de verdade num histórico temporário) e a CLI de ponta a
ponta. Nenhum teste lê o `/sys` da máquina.

## Estrutura

```
ara487/
├── src/
│   ├── main.rs       CLI: demo, scan, analise, registrar, historico,
│   │                 grafico, serve, help
│   ├── nucleo.rs     leitura do sysfs, contas de saúde/tempo, nota,
│   │                 diagnósticos, relatório em texto e JSON, demo
│   ├── historico.rs  histórico TSV local, tendência, datas sem crates
│   ├── grafico.rs    SVG de desgaste desenhado pelo próprio código
│   └── web.rs        servidor HTTP mínimo (stdlib) + bancada voltaica
├── tests/integracao.rs
├── exemplo/          árvore power_supply de mentirinha (BAT0, BAT1, AC)
├── tools/make_assets.py   gera print.png e demo.gif da saída real da demo
├── assets/           logo.svg, grafico.svg, print.png, demo.gif
├── bin/ara487        lançador (usa o release ou compila com cargo)
├── Makefile · Cargo.toml · Cargo.lock
└── README.md · CHANGELOG.md · LICENSE
```

## Limitações honestas

- **Linux apenas** para a leitura real: `/sys/class/power_supply` é
  interface do kernel Linux. Em desktop ou máquina virtual sem bateria,
  `scan`/`analise` dizem isso com todas as letras — a demo continua
  funcionando em qualquer lugar.
- **Estimativa de tempo é projeção**, não promessa: ela divide a carga
  pela corrente instantânea. Abrir um jogo ou fechar a tampa muda o
  ritmo, e o número muda junto.
- **Saúde depende do que o firmware reporta.** Alguns fabricantes
  arredondam, travam ou nem expõem `charge_full_design`/`cycle_count`;
  sem capacidade de projeto, não há saúde nem nota — o Bateria admite em
  vez de inventar.
- A **nota** é uma régua simples e declarada (70% saúde + 30% ciclos),
  útil para acompanhar a tendência, não um laudo de laboratório.
- O histórico só cresce quando você roda `registrar` (ou clica no botão
  da bancada): não há daemon escondido vigiando a bateria.
- O servidor web é mínimo de propósito: HTTP/1.1 sem TLS, pensado para
  `127.0.0.1`. Não exponha a porta para a rede.

## Licença

MIT © 2026 allyxzs — veja [LICENSE](LICENSE).
