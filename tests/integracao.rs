//! Testes de integração do ARA 487 · Bateria.
//! A demo e os testes nunca leem /sys: usam dados embutidos e a fixture
//! `exemplo/` (uma árvore power_supply de mentirinha, versionada no repo).

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;

use ara487::grafico::{grafico_demo, grafico_svg};
use ara487::historico;
use ara487::nucleo::{
    dados_demo, fmt_milhar, fmt_pt, fmt_tempo, ler_power_supply, nota_geral, relatorio_json,
    relatorio_texto, Bateria,
};
use ara487::web::{atender, pagina_html, Estado};

fn raiz_repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn quase(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.05
}

// --- demo determinística e âncoras ----------------------------------------

#[test]
fn demo_tem_dois_frascos_com_valores_ancora() {
    let baterias = dados_demo();
    assert_eq!(baterias.len(), 2);
    let bat0 = &baterias[0];
    assert_eq!(bat0.nome, "BAT0");
    assert_eq!(bat0.estado_pt(), "Descarregando");
    assert!(quase(bat0.carga_pct().unwrap(), 78.0));
    assert!(quase(bat0.saude_pct().unwrap(), 83.3));
    assert!(quase(bat0.desgaste_pct().unwrap(), 16.7));
    assert_eq!(bat0.ciclos, Some(412));
    assert!(quase(bat0.tensao_v().unwrap(), 11.482));
    assert!(quase(bat0.potencia_w().unwrap(), 14.24));
    let (tipo, horas) = bat0.tempo_horas().unwrap();
    assert_eq!(tipo, "restante");
    assert_eq!(fmt_tempo(horas), "2h25");
    assert_eq!(bat0.nota(), Some(76));

    let bat1 = &baterias[1];
    assert_eq!(bat1.nome, "BAT1");
    assert_eq!(bat1.estado_pt(), "Carregando");
    assert!(quase(bat1.carga_pct().unwrap(), 64.0));
    assert!(quase(bat1.saude_pct().unwrap(), 95.7));
    assert!(quase(bat1.desgaste_pct().unwrap(), 4.3));
    assert_eq!(bat1.ciclos, Some(87));
    assert!(quase(bat1.potencia_w().unwrap(), 6.47));
    let (tipo, horas) = bat1.tempo_horas().unwrap();
    assert_eq!(tipo, "ate_cheia");
    assert_eq!(fmt_tempo(horas), "54 min");
    assert_eq!(bat1.nota(), Some(94));

    assert_eq!(nota_geral(&baterias), Some(82));
}

#[test]
fn demo_e_deterministica() {
    assert_eq!(dados_demo(), dados_demo());
    let a = relatorio_texto("demonstração", "exemplo", &dados_demo());
    let b = relatorio_texto("demonstração", "exemplo", &dados_demo());
    assert_eq!(a, b);
    assert!(a.contains("nota geral: 82/100"));
    assert!(a.contains("saúde: 83,3% (3.842 de 4.610 mAh de projeto) · desgaste: 16,7%"));
    assert!(a.contains("tempo estimado restante: 2h25"));
    assert!(a.contains("tempo estimado até encher: 54 min"));
}

#[test]
fn json_da_demo_carrega_as_ancoras() {
    let json = relatorio_json("demonstração", &dados_demo());
    assert!(json.contains("\"nota_geral\":82"));
    assert!(json.contains("\"nome\":\"BAT0\""));
    assert!(json.contains("\"carga_pct\":78.0"));
    assert!(json.contains("\"saude_pct\":83.3"));
    assert!(json.contains("\"tempo_tipo\":\"restante\""));
    assert!(json.contains("\"tempo_horas\":2.417"));
    assert!(json.contains("\"nota\":94"));
}

// --- leitura de uma árvore power_supply (fixture exemplo/) -----------------

#[test]
fn fixture_exemplo_espelha_a_demo_e_ignora_a_tomada() {
    let baterias = ler_power_supply(&raiz_repo().join("exemplo")).unwrap();
    // AC (type=Mains) fica de fora; BAT0 e BAT1 entram, ordenadas.
    assert_eq!(baterias.len(), 2);
    assert_eq!(baterias[0].nome, "BAT0");
    assert_eq!(baterias[1].nome, "BAT1");
    assert_eq!(baterias, dados_demo());
}

#[test]
fn raiz_inexistente_e_erro_claro() {
    let erro = ler_power_supply(Path::new("/nao/existe-487/power_supply")).unwrap_err();
    assert!(erro.contains("não consegui listar"));
}

#[test]
fn bateria_so_com_energia_tambem_calcula() {
    // Muitas baterias expõem energy_* (µWh) em vez de charge_* (µAh).
    let b = Bateria {
        nome: "BAT9".to_string(),
        estado_bruto: "Discharging".to_string(),
        energia_agora_uwh: Some(20_000_000),
        energia_cheia_uwh: Some(40_000_000),
        energia_projeto_uwh: Some(50_000_000),
        potencia_uw: Some(10_000_000),
        ciclos: Some(100),
        ..Bateria::default()
    };
    assert!(quase(b.carga_pct().unwrap(), 50.0));
    assert!(quase(b.saude_pct().unwrap(), 80.0));
    assert!(quase(b.potencia_w().unwrap(), 10.0));
    let (tipo, horas) = b.tempo_horas().unwrap();
    assert_eq!(tipo, "restante");
    assert!(quase(horas, 2.0));
}

#[test]
fn corrente_negativa_e_potencia_por_volt_vezes_ampere() {
    let b = Bateria {
        estado_bruto: "Discharging".to_string(),
        carga_agora_uah: Some(1_000_000),
        carga_cheia_uah: Some(2_000_000),
        carga_projeto_uah: Some(2_000_000),
        tensao_uv: Some(10_000_000),
        corrente_ua: Some(-500_000), // driver que reporta negativa
        ..Bateria::default()
    };
    assert!(quase(b.corrente_a().unwrap(), 0.5));
    assert!(quase(b.potencia_w().unwrap(), 5.0));
    assert_eq!(fmt_tempo(b.tempo_horas().unwrap().1), "2h00");
}

#[test]
fn sem_projeto_nao_ha_saude_nem_nota() {
    let b = Bateria {
        capacidade_pct: Some(55.0),
        ..Bateria::default()
    };
    assert!(quase(b.carga_pct().unwrap(), 55.0));
    assert_eq!(b.saude_pct(), None);
    assert_eq!(b.nota(), None);
    assert!(b
        .diagnosticos()
        .iter()
        .any(|d| d.texto.contains("saúde não calculável")));
}

#[test]
fn diagnosticos_acendem_nos_limiares() {
    let critica = Bateria {
        estado_bruto: "Discharging".to_string(),
        capacidade_pct: Some(10.0),
        carga_cheia_uah: Some(1_300_000),
        carga_projeto_uah: Some(2_000_000), // saúde 65%
        ciclos: Some(900),
        temperatura_decic: Some(470),
        ..Bateria::default()
    };
    let niveis: Vec<&str> = critica.diagnosticos().iter().map(|d| d.nivel).collect();
    assert!(niveis.contains(&"critico"));
    assert!(niveis.iter().filter(|n| **n == "alto").count() >= 3);
}

// --- formatação ------------------------------------------------------------

#[test]
fn formatacao_pt_br() {
    assert_eq!(fmt_pt(83.34, 1), "83,3");
    assert_eq!(fmt_pt(11.482, 3), "11,482");
    assert_eq!(fmt_milhar(3842), "3.842");
    assert_eq!(fmt_milhar(4610), "4.610");
    assert_eq!(fmt_milhar(87), "87");
    assert_eq!(fmt_milhar(1_234_567), "1.234.567");
    assert_eq!(fmt_tempo(0.9), "54 min");
    assert_eq!(fmt_tempo(2.417), "2h25");
    assert_eq!(fmt_tempo(27.5), "1d 3h");
}

// --- histórico --------------------------------------------------------------

fn caminho_temporario(nome: &str) -> PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!("ara487-{}-{}", std::process::id(), nome));
    let _ = std::fs::remove_file(&p);
    p
}

#[test]
fn historico_grava_le_e_resume_a_tendencia() {
    let arquivo = caminho_temporario("historico.tsv");
    let baterias = dados_demo();
    let epoch1 = historico::data_para_epoch(2026, 1, 15);
    let epoch2 = historico::data_para_epoch(2026, 12, 14);
    assert_eq!(historico::registrar(&arquivo, &baterias, epoch1).unwrap(), 2);
    assert_eq!(historico::registrar(&arquivo, &baterias, epoch2).unwrap(), 2);

    let (registros, ignoradas) = historico::ler(&arquivo).unwrap();
    assert_eq!(registros.len(), 4);
    assert_eq!(ignoradas, 0);
    let tendencias = historico::tendencias(&registros);
    assert_eq!(tendencias.len(), 2);
    let bat0 = &tendencias[0];
    assert_eq!(bat0.nome, "BAT0");
    assert_eq!(bat0.registros, 2);
    assert!(quase(bat0.saude_ultima.unwrap(), 83.3));
    assert!(quase(bat0.delta_saude().unwrap(), 0.0));
    assert_eq!(bat0.ciclos_ultimo, Some(412));

    let texto = historico::resumo_texto(&arquivo, &registros, ignoradas);
    assert!(texto.contains("registros: 4"));
    assert!(texto.contains("de 2026-01-15 a 2026-12-14"));
    let json = historico::resumo_json(&arquivo, &registros, ignoradas);
    assert!(json.contains("\"registros\":4"));
    let _ = std::fs::remove_file(&arquivo);
}

#[test]
fn historico_ignora_linhas_quebradas_e_conta() {
    let arquivo = caminho_temporario("quebrado.tsv");
    std::fs::write(
        &arquivo,
        "# comentário\nlinha quebrada\n1768435200\tBAT0\t92.0\t99.2\t18\tDischarging\n\n",
    )
    .unwrap();
    let (registros, ignoradas) = historico::ler(&arquivo).unwrap();
    assert_eq!(registros.len(), 1);
    assert_eq!(ignoradas, 1);
    assert_eq!(registros[0].ciclos, Some(18));
    let _ = std::fs::remove_file(&arquivo);
}

#[test]
fn datas_epoch_ida_e_volta() {
    assert_eq!(historico::epoch_para_data(0), (1970, 1, 1, 0, 0, 0));
    assert_eq!(historico::data_para_epoch(1970, 1, 1), 0);
    assert_eq!(historico::fmt_data(historico::data_para_epoch(2026, 12, 14)), "2026-12-14");
    assert_eq!(historico::fmt_data(historico::data_para_epoch(2024, 2, 29)), "2024-02-29");
    assert_eq!(historico::fmt_data(historico::data_para_epoch(2000, 3, 1)), "2000-03-01");
}

#[test]
fn historico_demo_desce_de_99_para_83() {
    let registros = historico::historico_demo();
    assert_eq!(registros.len(), 12);
    assert!(quase(registros[0].saude_pct.unwrap(), 99.2));
    assert!(quase(registros[11].saude_pct.unwrap(), 83.3));
    assert_eq!(registros[11].ciclos, Some(412));
    let tendencias = historico::tendencias(&registros);
    assert!(quase(tendencias[0].delta_saude().unwrap(), -15.9));
}

// --- gráfico ----------------------------------------------------------------

#[test]
fn grafico_bate_byte_a_byte_com_o_asset() {
    let esperado = std::fs::read_to_string(raiz_repo().join("assets/grafico.svg"))
        .expect("assets/grafico.svg precisa existir no repo");
    assert_eq!(grafico_demo(), esperado);
    assert!(esperado.contains("limiar de troca: 80%"));
    assert!(esperado.contains("99,2% · 18 ciclos"));
    assert!(esperado.contains("83,3% · 412 ciclos"));
}

#[test]
fn grafico_sem_registros_avisa_em_vez_de_quebrar() {
    let svg = grafico_svg(&[], "Vazio", "sem dados");
    assert!(svg.contains("sem registros"));
    assert!(svg.starts_with("<svg"));
}

// --- página e servidor web ---------------------------------------------------

#[test]
fn pagina_e_o_laboratorio_voltaico_sem_rede_externa() {
    let pagina = pagina_html();
    assert!(pagina.contains("ARA 487 · BATERIA"));
    assert!(pagina.contains("placa-cobre"));
    assert!(pagina.contains("placa-zinco"));
    assert!(pagina.contains("voltimetro"));
    assert!(pagina.contains("127.0.0.1:4870"));
    // nenhum recurso externo: sem http/https em src/href de CDN
    assert!(!pagina.contains("src=\"http"));
    assert!(!pagina.contains("href=\"http"));
    assert!(!pagina.contains("fonts.googleapis"));
}

fn subir_servidor() -> (u16, PathBuf) {
    let ouvinte = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let porta = ouvinte.local_addr().unwrap().port();
    let historico = caminho_temporario("web-historico.tsv");
    let estado = Estado {
        raiz: raiz_repo().join("exemplo"),
        historico: historico.clone(),
    };
    std::thread::spawn(move || atender(ouvinte, estado));
    (porta, historico)
}

fn pedir(porta: u16, metodo: &str, caminho: &str) -> (u16, String) {
    let mut fluxo = TcpStream::connect(("127.0.0.1", porta)).unwrap();
    let pedido = format!(
        "{} {} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
        metodo, caminho
    );
    fluxo.write_all(pedido.as_bytes()).unwrap();
    let mut resposta = String::new();
    fluxo.read_to_string(&mut resposta).unwrap();
    let status: u16 = resposta
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    (status, resposta)
}

#[test]
fn api_responde_200_400_404_405() {
    let (porta, historico) = subir_servidor();

    let (status, corpo) = pedir(porta, "GET", "/");
    assert_eq!(status, 200);
    assert!(corpo.contains("text/html"));
    assert!(corpo.contains("BATERIA"));

    let (status, corpo) = pedir(porta, "GET", "/api/demo");
    assert_eq!(status, 200);
    assert!(corpo.contains("\"nota_geral\":82"));

    let (status, corpo) = pedir(porta, "GET", "/api/baterias");
    assert_eq!(status, 200);
    assert!(corpo.contains("\"total\":2"));

    let (status, corpo) = pedir(porta, "GET", "/api/grafico.svg");
    assert_eq!(status, 200);
    assert!(corpo.contains("image/svg+xml"));
    assert!(corpo.contains("limiar de troca"));

    let (status, _) = pedir(porta, "GET", "/api/demo?formato=xml");
    assert_eq!(status, 400);

    let (status, corpo) = pedir(porta, "GET", "/api/nao-existe");
    assert_eq!(status, 404);
    assert!(corpo.contains("não encontrado"));

    let (status, corpo) = pedir(porta, "POST", "/api/demo");
    assert_eq!(status, 405);
    assert!(corpo.contains("Allow: GET, HEAD"));

    let (status, _) = pedir(porta, "GET", "/api/registrar");
    assert_eq!(status, 405);

    // registrar de verdade grava no histórico temporário
    let (status, corpo) = pedir(porta, "POST", "/api/registrar");
    assert_eq!(status, 200);
    assert!(corpo.contains("\"registrados\":2"));
    let (status, corpo) = pedir(porta, "GET", "/api/historico");
    assert_eq!(status, 200);
    assert!(corpo.contains("\"registros\":2"));
    let _ = std::fs::remove_file(&historico);
}

// --- CLI ---------------------------------------------------------------------

fn rodar_cli(args: &[&str]) -> (bool, String, String) {
    let saida = Command::new(env!("CARGO_BIN_EXE_ara487"))
        .args(args)
        .output()
        .unwrap();
    (
        saida.status.success(),
        String::from_utf8_lossy(&saida.stdout).into_owned(),
        String::from_utf8_lossy(&saida.stderr).into_owned(),
    )
}

#[test]
fn cli_demo_help_e_erro() {
    let (ok, stdout, _) = rodar_cli(&["demo"]);
    assert!(ok);
    assert!(stdout.contains("nota geral: 82/100"));

    let (ok, stdout, _) = rodar_cli(&["help"]);
    assert!(ok);
    assert!(stdout.contains("127.0.0.1:4870"));
    assert!(stdout.contains("registrar"));

    let (ok, _, stderr) = rodar_cli(&["explodir"]);
    assert!(!ok);
    assert!(stderr.contains("comando desconhecido"));

    let (ok, _, stderr) = rodar_cli(&["demo", "--voar"]);
    assert!(!ok);
    assert!(stderr.contains("opção desconhecida"));
}

#[test]
fn cli_scan_na_fixture_e_grafico_temporario() {
    let exemplo = raiz_repo().join("exemplo");
    let (ok, stdout, _) = rodar_cli(&["scan", "--raiz", exemplo.to_str().unwrap()]);
    assert!(ok);
    assert!(stdout.contains("BAT0"));
    assert!(stdout.contains("nota geral: 82/100"));

    let destino = caminho_temporario("grafico.svg");
    let (ok, stdout, _) = rodar_cli(&["grafico", destino.to_str().unwrap()]);
    assert!(ok);
    assert!(stdout.contains("gráfico escrito"));
    let gerado = std::fs::read_to_string(&destino).unwrap();
    assert_eq!(gerado, grafico_demo());
    let _ = std::fs::remove_file(&destino);
}
