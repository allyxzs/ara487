//! Histórico local em arquivo TSV: cada `registrar` acrescenta uma linha
//! por bateria (epoch, nome, carga %, saúde %, ciclos, estado). Fica na
//! máquina do usuário — caminho padrão
//! `$HOME/.local/share/ara487/historico.tsv`, trocável com a variável
//! `ARA487_HISTORICO` ou com `--historico`.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::nucleo::{esc_json, fmt_pt, Bateria};

/// Uma linha do histórico.
#[derive(Debug, Clone, PartialEq)]
pub struct Registro {
    pub epoch: i64,
    pub nome: String,
    pub carga_pct: Option<f64>,
    pub saude_pct: Option<f64>,
    pub ciclos: Option<i64>,
    pub estado: String,
}

/// Caminho padrão do histórico (respeita `ARA487_HISTORICO`).
pub fn caminho_padrao() -> PathBuf {
    if let Ok(p) = std::env::var("ARA487_HISTORICO") {
        if !p.trim().is_empty() {
            return PathBuf::from(p);
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        if !home.trim().is_empty() {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("ara487")
                .join("historico.tsv");
        }
    }
    PathBuf::from("ara487-historico.tsv")
}

/// Acrescenta um retrato das baterias ao arquivo (cria pastas e cabeçalho
/// se preciso). Devolve quantas linhas foram gravadas.
pub fn registrar(caminho: &Path, baterias: &[Bateria], epoch: i64) -> Result<usize, String> {
    if let Some(pai) = caminho.parent() {
        if !pai.as_os_str().is_empty() {
            fs::create_dir_all(pai)
                .map_err(|e| format!("não consegui criar {}: {}", pai.display(), e))?;
        }
    }
    let novo = !caminho.exists()
        || fs::metadata(caminho).map(|m| m.len() == 0).unwrap_or(true);
    let mut arquivo = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(caminho)
        .map_err(|e| format!("não consegui abrir {}: {}", caminho.display(), e))?;
    if novo {
        writeln!(
            arquivo,
            "# ARA 487 Bateria — histórico local (epoch, nome, carga %, saúde %, ciclos, estado)"
        )
        .map_err(|e| e.to_string())?;
    }
    let mut gravadas = 0;
    for b in baterias {
        let carga = b
            .carga_pct()
            .map(|c| format!("{:.1}", c))
            .unwrap_or_else(|| "-".to_string());
        let saude = b
            .saude_pct()
            .map(|c| format!("{:.1}", c))
            .unwrap_or_else(|| "-".to_string());
        let ciclos = b
            .ciclos
            .map(|c| c.to_string())
            .unwrap_or_else(|| "-".to_string());
        writeln!(
            arquivo,
            "{}\t{}\t{}\t{}\t{}\t{}",
            epoch, b.nome, carga, saude, ciclos, b.estado_bruto
        )
        .map_err(|e| e.to_string())?;
        gravadas += 1;
    }
    Ok(gravadas)
}

/// Lê o histórico. Linhas de comentário e linhas quebradas são puladas
/// (e contadas). Arquivo inexistente é erro — quem chama decide a mensagem.
pub fn ler(caminho: &Path) -> Result<(Vec<Registro>, usize), String> {
    let conteudo = fs::read_to_string(caminho)
        .map_err(|e| format!("não consegui ler {}: {}", caminho.display(), e))?;
    let mut registros = Vec::new();
    let mut ignoradas = 0;
    for linha in conteudo.lines() {
        let linha = linha.trim();
        if linha.is_empty() || linha.starts_with('#') {
            continue;
        }
        let campos: Vec<&str> = linha.split('\t').collect();
        if campos.len() < 6 {
            ignoradas += 1;
            continue;
        }
        let epoch = match campos[0].trim().parse::<i64>() {
            Ok(v) => v,
            Err(_) => {
                ignoradas += 1;
                continue;
            }
        };
        let numero = |s: &str| -> Option<f64> {
            let s = s.trim();
            if s == "-" {
                None
            } else {
                s.parse::<f64>().ok()
            }
        };
        registros.push(Registro {
            epoch,
            nome: campos[1].trim().to_string(),
            carga_pct: numero(campos[2]),
            saude_pct: numero(campos[3]),
            ciclos: campos[4].trim().parse::<i64>().ok(),
            estado: campos[5].trim().to_string(),
        });
    }
    registros.sort_by_key(|r| r.epoch);
    Ok((registros, ignoradas))
}

/// Resumo da tendência de uma bateria no histórico.
#[derive(Debug, Clone, PartialEq)]
pub struct Tendencia {
    pub nome: String,
    pub registros: usize,
    pub primeiro_epoch: i64,
    pub ultimo_epoch: i64,
    pub saude_primeira: Option<f64>,
    pub saude_ultima: Option<f64>,
    pub carga_min: Option<f64>,
    pub carga_max: Option<f64>,
    pub ciclos_primeiro: Option<i64>,
    pub ciclos_ultimo: Option<i64>,
}

impl Tendencia {
    /// Variação de saúde em pontos percentuais (última − primeira).
    pub fn delta_saude(&self) -> Option<f64> {
        match (self.saude_primeira, self.saude_ultima) {
            (Some(a), Some(b)) => Some(b - a),
            _ => None,
        }
    }
}

/// Agrupa os registros por bateria (ordem alfabética) e resume cada uma.
pub fn tendencias(registros: &[Registro]) -> Vec<Tendencia> {
    let mut nomes: Vec<String> = Vec::new();
    for r in registros {
        if !nomes.contains(&r.nome) {
            nomes.push(r.nome.clone());
        }
    }
    nomes.sort();
    nomes
        .into_iter()
        .map(|nome| {
            let do_nome: Vec<&Registro> =
                registros.iter().filter(|r| r.nome == nome).collect();
            let primeiro = do_nome.first().unwrap();
            let ultimo = do_nome.last().unwrap();
            let cargas: Vec<f64> = do_nome.iter().filter_map(|r| r.carga_pct).collect();
            Tendencia {
                nome,
                registros: do_nome.len(),
                primeiro_epoch: primeiro.epoch,
                ultimo_epoch: ultimo.epoch,
                saude_primeira: do_nome.iter().find_map(|r| r.saude_pct),
                saude_ultima: do_nome.iter().rev().find_map(|r| r.saude_pct),
                carga_min: cargas.iter().cloned().reduce(f64::min),
                carga_max: cargas.iter().cloned().reduce(f64::max),
                ciclos_primeiro: do_nome.iter().find_map(|r| r.ciclos),
                ciclos_ultimo: do_nome.iter().rev().find_map(|r| r.ciclos),
            }
        })
        .collect()
}

/// Relatório do histórico em texto puro.
pub fn resumo_texto(caminho: &Path, registros: &[Registro], ignoradas: usize) -> String {
    let mut s = String::new();
    s.push_str("ARA 487 · Bateria — histórico local\n");
    s.push_str(&format!("arquivo: {}\n", caminho.display()));
    s.push_str(&format!("registros: {}", registros.len()));
    if ignoradas > 0 {
        s.push_str(&format!(" ({} linha(s) ignorada(s))", ignoradas));
    }
    s.push('\n');
    if registros.is_empty() {
        s.push_str("\nhistórico vazio — rode `ara487 registrar` para o primeiro retrato.\n");
        return s;
    }
    for t in tendencias(registros) {
        s.push_str(&format!(
            "\n[{}] {} registro(s), de {} a {} (UTC)\n",
            t.nome,
            t.registros,
            fmt_data(t.primeiro_epoch),
            fmt_data(t.ultimo_epoch)
        ));
        if let (Some(a), Some(b)) = (t.saude_primeira, t.saude_ultima) {
            let delta = b - a;
            let sinal = if delta > 0.0 { "+" } else { "" };
            s.push_str(&format!(
                "  saúde: {}% → {}% ({}{} pontos)\n",
                fmt_pt(a, 1),
                fmt_pt(b, 1),
                sinal,
                fmt_pt(delta, 1)
            ));
        }
        if let (Some(min), Some(max)) = (t.carga_min, t.carga_max) {
            s.push_str(&format!(
                "  carga observada: de {}% a {}%\n",
                fmt_pt(min, 1),
                fmt_pt(max, 1)
            ));
        }
        if let (Some(a), Some(b)) = (t.ciclos_primeiro, t.ciclos_ultimo) {
            s.push_str(&format!("  ciclos: {} → {} (+{})\n", a, b, b - a));
        }
    }
    s
}

/// Resumo do histórico em JSON (API web).
pub fn resumo_json(caminho: &Path, registros: &[Registro], ignoradas: usize) -> String {
    let num = |v: Option<f64>| match v {
        Some(x) if x.is_finite() => format!("{:.1}", x),
        _ => "null".to_string(),
    };
    let int = |v: Option<i64>| match v {
        Some(x) => x.to_string(),
        None => "null".to_string(),
    };
    let itens: Vec<String> = tendencias(registros)
        .iter()
        .map(|t| {
            format!(
                concat!(
                    "{{\"nome\":{},\"registros\":{},\"de\":{},\"ate\":{},",
                    "\"saude_primeira\":{},\"saude_ultima\":{},\"delta_saude\":{},",
                    "\"carga_min\":{},\"carga_max\":{},",
                    "\"ciclos_primeiro\":{},\"ciclos_ultimo\":{}}}"
                ),
                esc_json(&t.nome),
                t.registros,
                esc_json(&fmt_data(t.primeiro_epoch)),
                esc_json(&fmt_data(t.ultimo_epoch)),
                num(t.saude_primeira),
                num(t.saude_ultima),
                num(t.delta_saude()),
                num(t.carga_min),
                num(t.carga_max),
                int(t.ciclos_primeiro),
                int(t.ciclos_ultimo)
            )
        })
        .collect();
    format!(
        "{{\"agente\":{},\"arquivo\":{},\"registros\":{},\"ignoradas\":{},\"baterias\":[{}]}}",
        esc_json("ARA 487 · Bateria"),
        esc_json(&caminho.display().to_string()),
        registros.len(),
        ignoradas,
        itens.join(",")
    )
}

// ---------------------------------------------------------------------------
// Datas (UTC) sem crates — algoritmo civil de Howard Hinnant
// ---------------------------------------------------------------------------

/// Converte epoch (segundos) em (ano, mês, dia, hora, minuto, segundo) UTC.
pub fn epoch_para_data(epoch: i64) -> (i64, u32, u32, u32, u32, u32) {
    let dias = epoch.div_euclid(86_400);
    let resto = epoch.rem_euclid(86_400);
    let (hora, minuto, segundo) = (
        (resto / 3600) as u32,
        ((resto % 3600) / 60) as u32,
        (resto % 60) as u32,
    );
    let z = dias + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let ano = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let dia = (doy - (153 * mp + 2) / 5 + 1) as u32; // [1, 31]
    let mes = if mp < 10 { mp + 3 } else { mp - 9 } as u32; // [1, 12]
    let ano = if mes <= 2 { ano + 1 } else { ano };
    (ano, mes, dia, hora, minuto, segundo)
}

/// Converte (ano, mês, dia) UTC em epoch à meia-noite.
pub fn data_para_epoch(ano: i64, mes: u32, dia: u32) -> i64 {
    let ano_ajustado = if mes <= 2 { ano - 1 } else { ano };
    let era = if ano_ajustado >= 0 {
        ano_ajustado
    } else {
        ano_ajustado - 399
    } / 400;
    let yoe = ano_ajustado - era * 400; // [0, 399]
    let mp = if mes > 2 { mes - 3 } else { mes + 9 } as i64; // [0, 11]
    let doy = (153 * mp + 2) / 5 + dia as i64 - 1; // [0, 365]
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (era * 146_097 + doe - 719_468) * 86_400
}

/// Data legível `AAAA-MM-DD` (UTC) a partir do epoch.
pub fn fmt_data(epoch: i64) -> String {
    let (ano, mes, dia, _, _, _) = epoch_para_data(epoch);
    format!("{:04}-{:02}-{:02}", ano, mes, dia)
}

/// Histórico de demonstração: 12 retratos mensais do frasco BAT0 ao longo
/// de 2026, saúde caindo de 99,2% para 83,3% em 412 ciclos. Determinístico.
pub fn historico_demo() -> Vec<Registro> {
    // (mês, dia, carga %, saúde %, ciclos)
    let pontos: [(u32, u32, f64, f64, i64); 12] = [
        (1, 15, 92.0, 99.2, 18),
        (2, 14, 67.0, 97.8, 54),
        (3, 15, 81.0, 96.1, 91),
        (4, 14, 45.0, 94.6, 128),
        (5, 15, 88.0, 93.0, 166),
        (6, 14, 59.0, 91.7, 203),
        (7, 15, 74.0, 90.2, 241),
        (8, 14, 38.0, 88.9, 279),
        (9, 15, 83.0, 87.4, 316),
        (10, 14, 64.0, 85.9, 352),
        (11, 15, 71.0, 84.6, 384),
        (12, 14, 78.0, 83.3, 412),
    ];
    pontos
        .iter()
        .map(|&(mes, dia, carga, saude, ciclos)| Registro {
            epoch: data_para_epoch(2026, mes, dia),
            nome: "BAT0".to_string(),
            carga_pct: Some(carga),
            saude_pct: Some(saude),
            ciclos: Some(ciclos),
            estado: "Discharging".to_string(),
        })
        .collect()
}
