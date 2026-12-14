//! CLI do ARA 487 · Bateria.
//!
//! Comandos: `demo`, `scan`, `analise`, `registrar`, `historico`,
//! `grafico`, `serve` e `help`. Tudo local: a única leitura do sistema é
//! `/sys/class/power_supply` (somente leitura) e o único arquivo gravado
//! é o histórico que o usuário pedir para registrar.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use ara487::grafico::grafico_demo;
use ara487::historico;
use ara487::nucleo::{dados_demo, ler_power_supply, relatorio_json, relatorio_texto, resumo_texto};
use ara487::{web, PORTA, RAIZ_SYS};

const AJUDA: &str = "\
ARA 487 · Bateria — saúde da bateria, lida no frasco
laboratório local de pilha voltaica: carga, desgaste, ciclos e tempo
estimado, lidos de /sys/class/power_supply sem mandar nada para a nuvem.

uso: ara487 <comando> [opções]

comandos:
  demo [--json]                 frascos de demonstração (dados embutidos,
                                determinísticos; nunca lê /sys)
  scan [--raiz DIR] [--json]    varredura curta das baterias reais
                                (padrão: /sys/class/power_supply)
  analise [--raiz DIR] [--json] relatório completo das baterias reais,
                                com diagnósticos e nota de cada frasco
  registrar [--raiz DIR] [--historico ARQ]
                                grava um retrato das baterias reais no
                                histórico local (TSV)
  historico [--historico ARQ]   tendência do histórico: saúde, carga e
                                ciclos ao longo dos retratos
  grafico [ARQ]                 escreve o gráfico SVG de desgaste da
                                demonstração (padrão: assets/grafico.svg)
  serve [--porta N]             laboratório web em 127.0.0.1:4870
                                (só nesta máquina)
  help                          esta ajuda

histórico padrão: $HOME/.local/share/ara487/historico.tsv
(trocável com --historico ou com a variável ARA487_HISTORICO)

exemplos:
  ara487 demo
  ara487 scan
  ara487 analise --json
  ara487 scan --raiz exemplo
  ara487 registrar
  ara487 historico
  ara487 serve
";

struct Opcoes {
    json: bool,
    raiz: PathBuf,
    historico: PathBuf,
    porta: u16,
    posicional: Option<String>,
}

fn analisar_opcoes(args: &[String]) -> Result<Opcoes, String> {
    let mut op = Opcoes {
        json: false,
        raiz: PathBuf::from(RAIZ_SYS),
        historico: historico::caminho_padrao(),
        porta: PORTA,
        posicional: None,
    };
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--json" => op.json = true,
            "--raiz" => {
                i += 1;
                op.raiz = PathBuf::from(
                    args.get(i).ok_or("--raiz precisa de um diretório")?,
                );
            }
            "--historico" => {
                i += 1;
                op.historico = PathBuf::from(
                    args.get(i).ok_or("--historico precisa de um arquivo")?,
                );
            }
            "--porta" => {
                i += 1;
                let valor = args.get(i).ok_or("--porta precisa de um número")?;
                op.porta = valor
                    .parse::<u16>()
                    .map_err(|_| format!("porta inválida: {}", valor))?;
            }
            outro if outro.starts_with("--") => {
                return Err(format!("opção desconhecida: {}", outro));
            }
            outro => {
                if op.posicional.is_some() {
                    return Err(format!("argumento a mais: {}", outro));
                }
                op.posicional = Some(outro.to_string());
            }
        }
        i += 1;
    }
    Ok(op)
}

fn epoch_agora() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn executar(comando: &str, args: &[String]) -> Result<(), String> {
    match comando {
        "help" | "--help" | "-h" => {
            print!("{}", AJUDA);
            Ok(())
        }
        "demo" => {
            let op = analisar_opcoes(args)?;
            let baterias = dados_demo();
            if op.json {
                println!(
                    "{}",
                    relatorio_json("demonstração (dados de exemplo embutidos)", &baterias)
                );
            } else {
                print!(
                    "{}",
                    relatorio_texto(
                        "demonstração (dados de exemplo embutidos)",
                        "exemplo determinístico embutido — não lê /sys",
                        &baterias
                    )
                );
            }
            Ok(())
        }
        "scan" | "analise" => {
            let op = analisar_opcoes(args)?;
            let baterias = ler_power_supply(&op.raiz)?;
            let fonte = op.raiz.display().to_string();
            if op.json {
                println!("{}", relatorio_json(&fonte, &baterias));
            } else if comando == "scan" {
                print!("{}", resumo_texto(&fonte, &baterias));
            } else {
                print!(
                    "{}",
                    relatorio_texto("leitura real", &fonte, &baterias)
                );
            }
            Ok(())
        }
        "registrar" => {
            let op = analisar_opcoes(args)?;
            let baterias = ler_power_supply(&op.raiz)?;
            if baterias.is_empty() {
                return Err(format!(
                    "nenhuma bateria encontrada em {} — nada para registrar",
                    op.raiz.display()
                ));
            }
            let gravadas = historico::registrar(&op.historico, &baterias, epoch_agora())?;
            println!(
                "retrato gravado: {} bateria(s) em {}",
                gravadas,
                op.historico.display()
            );
            Ok(())
        }
        "historico" => {
            let op = analisar_opcoes(args)?;
            if !op.historico.exists() {
                println!("ARA 487 · Bateria — histórico local");
                println!("arquivo: {}", op.historico.display());
                println!("ainda não há histórico — rode `ara487 registrar` para o primeiro retrato.");
                return Ok(());
            }
            let (registros, ignoradas) = historico::ler(&op.historico)?;
            if op.json {
                println!(
                    "{}",
                    historico::resumo_json(&op.historico, &registros, ignoradas)
                );
            } else {
                print!(
                    "{}",
                    historico::resumo_texto(&op.historico, &registros, ignoradas)
                );
            }
            Ok(())
        }
        "grafico" => {
            let op = analisar_opcoes(args)?;
            let destino = op
                .posicional
                .unwrap_or_else(|| "assets/grafico.svg".to_string());
            let svg = grafico_demo();
            if let Some(pai) = PathBuf::from(&destino).parent() {
                if !pai.as_os_str().is_empty() {
                    std::fs::create_dir_all(pai)
                        .map_err(|e| format!("não consegui criar {}: {}", pai.display(), e))?;
                }
            }
            std::fs::write(&destino, &svg)
                .map_err(|e| format!("não consegui escrever {}: {}", destino, e))?;
            println!("gráfico escrito em {} ({} bytes)", destino, svg.len());
            Ok(())
        }
        "serve" => {
            let op = analisar_opcoes(args)?;
            web::servir(op.porta)
        }
        outro => Err(format!(
            "comando desconhecido: {}\nrode `ara487 help` para ver os comandos",
            outro
        )),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let comando = args.first().map(|s| s.as_str()).unwrap_or("help");
    let resto: Vec<String> = args.iter().skip(1).cloned().collect();
    match executar(comando, &resto) {
        Ok(()) => ExitCode::from(0),
        Err(mensagem) => {
            eprintln!("erro: {}", mensagem);
            ExitCode::from(2)
        }
    }
}
