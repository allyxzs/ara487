# Changelog — ARA 487 · Bateria

## 0.1.0 — 2026-12-14

- Primeira versão do laboratório de pilha voltaica.
- Leitura local de `/sys/class/power_supply` (somente leitura): carga,
  saúde/desgaste (`charge_full / charge_full_design`, com alternativa em
  energia), ciclos, tensão, corrente, potência, temperatura e estimativas
  de tempo restante/até encher.
- CLI em português: `demo` (determinística, dados embutidos, nunca lê
  `/sys`), `scan`, `analise`, `registrar`, `historico`, `grafico`,
  `serve` e `help`, com saída `--json` onde faz sentido.
- Histórico local em TSV (`~/.local/share/ara487/historico.tsv`) com
  tendência de saúde, carga e ciclos.
- Laboratório web em `127.0.0.1:4870`: bancada de madeira escura, frascos
  de vidro com placas de cobre e zinco, voltímetro analógico de agulha,
  rótulos manuscritos e caderno de anotações. API JSON com
  200/400/404/405.
- Gráfico SVG de desgaste gerado pelo próprio código e conferido byte a
  byte em teste e no CI.
- Rust só com stdlib, zero crates externas.
