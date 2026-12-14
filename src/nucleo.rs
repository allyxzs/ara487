//! Núcleo do Bateria: leitura de `/sys/class/power_supply`, contas de
//! saúde/desgaste/tempo, diagnósticos, relatório em texto e JSON.
//!
//! Unidades do sysfs (kernel): carga em µAh, energia em µWh, tensão em µV,
//! corrente em µA, potência em µW e temperatura em décimos de °C. Nem toda
//! bateria expõe todos os arquivos; tudo aqui é `Option` e as contas têm
//! caminho alternativo (carga ↔ energia, potência medida ↔ tensão×corrente).

use std::fs;
use std::path::Path;

/// Uma bateria (um "frasco" no laboratório).
#[derive(Debug, Clone, PartialEq)]
pub struct Bateria {
    pub nome: String,
    pub tipo: String,
    pub estado_bruto: String,
    pub tecnologia: Option<String>,
    pub fabricante: Option<String>,
    pub modelo: Option<String>,
    pub presente: bool,
    /// Arquivo `capacity` do sysfs, quando existe (0–100).
    pub capacidade_pct: Option<f64>,
    pub carga_agora_uah: Option<i64>,
    pub carga_cheia_uah: Option<i64>,
    pub carga_projeto_uah: Option<i64>,
    pub energia_agora_uwh: Option<i64>,
    pub energia_cheia_uwh: Option<i64>,
    pub energia_projeto_uwh: Option<i64>,
    pub tensao_uv: Option<i64>,
    pub tensao_min_uv: Option<i64>,
    pub corrente_ua: Option<i64>,
    pub potencia_uw: Option<i64>,
    pub ciclos: Option<i64>,
    pub temperatura_decic: Option<i64>,
}

impl Default for Bateria {
    fn default() -> Self {
        Bateria {
            nome: String::new(),
            tipo: "Battery".to_string(),
            estado_bruto: "Unknown".to_string(),
            tecnologia: None,
            fabricante: None,
            modelo: None,
            presente: true,
            capacidade_pct: None,
            carga_agora_uah: None,
            carga_cheia_uah: None,
            carga_projeto_uah: None,
            energia_agora_uwh: None,
            energia_cheia_uwh: None,
            energia_projeto_uwh: None,
            tensao_uv: None,
            tensao_min_uv: None,
            corrente_ua: None,
            potencia_uw: None,
            ciclos: None,
            temperatura_decic: None,
        }
    }
}

/// Um sinal observado no frasco (diagnóstico curto, com nível).
#[derive(Debug, Clone, PartialEq)]
pub struct Diagnostico {
    /// "critico" | "alto" | "atencao" | "info" | "ok"
    pub nivel: &'static str,
    pub texto: String,
}

impl Bateria {
    /// Estado traduzido para pt-BR.
    pub fn estado_pt(&self) -> &'static str {
        match self.estado_bruto.as_str() {
            "Charging" => "Carregando",
            "Discharging" => "Descarregando",
            "Full" => "Cheia",
            "Not charging" => "Sem carregar",
            "Unknown" => "Desconhecido",
            _ => "Desconhecido",
        }
    }

    /// Carga atual em %: prefere carga (µAh), depois energia (µWh),
    /// depois o arquivo `capacity` já pronto do kernel.
    pub fn carga_pct(&self) -> Option<f64> {
        if let (Some(agora), Some(cheia)) = (self.carga_agora_uah, self.carga_cheia_uah) {
            if cheia > 0 {
                return Some((agora as f64 / cheia as f64 * 100.0).clamp(0.0, 100.0));
            }
        }
        if let (Some(agora), Some(cheia)) = (self.energia_agora_uwh, self.energia_cheia_uwh) {
            if cheia > 0 {
                return Some((agora as f64 / cheia as f64 * 100.0).clamp(0.0, 100.0));
            }
        }
        self.capacidade_pct.map(|c| c.clamp(0.0, 100.0))
    }

    /// Saúde em %: quanto da capacidade de projeto ainda existe
    /// (`charge_full / charge_full_design`, ou o par em energia).
    pub fn saude_pct(&self) -> Option<f64> {
        if let (Some(cheia), Some(projeto)) = (self.carga_cheia_uah, self.carga_projeto_uah) {
            if projeto > 0 {
                return Some(cheia as f64 / projeto as f64 * 100.0);
            }
        }
        if let (Some(cheia), Some(projeto)) = (self.energia_cheia_uwh, self.energia_projeto_uwh) {
            if projeto > 0 {
                return Some(cheia as f64 / projeto as f64 * 100.0);
            }
        }
        None
    }

    /// Desgaste em % = 100 − saúde.
    pub fn desgaste_pct(&self) -> Option<f64> {
        self.saude_pct().map(|s| 100.0 - s)
    }

    pub fn tensao_v(&self) -> Option<f64> {
        self.tensao_uv.map(|v| v as f64 / 1_000_000.0)
    }

    /// Corrente em A (módulo: alguns drivers reportam negativa ao descarregar).
    pub fn corrente_a(&self) -> Option<f64> {
        self.corrente_ua.map(|c| (c as f64).abs() / 1_000_000.0)
    }

    /// Potência em W: `power_now` quando existe e é positiva; senão V×I.
    pub fn potencia_w(&self) -> Option<f64> {
        if let Some(p) = self.potencia_uw {
            if p > 0 {
                return Some(p as f64 / 1_000_000.0);
            }
        }
        match (self.tensao_v(), self.corrente_a()) {
            (Some(v), Some(i)) => Some(v * i),
            _ => None,
        }
    }

    pub fn temperatura_c(&self) -> Option<f64> {
        self.temperatura_decic.map(|t| t as f64 / 10.0)
    }

    /// Estimativa de tempo em horas e o tipo dela:
    /// `("restante", h)` descarregando, `("ate_cheia", h)` carregando.
    /// É uma projeção pela corrente/potência instantânea — não uma promessa.
    pub fn tempo_horas(&self) -> Option<(&'static str, f64)> {
        match self.estado_bruto.as_str() {
            "Discharging" => {
                if let (Some(agora), Some(corrente)) =
                    (self.carga_agora_uah, self.corrente_ua)
                {
                    let i = (corrente as f64).abs();
                    if i > 0.0 {
                        return Some(("restante", agora as f64 / i));
                    }
                }
                if let (Some(energia), Some(potencia)) =
                    (self.energia_agora_uwh, self.potencia_w())
                {
                    if potencia > 0.0 {
                        return Some(("restante", energia as f64 / 1_000_000.0 / potencia));
                    }
                }
                None
            }
            "Charging" => {
                if let (Some(agora), Some(cheia), Some(corrente)) = (
                    self.carga_agora_uah,
                    self.carga_cheia_uah,
                    self.corrente_ua,
                ) {
                    let i = (corrente as f64).abs();
                    if i > 0.0 && cheia > agora {
                        return Some(("ate_cheia", (cheia - agora) as f64 / i));
                    }
                }
                if let (Some(agora), Some(cheia), Some(potencia)) = (
                    self.energia_agora_uwh,
                    self.energia_cheia_uwh,
                    self.potencia_w(),
                ) {
                    if potencia > 0.0 && cheia > agora {
                        return Some((
                            "ate_cheia",
                            (cheia - agora) as f64 / 1_000_000.0 / potencia,
                        ));
                    }
                }
                None
            }
            _ => None,
        }
    }

    /// Nota do frasco, 0–100: 70% da saúde + 30% de um termo de ciclos
    /// (100 pontos com 0 ciclos, caindo 1 ponto a cada 10 ciclos, piso 0).
    /// Sem saúde conhecida não há nota — melhor admitir do que chutar.
    pub fn nota(&self) -> Option<i64> {
        let saude = self.saude_pct()?;
        let termo_ciclos = match self.ciclos {
            Some(c) => (100.0 - c as f64 / 10.0).max(0.0),
            None => 100.0,
        };
        let nota = 0.7 * saude.min(100.0) + 0.3 * termo_ciclos;
        Some(nota.round().clamp(0.0, 100.0) as i64)
    }

    /// Peso para a nota geral: capacidade de projeto (carga ou energia).
    fn peso(&self) -> f64 {
        if let Some(p) = self.carga_projeto_uah {
            if p > 0 {
                return p as f64;
            }
        }
        if let Some(p) = self.energia_projeto_uwh {
            if p > 0 {
                return p as f64;
            }
        }
        1.0
    }

    /// Sinais de alerta/observação, do mais grave para o mais leve.
    pub fn diagnosticos(&self) -> Vec<Diagnostico> {
        let mut lista: Vec<Diagnostico> = Vec::new();
        macro_rules! empurra {
            ($nivel:expr, $texto:expr $(,)?) => {
                lista.push(Diagnostico {
                    nivel: $nivel,
                    texto: $texto,
                })
            };
        }

        if !self.presente {
            empurra!("alto", "bateria marcada como ausente (present=0)".into());
            return lista;
        }
        if let Some(saude) = self.saude_pct() {
            if saude < 70.0 {
                empurra!(
                    "critico",
                    format!(
                        "saúde de {}% — abaixo de 70%, planeje a troca do frasco",
                        fmt_pt(saude, 1)
                    ),
                );
            } else if saude < 80.0 {
                empurra!(
                    "alto",
                    format!(
                        "saúde de {}% — abaixo do limiar clássico de 80% de troca",
                        fmt_pt(saude, 1)
                    ),
                );
            } else if saude < 90.0 {
                empurra!(
                    "atencao",
                    format!(
                        "saúde de {}% — desgaste visível, acompanhe no histórico",
                        fmt_pt(saude, 1)
                    ),
                );
            }
        } else {
            empurra!(
                "info",
                "sem capacidade de projeto no sysfs — saúde não calculável".into(),
            );
        }
        if let Some(ciclos) = self.ciclos {
            if ciclos >= 800 {
                empurra!(
                    "alto",
                    format!("{} ciclos — bem além da vida útil típica de Li-ion", ciclos),
                );
            } else if ciclos >= 500 {
                empurra!(
                    "atencao",
                    format!("{} ciclos — faixa em que o desgaste acelera", ciclos),
                );
            } else if ciclos >= 300 {
                empurra!("info", format!("{} ciclos acumulados", ciclos));
            }
        }
        if let Some(carga) = self.carga_pct() {
            if self.estado_bruto == "Discharging" && carga <= 15.0 {
                empurra!(
                    "alto",
                    format!("carga de {}% descarregando — ligue na tomada", fmt_pt(carga, 1)),
                );
            } else if self.estado_bruto == "Discharging" && carga <= 30.0 {
                empurra!(
                    "atencao",
                    format!("carga de {}% descarregando", fmt_pt(carga, 1)),
                );
            } else if self.estado_bruto == "Charging" && carga >= 95.0 {
                empurra!("info", "quase cheia, terminando a carga".into());
            }
        }
        if let Some(temp) = self.temperatura_c() {
            if temp >= 45.0 {
                empurra!(
                    "alto",
                    format!("temperatura de {} °C — frasco quente demais", fmt_pt(temp, 1)),
                );
            } else if temp >= 38.0 {
                empurra!(
                    "atencao",
                    format!("temperatura de {} °C", fmt_pt(temp, 1)),
                );
            }
        }
        if let (Some(v), Some(min)) = (self.tensao_uv, self.tensao_min_uv) {
            if v < min && self.estado_bruto == "Discharging" {
                empurra!(
                    "atencao",
                    format!(
                        "tensão de {} V abaixo da mínima de projeto ({} V)",
                        fmt_pt(v as f64 / 1e6, 3),
                        fmt_pt(min as f64 / 1e6, 3)
                    ),
                );
            }
        }
        if lista.is_empty() {
            empurra!("ok", "nenhum sinal de alerta neste frasco".into());
        }
        lista
    }
}

/// Nota geral ponderada pela capacidade de projeto de cada bateria.
pub fn nota_geral(baterias: &[Bateria]) -> Option<i64> {
    let mut soma = 0.0;
    let mut pesos = 0.0;
    for b in baterias {
        if let Some(nota) = b.nota() {
            soma += nota as f64 * b.peso();
            pesos += b.peso();
        }
    }
    if pesos > 0.0 {
        Some((soma / pesos).round().clamp(0.0, 100.0) as i64)
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Leitura do sysfs
// ---------------------------------------------------------------------------

fn ler_texto(dir: &Path, arquivo: &str) -> Option<String> {
    let conteudo = fs::read_to_string(dir.join(arquivo)).ok()?;
    let limpo = conteudo.trim().to_string();
    if limpo.is_empty() {
        None
    } else {
        Some(limpo)
    }
}

fn ler_i64(dir: &Path, arquivo: &str) -> Option<i64> {
    ler_texto(dir, arquivo)?.parse::<i64>().ok()
}

/// Lê uma bateria de um diretório do tipo `.../BAT0`.
pub fn ler_bateria_dir(nome: &str, dir: &Path) -> Bateria {
    Bateria {
        nome: nome.to_string(),
        tipo: ler_texto(dir, "type").unwrap_or_else(|| "Battery".to_string()),
        estado_bruto: ler_texto(dir, "status").unwrap_or_else(|| "Unknown".to_string()),
        tecnologia: ler_texto(dir, "technology"),
        fabricante: ler_texto(dir, "manufacturer"),
        modelo: ler_texto(dir, "model_name"),
        presente: ler_i64(dir, "present").map(|p| p != 0).unwrap_or(true),
        capacidade_pct: ler_i64(dir, "capacity").map(|c| c as f64),
        carga_agora_uah: ler_i64(dir, "charge_now"),
        carga_cheia_uah: ler_i64(dir, "charge_full"),
        carga_projeto_uah: ler_i64(dir, "charge_full_design"),
        energia_agora_uwh: ler_i64(dir, "energy_now"),
        energia_cheia_uwh: ler_i64(dir, "energy_full"),
        energia_projeto_uwh: ler_i64(dir, "energy_full_design"),
        tensao_uv: ler_i64(dir, "voltage_now"),
        tensao_min_uv: ler_i64(dir, "voltage_min_design"),
        corrente_ua: ler_i64(dir, "current_now"),
        potencia_uw: ler_i64(dir, "power_now"),
        ciclos: ler_i64(dir, "cycle_count"),
        temperatura_decic: ler_i64(dir, "temp"),
    }
}

/// Varre uma raiz de `power_supply` e devolve só baterias/UPS, ordenadas
/// pelo nome. Adaptadores de tomada (`type=Mains`) ficam de fora.
/// Erro apenas se a raiz não puder ser listada.
pub fn ler_power_supply(raiz: &Path) -> Result<Vec<Bateria>, String> {
    let entradas = fs::read_dir(raiz)
        .map_err(|e| format!("não consegui listar {}: {}", raiz.display(), e))?;
    let mut nomes: Vec<String> = Vec::new();
    for entrada in entradas.flatten() {
        if entrada.path().is_dir() {
            nomes.push(entrada.file_name().to_string_lossy().into_owned());
        }
    }
    nomes.sort();
    let mut baterias = Vec::new();
    for nome in nomes {
        let dir = raiz.join(&nome);
        let tipo = ler_texto(&dir, "type").unwrap_or_default();
        if tipo == "Battery" || tipo == "UPS" {
            baterias.push(ler_bateria_dir(&nome, &dir));
        }
    }
    Ok(baterias)
}

// ---------------------------------------------------------------------------
// Dados de demonstração (determinísticos, embutidos; nunca lê /sys)
// ---------------------------------------------------------------------------

/// Dois frascos de exemplo: um notebook desgastado descarregando e uma
/// bateria secundária saudável carregando. Valores fixos — a demo é igual
/// em qualquer máquina e dentro de qualquer clone.
pub fn dados_demo() -> Vec<Bateria> {
    vec![
        Bateria {
            nome: "BAT0".to_string(),
            tipo: "Battery".to_string(),
            estado_bruto: "Discharging".to_string(),
            tecnologia: Some("Li-ion".to_string()),
            fabricante: Some("ARA Labs".to_string()),
            modelo: Some("Pilha-4610".to_string()),
            presente: true,
            capacidade_pct: Some(78.0),
            carga_agora_uah: Some(2_997_000),
            carga_cheia_uah: Some(3_842_000),
            carga_projeto_uah: Some(4_610_000),
            tensao_uv: Some(11_482_000),
            tensao_min_uv: Some(10_800_000),
            corrente_ua: Some(1_240_000),
            ciclos: Some(412),
            temperatura_decic: Some(314),
            ..Bateria::default()
        },
        Bateria {
            nome: "BAT1".to_string(),
            tipo: "Battery".to_string(),
            estado_bruto: "Charging".to_string(),
            tecnologia: Some("Li-ion".to_string()),
            fabricante: Some("ARA Labs".to_string()),
            modelo: Some("Mini-2200".to_string()),
            presente: true,
            capacidade_pct: Some(64.0),
            carga_agora_uah: Some(1_347_000),
            carga_cheia_uah: Some(2_105_000),
            carga_projeto_uah: Some(2_200_000),
            tensao_uv: Some(7_612_000),
            tensao_min_uv: Some(6_000_000),
            corrente_ua: Some(850_000),
            ciclos: Some(87),
            temperatura_decic: Some(289),
            ..Bateria::default()
        },
    ]
}

// ---------------------------------------------------------------------------
// Formatação pt-BR
// ---------------------------------------------------------------------------

/// Número com vírgula decimal: `fmt_pt(83.34, 1) == "83,3"`.
pub fn fmt_pt(valor: f64, casas: usize) -> String {
    format!("{:.*}", casas, valor).replace('.', ",")
}

/// Inteiro com ponto de milhar: `fmt_milhar(3842) == "3.842"`.
pub fn fmt_milhar(valor: i64) -> String {
    let sinal = if valor < 0 { "-" } else { "" };
    let digitos = valor.abs().to_string();
    let mut saida = String::new();
    for (i, c) in digitos.chars().enumerate() {
        if i > 0 && (digitos.len() - i) % 3 == 0 {
            saida.push('.');
        }
        saida.push(c);
    }
    format!("{}{}", sinal, saida)
}

/// Duração legível a partir de horas: "54 min", "2h25", "1d 3h".
pub fn fmt_tempo(horas: f64) -> String {
    let minutos_totais = (horas * 60.0).round() as i64;
    if minutos_totais < 60 {
        return format!("{} min", minutos_totais);
    }
    let dias = minutos_totais / (24 * 60);
    let resto = minutos_totais % (24 * 60);
    let h = resto / 60;
    let m = resto % 60;
    if dias > 0 {
        format!("{}d {}h", dias, h)
    } else {
        format!("{}h{:02}", h, m)
    }
}

// ---------------------------------------------------------------------------
// Relatório em texto
// ---------------------------------------------------------------------------

fn linha_carga(b: &Bateria) -> Option<String> {
    let pct = b.carga_pct()?;
    if let (Some(agora), Some(cheia)) = (b.carga_agora_uah, b.carga_cheia_uah) {
        Some(format!(
            "carga: {}% ({} de {} mAh)",
            fmt_pt(pct, 1),
            fmt_milhar(agora / 1000),
            fmt_milhar(cheia / 1000)
        ))
    } else if let (Some(agora), Some(cheia)) = (b.energia_agora_uwh, b.energia_cheia_uwh) {
        Some(format!(
            "carga: {}% ({} de {} mWh)",
            fmt_pt(pct, 1),
            fmt_milhar(agora / 1000),
            fmt_milhar(cheia / 1000)
        ))
    } else {
        Some(format!("carga: {}%", fmt_pt(pct, 1)))
    }
}

fn linha_saude(b: &Bateria) -> Option<String> {
    let saude = b.saude_pct()?;
    let desgaste = 100.0 - saude;
    if let (Some(cheia), Some(projeto)) = (b.carga_cheia_uah, b.carga_projeto_uah) {
        Some(format!(
            "saúde: {}% ({} de {} mAh de projeto) · desgaste: {}%",
            fmt_pt(saude, 1),
            fmt_milhar(cheia / 1000),
            fmt_milhar(projeto / 1000),
            fmt_pt(desgaste, 1)
        ))
    } else if let (Some(cheia), Some(projeto)) = (b.energia_cheia_uwh, b.energia_projeto_uwh) {
        Some(format!(
            "saúde: {}% ({} de {} mWh de projeto) · desgaste: {}%",
            fmt_pt(saude, 1),
            fmt_milhar(cheia / 1000),
            fmt_milhar(projeto / 1000),
            fmt_pt(desgaste, 1)
        ))
    } else {
        Some(format!(
            "saúde: {}% · desgaste: {}%",
            fmt_pt(saude, 1),
            fmt_pt(desgaste, 1)
        ))
    }
}

/// Relatório completo em texto puro (CLI `demo`/`analise`).
pub fn relatorio_texto(titulo: &str, fonte: &str, baterias: &[Bateria]) -> String {
    let mut s = String::new();
    s.push_str(&format!("ARA 487 · Bateria — {}\n", titulo));
    s.push_str(&format!("fonte: {}\n", fonte));
    match nota_geral(baterias) {
        Some(nota) => s.push_str(&format!(
            "baterias: {} · nota geral: {}/100\n",
            baterias.len(),
            nota
        )),
        None => s.push_str(&format!("baterias: {}\n", baterias.len())),
    }
    if baterias.is_empty() {
        s.push_str("\nnenhuma bateria encontrada nesta fonte.\n");
        s.push_str("dica: em máquina virtual ou desktop sem bateria isso é o esperado;\n");
        s.push_str("rode `ara487 demo` para ver o laboratório com dados de exemplo.\n");
        return s;
    }
    for b in baterias {
        s.push('\n');
        let tecnologia = b.tecnologia.as_deref().unwrap_or("tecnologia desconhecida");
        s.push_str(&format!("[{}] {} · {}\n", b.nome, tecnologia, b.estado_pt()));
        if let (Some(fab), Some(modelo)) = (&b.fabricante, &b.modelo) {
            s.push_str(&format!("  frasco: {} {}\n", fab, modelo));
        }
        if let Some(linha) = linha_carga(b) {
            s.push_str(&format!("  {}\n", linha));
        }
        if let Some(linha) = linha_saude(b) {
            s.push_str(&format!("  {}\n", linha));
        }
        let mut medidas: Vec<String> = Vec::new();
        if let Some(ciclos) = b.ciclos {
            medidas.push(format!("ciclos: {}", ciclos));
        }
        if let Some(v) = b.tensao_v() {
            medidas.push(format!("tensão: {} V", fmt_pt(v, 3)));
        }
        if let Some(i) = b.corrente_a() {
            medidas.push(format!("corrente: {} A", fmt_pt(i, 3)));
        }
        if let Some(p) = b.potencia_w() {
            medidas.push(format!("potência: {} W", fmt_pt(p, 2)));
        }
        if let Some(t) = b.temperatura_c() {
            medidas.push(format!("temperatura: {} °C", fmt_pt(t, 1)));
        }
        if !medidas.is_empty() {
            s.push_str(&format!("  {}\n", medidas.join(" · ")));
        }
        if let Some((tipo, horas)) = b.tempo_horas() {
            let rotulo = if tipo == "restante" {
                "tempo estimado restante"
            } else {
                "tempo estimado até encher"
            };
            s.push_str(&format!("  {}: {}\n", rotulo, fmt_tempo(horas)));
        }
        if let Some(nota) = b.nota() {
            s.push_str(&format!("  nota: {}/100\n", nota));
        }
        for d in b.diagnosticos() {
            let marca = match d.nivel {
                "critico" | "alto" => "!!",
                "atencao" => "! ",
                "ok" => "ok",
                _ => "· ",
            };
            s.push_str(&format!("  {} {}\n", marca, d.texto));
        }
    }
    s
}

/// Resumo curto de uma linha por bateria (CLI `scan`).
pub fn resumo_texto(fonte: &str, baterias: &[Bateria]) -> String {
    let mut s = String::new();
    s.push_str(&format!("ARA 487 · Bateria — varredura de {}\n", fonte));
    if baterias.is_empty() {
        s.push_str("nenhuma bateria encontrada (adaptadores de tomada não contam).\n");
        return s;
    }
    for b in baterias {
        let carga = b
            .carga_pct()
            .map(|c| format!("{}%", fmt_pt(c, 1)))
            .unwrap_or_else(|| "?%".to_string());
        let saude = b
            .saude_pct()
            .map(|c| format!("{}%", fmt_pt(c, 1)))
            .unwrap_or_else(|| "?".to_string());
        let ciclos = b
            .ciclos
            .map(|c| c.to_string())
            .unwrap_or_else(|| "?".to_string());
        let nota = b
            .nota()
            .map(|n| format!("{}/100", n))
            .unwrap_or_else(|| "—".to_string());
        s.push_str(&format!(
            "{}  {:<14} carga {:>6} · saúde {:>6} · ciclos {:>5} · nota {}\n",
            b.nome,
            b.estado_pt(),
            carga,
            saude,
            ciclos,
            nota
        ));
    }
    if let Some(nota) = nota_geral(baterias) {
        s.push_str(&format!("nota geral: {}/100\n", nota));
    }
    s
}

// ---------------------------------------------------------------------------
// JSON (manual, sem crates)
// ---------------------------------------------------------------------------

/// Escapa uma string para JSON (inclui `<`, `>` e `&` como \uXXXX para o
/// JSON poder morar dentro de um `<script>` sem fechar a tag).
pub fn esc_json(texto: &str) -> String {
    let mut s = String::with_capacity(texto.len() + 2);
    s.push('"');
    for c in texto.chars() {
        match c {
            '"' => s.push_str("\\\""),
            '\\' => s.push_str("\\\\"),
            '\n' => s.push_str("\\n"),
            '\r' => s.push_str("\\r"),
            '\t' => s.push_str("\\t"),
            '<' => s.push_str("\\u003c"),
            '>' => s.push_str("\\u003e"),
            '&' => s.push_str("\\u0026"),
            c if (c as u32) < 0x20 => s.push_str(&format!("\\u{:04x}", c as u32)),
            c => s.push(c),
        }
    }
    s.push('"');
    s
}

fn num_json(valor: Option<f64>, casas: usize) -> String {
    match valor {
        Some(v) if v.is_finite() => format!("{:.*}", casas, v),
        _ => "null".to_string(),
    }
}

fn int_json(valor: Option<i64>) -> String {
    match valor {
        Some(v) => v.to_string(),
        None => "null".to_string(),
    }
}

fn texto_json(valor: &Option<String>) -> String {
    match valor {
        Some(t) => esc_json(t),
        None => "null".to_string(),
    }
}

/// JSON de uma bateria.
pub fn bateria_json(b: &Bateria) -> String {
    let (tempo_tipo, tempo_horas) = match b.tempo_horas() {
        Some((tipo, horas)) => (esc_json(tipo), num_json(Some(horas), 3)),
        None => ("null".to_string(), "null".to_string()),
    };
    let diagnosticos: Vec<String> = b
        .diagnosticos()
        .iter()
        .map(|d| {
            format!(
                "{{\"nivel\":{},\"texto\":{}}}",
                esc_json(d.nivel),
                esc_json(&d.texto)
            )
        })
        .collect();
    format!(
        concat!(
            "{{",
            "\"nome\":{},\"tipo\":{},\"estado\":{},\"estado_bruto\":{},",
            "\"tecnologia\":{},\"fabricante\":{},\"modelo\":{},\"presente\":{},",
            "\"carga_pct\":{},\"saude_pct\":{},\"desgaste_pct\":{},\"ciclos\":{},",
            "\"tensao_v\":{},\"corrente_a\":{},\"potencia_w\":{},\"temperatura_c\":{},",
            "\"carga_mah\":{{\"agora\":{},\"cheia\":{},\"projeto\":{}}},",
            "\"tempo_tipo\":{},\"tempo_horas\":{},\"nota\":{},",
            "\"diagnosticos\":[{}]",
            "}}"
        ),
        esc_json(&b.nome),
        esc_json(&b.tipo),
        esc_json(b.estado_pt()),
        esc_json(&b.estado_bruto),
        texto_json(&b.tecnologia),
        texto_json(&b.fabricante),
        texto_json(&b.modelo),
        b.presente,
        num_json(b.carga_pct(), 1),
        num_json(b.saude_pct(), 1),
        num_json(b.desgaste_pct(), 1),
        int_json(b.ciclos),
        num_json(b.tensao_v(), 3),
        num_json(b.corrente_a(), 3),
        num_json(b.potencia_w(), 2),
        num_json(b.temperatura_c(), 1),
        int_json(b.carga_agora_uah.map(|v| v / 1000)),
        int_json(b.carga_cheia_uah.map(|v| v / 1000)),
        int_json(b.carga_projeto_uah.map(|v| v / 1000)),
        tempo_tipo,
        tempo_horas,
        int_json(b.nota()),
        diagnosticos.join(",")
    )
}

/// JSON do relatório inteiro (CLI `--json` e API web).
pub fn relatorio_json(fonte: &str, baterias: &[Bateria]) -> String {
    let itens: Vec<String> = baterias.iter().map(bateria_json).collect();
    format!(
        "{{\"agente\":{},\"fonte\":{},\"total\":{},\"nota_geral\":{},\"baterias\":[{}]}}",
        esc_json("ARA 487 · Bateria"),
        esc_json(fonte),
        baterias.len(),
        int_json(nota_geral(baterias)),
        itens.join(",")
    )
}
