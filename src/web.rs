//! Laboratório web do Bateria: servidor HTTP mínimo (só stdlib), escutando
//! apenas em 127.0.0.1, e a página-objeto — bancada de madeira escura com
//! frascos de vidro de pilha voltaica, placas de cobre e zinco, voltímetro
//! analógico de agulha e caderno de anotações. Sem fontes nem CDN externos.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::time::Duration;

use crate::grafico::grafico_demo;
use crate::historico;
use crate::nucleo::{dados_demo, esc_json, ler_power_supply, relatorio_json};
use crate::{PORTA, RAIZ_SYS};

/// De onde o servidor lê: raiz do sysfs e arquivo de histórico.
#[derive(Debug, Clone)]
pub struct Estado {
    pub raiz: PathBuf,
    pub historico: PathBuf,
}

impl Default for Estado {
    fn default() -> Self {
        Estado {
            raiz: PathBuf::from(RAIZ_SYS),
            historico: historico::caminho_padrao(),
        }
    }
}

/// Sobe o laboratório em `127.0.0.1:porta` (nunca em 0.0.0.0).
pub fn servir(porta: u16) -> Result<(), String> {
    let ouvinte = TcpListener::bind(("127.0.0.1", porta))
        .map_err(|e| format!("não consegui escutar em 127.0.0.1:{}: {}", porta, e))?;
    println!("ARA 487 · Bateria — laboratório em http://127.0.0.1:{}/", porta);
    println!("(só nesta máquina; Ctrl+C para apagar as lamparinas)");
    atender(ouvinte, Estado::default());
    Ok(())
}

/// Aceita conexões para sempre, uma thread por visita. Público para os
/// testes poderem subir o servidor numa porta efêmera.
pub fn atender(ouvinte: TcpListener, estado: Estado) {
    for conexao in ouvinte.incoming() {
        if let Ok(fluxo) = conexao {
            let estado = estado.clone();
            std::thread::spawn(move || {
                let _ = tratar(fluxo, &estado);
            });
        }
    }
}

struct Resposta {
    status: u16,
    tipo: &'static str,
    corpo: Vec<u8>,
    permitir: Option<&'static str>,
}

fn json_resposta(status: u16, corpo: String) -> Resposta {
    Resposta {
        status,
        tipo: "application/json; charset=utf-8",
        corpo: corpo.into_bytes(),
        permitir: None,
    }
}

fn erro_json(status: u16, mensagem: &str) -> Resposta {
    json_resposta(status, format!("{{\"erro\":{}}}", esc_json(mensagem)))
}

fn tratar(mut fluxo: TcpStream, estado: &Estado) -> std::io::Result<()> {
    let _ = fluxo.set_read_timeout(Some(Duration::from_secs(5)));
    let mut buffer = [0u8; 16384];
    let lidos = fluxo.read(&mut buffer)?;
    let pedido = String::from_utf8_lossy(&buffer[..lidos]).into_owned();
    let primeira_linha = pedido.lines().next().unwrap_or("").trim().to_string();
    let partes: Vec<&str> = primeira_linha.split_whitespace().collect();
    if partes.len() < 2 {
        return responder(&mut fluxo, erro_json(400, "pedido malformado"), false);
    }
    let metodo = partes[0].to_uppercase();
    let alvo = partes[1].to_string();
    let (caminho, consulta) = match alvo.split_once('?') {
        Some((c, q)) => (c.to_string(), q.to_string()),
        None => (alvo.clone(), String::new()),
    };
    let so_cabecalho = metodo == "HEAD";
    let resposta = rotear(&metodo, &caminho, &consulta, estado);
    responder(&mut fluxo, resposta, so_cabecalho)
}

fn parametro<'a>(consulta: &'a str, nome: &str) -> Option<&'a str> {
    consulta.split('&').find_map(|par| {
        let (chave, valor) = par.split_once('=')?;
        if chave == nome {
            Some(valor)
        } else {
            None
        }
    })
}

fn rotear(metodo: &str, caminho: &str, consulta: &str, estado: &Estado) -> Resposta {
    let conhecidos = [
        "/",
        "/api/demo",
        "/api/baterias",
        "/api/historico",
        "/api/grafico.svg",
        "/api/registrar",
    ];
    if !conhecidos.contains(&caminho) {
        return erro_json(404, &format!("caminho não encontrado: {}", caminho));
    }
    // formato diferente de json nos endpoints JSON é pedido inválido
    if caminho.starts_with("/api/") && caminho != "/api/grafico.svg" {
        if let Some(formato) = parametro(consulta, "formato") {
            if formato != "json" {
                return erro_json(
                    400,
                    &format!("formato não suportado: {} (use formato=json)", formato),
                );
            }
        }
    }
    match (metodo, caminho) {
        ("GET" | "HEAD", "/") => Resposta {
            status: 200,
            tipo: "text/html; charset=utf-8",
            corpo: pagina_html().into_bytes(),
            permitir: None,
        },
        ("GET" | "HEAD", "/api/demo") => json_resposta(
            200,
            relatorio_json("demonstração (dados de exemplo embutidos)", &dados_demo()),
        ),
        ("GET" | "HEAD", "/api/baterias") => {
            let fonte = estado.raiz.display().to_string();
            match ler_power_supply(&estado.raiz) {
                Ok(baterias) => json_resposta(200, relatorio_json(&fonte, &baterias)),
                Err(_) => json_resposta(200, relatorio_json(&fonte, &[])),
            }
        }
        ("GET" | "HEAD", "/api/historico") => {
            match historico::ler(&estado.historico) {
                Ok((registros, ignoradas)) => json_resposta(
                    200,
                    historico::resumo_json(&estado.historico, &registros, ignoradas),
                ),
                Err(_) => json_resposta(
                    200,
                    historico::resumo_json(&estado.historico, &[], 0),
                ),
            }
        }
        ("GET" | "HEAD", "/api/grafico.svg") => Resposta {
            status: 200,
            tipo: "image/svg+xml; charset=utf-8",
            corpo: grafico_demo().into_bytes(),
            permitir: None,
        },
        ("POST", "/api/registrar") => {
            let baterias = ler_power_supply(&estado.raiz).unwrap_or_default();
            if baterias.is_empty() {
                return erro_json(
                    400,
                    "nenhuma bateria encontrada para registrar nesta máquina",
                );
            }
            let epoch = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            match historico::registrar(&estado.historico, &baterias, epoch) {
                Ok(n) => json_resposta(
                    200,
                    format!(
                        "{{\"registrados\":{},\"arquivo\":{}}}",
                        n,
                        esc_json(&estado.historico.display().to_string())
                    ),
                ),
                Err(e) => erro_json(400, &e),
            }
        }
        _ => {
            let permitir = if caminho == "/api/registrar" {
                "POST"
            } else {
                "GET, HEAD"
            };
            let mut r = erro_json(
                405,
                &format!("método {} não permitido em {}", metodo, caminho),
            );
            r.permitir = Some(permitir);
            r
        }
    }
}

fn responder(fluxo: &mut TcpStream, resposta: Resposta, so_cabecalho: bool) -> std::io::Result<()> {
    let razao = match resposta.status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        _ => "Erro",
    };
    let mut cabecalho = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n",
        resposta.status,
        razao,
        resposta.tipo,
        resposta.corpo.len()
    );
    if let Some(permitir) = resposta.permitir {
        cabecalho.push_str(&format!("Allow: {}\r\n", permitir));
    }
    cabecalho.push_str("\r\n");
    fluxo.write_all(cabecalho.as_bytes())?;
    if !so_cabecalho {
        fluxo.write_all(&resposta.corpo)?;
    }
    fluxo.flush()
}

/// A página do laboratório, com os dados de demonstração já embutidos
/// (a leitura real vem de `/api/baterias` quando o usuário pede).
pub fn pagina_html() -> String {
    let demo = relatorio_json("demonstração (dados de exemplo embutidos)", &dados_demo());
    PAGINA
        .replace("__DEMO_JSON__", &demo)
        .replace("__PORTA__", &PORTA.to_string())
}

const PAGINA: &str = r##"<!DOCTYPE html>
<html lang="pt-BR">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>ARA 487 · Bateria — laboratório de pilha voltaica</title>
<style>
  * { box-sizing: border-box; }
  body {
    margin: 0; min-height: 100vh; color: #e8dcc0;
    font-family: Georgia, "Times New Roman", serif;
    background:
      radial-gradient(ellipse 90% 60% at 50% 0%, rgba(255,190,90,.14), transparent 60%),
      repeating-linear-gradient(90deg, rgba(0,0,0,.16) 0 2px, transparent 2px 118px),
      linear-gradient(180deg, #3a2d20 0%, #2c2117 55%, #1e150e 100%);
  }
  .placa {
    max-width: 1080px; margin: 26px auto 6px; text-align: center;
    padding: 18px 20px 14px; position: relative;
    background: linear-gradient(180deg, #8a6a35, #6e5226 55%, #7d5f2c);
    border: 2px solid #4c3a18; border-radius: 10px;
    box-shadow: inset 0 1px 0 rgba(255,230,170,.55), inset 0 -3px 8px rgba(0,0,0,.45), 0 10px 26px rgba(0,0,0,.55);
  }
  .placa::before, .placa::after {
    content: ""; position: absolute; top: 10px; width: 13px; height: 13px; border-radius: 50%;
    background: radial-gradient(circle at 35% 30%, #f4d98c, #8a6a35 60%, #4c3a18);
    box-shadow: inset 0 0 0 2px rgba(76,58,24,.6);
  }
  .placa::before { left: 12px; } .placa::after { right: 12px; }
  .placa h1 {
    margin: 0; font-size: clamp(26px, 4.5vw, 40px); letter-spacing: .14em;
    color: #2e2110; text-shadow: 0 1px 0 rgba(255,232,175,.65);
  }
  .placa p {
    margin: 4px 0 0; font-family: "Segoe Script", "Bradley Hand", "Comic Sans MS", cursive;
    font-size: clamp(16px, 2.6vw, 21px); color: #3d2c12;
  }
  .controles {
    max-width: 1080px; margin: 16px auto 0; padding: 0 16px;
    display: flex; flex-wrap: wrap; gap: 10px; align-items: center; justify-content: center;
  }
  .controles button, .controles a.botao {
    font-family: inherit; font-size: 15px; cursor: pointer; text-decoration: none;
    color: #f0e2bd; background: linear-gradient(180deg, #5d4630, #46331f);
    border: 1px solid #2b1e10; border-radius: 8px; padding: 9px 16px;
    box-shadow: inset 0 1px 0 rgba(255,226,170,.35), 0 4px 10px rgba(0,0,0,.45);
  }
  .controles button:hover, .controles a.botao:hover { filter: brightness(1.14); }
  .controles button.ativo {
    background: linear-gradient(180deg, #a67c3d, #7d5a26); color: #fff6dd;
    box-shadow: inset 0 1px 0 rgba(255,240,200,.6), 0 0 0 2px rgba(214,178,106,.5), 0 4px 10px rgba(0,0,0,.45);
  }
  .controles button:focus-visible, .controles a.botao:focus-visible, .frasco:focus-visible {
    outline: 3px solid #d6b26a; outline-offset: 2px;
  }
  #aviso { max-width: 1080px; margin: 10px auto 0; padding: 0 16px; text-align: center;
    font-style: italic; color: #d9c69a; min-height: 1.2em; }
  .bancada {
    max-width: 1080px; margin: 8px auto 0; padding: 26px 22px 0;
    display: flex; flex-wrap: wrap; gap: 30px; justify-content: center; align-items: flex-end;
    position: relative;
  }
  .fios { position: absolute; top: -6px; left: 4%; width: 92%; height: 92px; pointer-events: none; opacity: .9; }
  .prateleira {
    position: relative; display: flex; gap: 44px; align-items: flex-end; padding: 0 30px;
  }
  .prateleira::after {
    content: ""; position: absolute; left: -14px; right: -14px; bottom: -20px; height: 20px;
    background:
      repeating-linear-gradient(90deg, rgba(0,0,0,.22) 0 2px, transparent 2px 92px),
      linear-gradient(180deg, #6b4a2c, #4a3018 60%, #38240f);
    border-radius: 3px; box-shadow: 0 14px 22px rgba(0,0,0,.6), inset 0 1px 0 rgba(255,214,150,.35);
  }
  .frasco {
    position: relative; width: 196px; height: 318px; cursor: pointer; background: none; border: none;
    padding: 0; font-family: inherit; transition: transform .25s ease;
  }
  .frasco:hover { transform: translateY(-3px); }
  .frasco.selecionado { transform: translateY(-7px); }
  .frasco .gargalo {
    position: absolute; top: 0; left: 50%; transform: translateX(-50%);
    width: 86px; height: 44px; border: 3px solid rgba(210,228,220,.55); border-bottom: none;
    border-radius: 10px 10px 0 0;
    background: linear-gradient(90deg, rgba(255,255,255,.16), rgba(255,255,255,.03) 40%, rgba(255,255,255,.12));
  }
  .frasco .rolha {
    position: absolute; top: -8px; left: 50%; transform: translateX(-50%) rotate(-2deg);
    width: 96px; height: 20px; border-radius: 6px;
    background: repeating-linear-gradient(90deg, #a97c4f 0 7px, #8f6539 7px 14px);
    box-shadow: 0 3px 6px rgba(0,0,0,.5), inset 0 1px 0 rgba(255,230,190,.6);
  }
  .frasco .vidro {
    position: absolute; top: 40px; left: 0; right: 0; bottom: 0; overflow: hidden;
    border: 3px solid rgba(210,228,220,.6); border-radius: 22px 22px 30px 30px;
    background: linear-gradient(100deg, rgba(255,255,255,.20), rgba(255,255,255,.04) 32%,
      rgba(160,200,185,.10) 70%, rgba(255,255,255,.14));
    box-shadow: inset 0 -18px 26px rgba(20,40,30,.35), 0 16px 24px rgba(0,0,0,.5);
  }
  .frasco.selecionado .vidro { border-color: rgba(232,196,116,.95); box-shadow: 0 0 0 3px rgba(214,178,106,.45), 0 18px 26px rgba(0,0,0,.55); }
  .frasco .liquido {
    position: absolute; left: 0; right: 0; bottom: 0;
    background: linear-gradient(180deg, rgba(168,214,178,.85), rgba(84,140,104,.88) 45%, rgba(46,96,68,.94));
    transition: height .8s ease;
  }
  .frasco.carregando .liquido {
    background: linear-gradient(180deg, rgba(190,228,170,.9), rgba(110,168,96,.9) 45%, rgba(62,120,66,.95));
  }
  .frasco .liquido::before {
    content: ""; position: absolute; top: -7px; left: -10%; width: 120%; height: 14px;
    border-radius: 50%; background: rgba(220,245,222,.55);
  }
  .frasco.agitado .liquido { animation: balanco .9s ease-in-out; }
  @keyframes balanco {
    0%, 100% { transform: rotate(0deg); }
    20% { transform: rotate(2.4deg) translateY(-4px); }
    45% { transform: rotate(-2deg) translateY(2px); }
    70% { transform: rotate(1.2deg); }
  }
  .placa-metal { position: absolute; top: 6px; width: 30px; height: 232px; border-radius: 4px 4px 8px 8px; }
  .placa-cobre {
    left: 40px;
    background: linear-gradient(90deg, #8a4a24, #d98a4e 38%, #b96a33 70%, #7c3f1c);
    box-shadow: inset 0 0 0 2px rgba(90,45,15,.55);
  }
  .placa-zinco {
    right: 40px;
    background: linear-gradient(90deg, #6d7278, #b9bec4 38%, #8d939a 70%, #5c6167);
    box-shadow: inset 0 0 0 2px rgba(50,54,60,.55);
  }
  .placa-metal::before {
    content: ""; position: absolute; top: -16px; left: 50%; transform: translateX(-50%);
    width: 12px; height: 12px; border-radius: 50%;
    background: radial-gradient(circle at 35% 30%, #f4d98c, #8a6a35 65%, #4c3a18);
  }
  .bolha {
    position: absolute; bottom: 8px; border-radius: 50%;
    border: 1.5px solid rgba(235,255,240,.75); background: rgba(255,255,255,.14);
    animation: subida linear infinite;
  }
  @keyframes subida {
    0% { transform: translateY(0) translateX(0); opacity: 0; }
    12% { opacity: .95; }
    88% { opacity: .8; }
    100% { transform: translateY(-196px) translateX(7px); opacity: 0; }
  }
  .rotulo {
    position: absolute; left: 50%; bottom: 26px; transform: translateX(-50%) rotate(-2.5deg);
    width: 138px; padding: 8px 10px 7px; text-align: center; color: #3d2c1e;
    background: linear-gradient(180deg, #f6ecd2, #e9d9b4);
    border: 1px solid #b39b66; border-radius: 3px;
    box-shadow: 0 4px 9px rgba(0,0,0,.4);
    font-family: "Segoe Script", "Bradley Hand", "Comic Sans MS", cursive;
  }
  .rotulo .nome { font-size: 21px; line-height: 1.05; }
  .rotulo .detalhe { font-size: 14px; color: #6b543a; }
  .rotulo .carga { font-size: 19px; color: #27436b; }
  .vazio {
    max-width: 420px; text-align: center; font-style: italic; color: #d9c69a;
    border: 2px dashed rgba(214,178,106,.5); border-radius: 12px; padding: 34px 26px;
  }
  .instrumentos { display: flex; flex-direction: column; align-items: center; gap: 18px; }
  .voltimetro { filter: drop-shadow(0 16px 22px rgba(0,0,0,.55)); }
  .caderno {
    width: 356px; max-width: 92vw; color: #33302a; padding: 20px 22px 16px 40px; position: relative;
    background:
      linear-gradient(90deg, transparent 30px, rgba(201,138,125,.75) 30px, rgba(201,138,125,.75) 32px, transparent 32px),
      repeating-linear-gradient(180deg, #f7efda 0 27px, #dcc9a0 27px 28px);
    border-radius: 4px 10px 10px 4px;
    box-shadow: 0 16px 28px rgba(0,0,0,.55), inset 4px 0 10px rgba(120,90,40,.25);
    transform: rotate(.6deg);
  }
  .caderno h2 {
    margin: 0 0 4px; font-family: "Segoe Script", "Bradley Hand", "Comic Sans MS", cursive;
    font-size: 24px; color: #27436b; font-weight: normal;
  }
  .caderno dl { margin: 0; font-size: 15.5px; line-height: 28px; }
  .caderno dt { float: left; clear: left; color: #6b543a; font-style: italic; margin-right: 8px; }
  .caderno dd { margin: 0; font-weight: bold; color: #2e2a22; }
  .caderno ul { margin: 6px 0 0; padding-left: 18px; font-size: 14.5px; line-height: 1.45; }
  .caderno li.alto, .caderno li.critico { color: #a63d2a; }
  .caderno li.atencao { color: #96660f; }
  .caderno li.ok { color: #3c6b4a; }
  .carimbo {
    position: absolute; right: 16px; top: 14px; transform: rotate(9deg);
    border: 2.5px solid rgba(166,61,42,.8); border-radius: 50%;
    width: 74px; height: 74px; display: flex; flex-direction: column;
    align-items: center; justify-content: center; color: rgba(166,61,42,.92);
    font-size: 11px; letter-spacing: .12em; text-align: center; line-height: 1.1;
  }
  .carimbo b { font-size: 25px; letter-spacing: 0; }
  .tampo {
    height: 54px; margin-top: 20px;
    background:
      repeating-linear-gradient(90deg, rgba(0,0,0,.28) 0 2px, transparent 2px 150px),
      repeating-linear-gradient(0deg, rgba(255,214,150,.05) 0 3px, transparent 3px 9px),
      linear-gradient(180deg, #5d3f22, #402a14 55%, #2b1c0c);
    box-shadow: inset 0 2px 0 rgba(255,214,150,.3), 0 -8px 22px rgba(0,0,0,.5);
  }
  footer { text-align: center; padding: 16px; color: #bfa87e; font-size: 14px; font-style: italic; }
  @media (prefers-reduced-motion: reduce) {
    .bolha, .frasco.agitado .liquido { animation: none; }
    .frasco, .frasco .liquido { transition: none; }
  }
</style>
</head>
<body>
<header class="placa">
  <h1>ARA 487 · BATERIA</h1>
  <p>saúde da bateria, lida no frasco — pilha voltaica de bancada</p>
</header>

<nav class="controles" aria-label="Controles do laboratório">
  <button id="btn-demo" class="ativo" type="button">Frascos de demonstração</button>
  <button id="btn-real" type="button">Leitura real (/sys)</button>
  <button id="btn-agitar" type="button">Agitar o frasco</button>
  <button id="btn-registrar" type="button">Registrar no histórico</button>
  <a class="botao" href="/api/grafico.svg" target="_blank" rel="noopener">Gráfico de desgaste</a>
</nav>
<p id="aviso" role="status"></p>

<main class="bancada">
  <svg class="fios" viewBox="0 0 1000 92" preserveAspectRatio="none" aria-hidden="true">
    <path d="M120 88 C 300 6, 560 6, 720 62" fill="none" stroke="#b96a33" stroke-width="3.5"/>
    <path d="M330 88 C 470 18, 620 14, 748 66" fill="none" stroke="#8d939a" stroke-width="3.5"/>
  </svg>

  <section class="prateleira" id="prateleira" aria-label="Frascos de bateria"></section>

  <section class="instrumentos">
    <svg class="voltimetro" width="272" height="272" viewBox="0 0 272 272" role="img"
         aria-label="Voltímetro analógico de agulha">
      <defs>
        <radialGradient id="latao" cx="38%" cy="32%" r="80%">
          <stop offset="0%" stop-color="#e8c97e"/>
          <stop offset="55%" stop-color="#a67c3d"/>
          <stop offset="100%" stop-color="#5f451c"/>
        </radialGradient>
        <radialGradient id="mostrador" cx="50%" cy="42%" r="75%">
          <stop offset="0%" stop-color="#faf3dd"/>
          <stop offset="100%" stop-color="#e6d5ac"/>
        </radialGradient>
      </defs>
      <circle cx="136" cy="136" r="130" fill="url(#latao)" stroke="#3d2c12" stroke-width="3"/>
      <circle cx="136" cy="136" r="112" fill="url(#mostrador)" stroke="#8a6a35" stroke-width="2"/>
      <g id="marcas"></g>
      <text x="136" y="196" text-anchor="middle" font-family="Georgia,serif" font-size="15"
            letter-spacing="3" fill="#6b543a">VOLTS</text>
      <text id="leitura-v" x="136" y="222" text-anchor="middle"
            font-family="'Segoe Script','Bradley Hand','Comic Sans MS',cursive"
            font-size="21" fill="#27436b">— V</text>
      <g id="agulha">
        <polygon points="136,52 141,140 131,140" fill="#a63d2a"/>
      </g>
      <circle cx="136" cy="136" r="13" fill="url(#latao)" stroke="#3d2c12" stroke-width="2"/>
      <circle cx="136" cy="136" r="4" fill="#3d2c12"/>
    </svg>

    <article class="caderno" aria-label="Caderno de anotações do frasco selecionado">
      <div class="carimbo" id="carimbo"><span>NOTA</span><b id="nota">—</b><span>/ 100</span></div>
      <h2 id="caderno-titulo">caderno do frasco</h2>
      <dl id="leituras"></dl>
      <ul id="diagnosticos"></ul>
    </article>
  </section>
</main>

<div class="tampo" aria-hidden="true"></div>
<footer>
  laboratório local em 127.0.0.1:__PORTA__ — lê /sys/class/power_supply, não manda nada para a nuvem ·
  clique num frasco para ligar o voltímetro nele
</footer>

<script>
"use strict";
var DEMO = __DEMO_JSON__;
var dados = DEMO;
var modo = "demo";
var selecionada = 0;

function pt(valor, casas) {
  if (valor === null || valor === undefined) return "—";
  return Number(valor).toFixed(casas).replace(".", ",");
}
function tempoTexto(b) {
  if (b.tempo_horas === null || b.tempo_horas === undefined) return "—";
  var minutos = Math.round(b.tempo_horas * 60);
  var rotulo = b.tempo_tipo === "restante" ? "restante" : "até encher";
  var texto;
  if (minutos < 60) texto = minutos + " min";
  else texto = Math.floor(minutos / 60) + "h" + String(minutos % 60).padStart(2, "0");
  return texto + " (" + rotulo + ")";
}
function desenharMarcas() {
  var g = document.getElementById("marcas");
  var html = "";
  for (var v = 0; v <= 15; v += 0.5) {
    var angulo = (-120 + (v / 15) * 240) * Math.PI / 180;
    var maior = Number.isInteger(v) && v % 3 === 0;
    var r1 = maior ? 86 : 94, r2 = 104;
    var x1 = 136 + r1 * Math.sin(angulo), y1 = 136 - r1 * Math.cos(angulo);
    var x2 = 136 + r2 * Math.sin(angulo), y2 = 136 - r2 * Math.cos(angulo);
    html += '<line x1="' + x1.toFixed(1) + '" y1="' + y1.toFixed(1) + '" x2="' + x2.toFixed(1) +
      '" y2="' + y2.toFixed(1) + '" stroke="#3d2c1e" stroke-width="' + (maior ? 2.6 : 1.2) + '"/>';
    if (maior) {
      var xt = 136 + 70 * Math.sin(angulo), yt = 136 - 70 * Math.cos(angulo);
      html += '<text x="' + xt.toFixed(1) + '" y="' + (yt + 5).toFixed(1) +
        '" text-anchor="middle" font-family="Georgia,serif" font-size="16" fill="#3d2c1e">' + v + "</text>";
    }
  }
  g.innerHTML = html;
}
function bolhas(semente, quantidade) {
  var html = "";
  for (var i = 0; i < quantidade; i++) {
    var esquerda = 18 + ((semente * 37 + i * 53) % 150);
    var tamanho = 5 + ((semente * 11 + i * 7) % 9);
    var duracao = 2.6 + ((semente + i * 3) % 5) * 0.7;
    var atraso = ((semente * 5 + i * 13) % 30) / 10;
    html += '<span class="bolha" style="left:' + esquerda + "px;width:" + tamanho + "px;height:" +
      tamanho + "px;animation-duration:" + duracao.toFixed(1) + "s;animation-delay:-" +
      atraso.toFixed(1) + 's"></span>';
  }
  return html;
}
function renderizar() {
  var prateleira = document.getElementById("prateleira");
  var baterias = dados.baterias || [];
  if (selecionada >= baterias.length) selecionada = 0;
  if (baterias.length === 0) {
    prateleira.innerHTML = '<div class="vazio">nenhum frasco nesta bancada — ' +
      "esta máquina não expõe bateria em /sys/class/power_supply " +
      "(comum em desktop e máquina virtual). Volte aos frascos de demonstração.</div>";
  } else {
    prateleira.innerHTML = baterias.map(function (b, i) {
      var carga = b.carga_pct === null ? 0 : b.carga_pct;
      var classe = "frasco" + (i === selecionada ? " selecionado" : "") +
        (b.estado_bruto === "Charging" ? " carregando" : "");
      return '<button type="button" class="' + classe + '" data-indice="' + i + '" ' +
        'aria-label="Frasco ' + b.nome + ", carga " + pt(b.carga_pct, 1) + "%, " + b.estado + '">' +
        '<span class="rolha"></span><span class="gargalo"></span>' +
        '<span class="vidro">' +
          '<span class="liquido" style="height:' + Math.max(4, carga * 0.92) + '%">' +
            bolhas(i + 3, b.estado_bruto === "Charging" ? 14 : 8) +
          "</span>" +
          '<span class="placa-metal placa-cobre" title="placa de cobre"></span>' +
          '<span class="placa-metal placa-zinco" title="placa de zinco"></span>' +
          '<span class="rotulo"><span class="nome">' + b.nome + '</span><br>' +
            '<span class="carga">' + pt(b.carga_pct, 1) + '%</span><br>' +
            '<span class="detalhe">' + b.estado.toLowerCase() + "</span></span>" +
        "</span></button>";
    }).join("");
    Array.prototype.forEach.call(prateleira.querySelectorAll(".frasco"), function (el) {
      el.addEventListener("click", function () {
        selecionada = Number(el.getAttribute("data-indice"));
        renderizar();
      });
    });
  }
  var b = baterias[selecionada];
  var agulha = document.getElementById("agulha");
  var leitura = document.getElementById("leitura-v");
  if (b && b.tensao_v !== null) {
    var graus = -120 + Math.min(15, Math.max(0, b.tensao_v)) / 15 * 240;
    agulha.setAttribute("transform", "rotate(" + graus.toFixed(1) + " 136 136)");
    leitura.textContent = pt(b.tensao_v, 3) + " V";
  } else {
    agulha.setAttribute("transform", "rotate(-120 136 136)");
    leitura.textContent = "— V";
  }
  document.getElementById("nota").textContent = b && b.nota !== null ? b.nota : "—";
  document.getElementById("caderno-titulo").textContent =
    b ? "frasco " + b.nome + " — " + b.estado.toLowerCase() : "caderno do frasco";
  var linhas = "";
  if (b) {
    var itens = [
      ["carga", pt(b.carga_pct, 1) + "%" + (b.carga_mah.cheia ?
        " (" + b.carga_mah.agora + " de " + b.carga_mah.cheia + " mAh)" : "")],
      ["saúde", pt(b.saude_pct, 1) + "% · desgaste " + pt(b.desgaste_pct, 1) + "%"],
      ["ciclos", b.ciclos === null ? "—" : b.ciclos],
      ["tensão", pt(b.tensao_v, 3) + " V · " + pt(b.corrente_a, 3) + " A"],
      ["potência", pt(b.potencia_w, 2) + " W"],
      ["tempo", tempoTexto(b)],
      ["temperatura", pt(b.temperatura_c, 1) + " °C"]
    ];
    linhas = itens.map(function (par) {
      return "<dt>" + par[0] + "</dt><dd>" + par[1] + "</dd>";
    }).join("");
  }
  document.getElementById("leituras").innerHTML = linhas;
  document.getElementById("diagnosticos").innerHTML = b
    ? b.diagnosticos.map(function (d) {
        return '<li class="' + d.nivel + '">' + d.texto + "</li>";
      }).join("")
    : "";
}
function avisar(texto) { document.getElementById("aviso").textContent = texto; }
function marcarBotoes() {
  document.getElementById("btn-demo").classList.toggle("ativo", modo === "demo");
  document.getElementById("btn-real").classList.toggle("ativo", modo === "real");
}
document.getElementById("btn-demo").addEventListener("click", function () {
  modo = "demo"; dados = DEMO; selecionada = 0; marcarBotoes(); renderizar();
  avisar("frascos de demonstração: dados de exemplo embutidos, sem ler /sys.");
});
document.getElementById("btn-real").addEventListener("click", function () {
  avisar("lendo /sys/class/power_supply nesta máquina…");
  fetch("/api/baterias").then(function (r) { return r.json(); }).then(function (json) {
    modo = "real"; dados = json; selecionada = 0; marcarBotoes(); renderizar();
    avisar(json.total > 0
      ? "leitura real: " + json.total + " bateria(s) em " + json.fonte + "."
      : "leitura real: nenhuma bateria em " + json.fonte + ".");
  }).catch(function () { avisar("não consegui falar com a API local."); });
});
document.getElementById("btn-agitar").addEventListener("click", function () {
  var frascos = document.querySelectorAll(".frasco");
  var alvo = frascos[selecionada];
  if (!alvo) { avisar("não há frasco para agitar nesta bancada."); return; }
  alvo.classList.remove("agitado");
  void alvo.offsetWidth;
  alvo.classList.add("agitado");
  avisar("frasco agitado — as bolhas sobem, a leitura continua a mesma.");
});
document.getElementById("btn-registrar").addEventListener("click", function () {
  if (modo !== "real") {
    avisar("o histórico guarda leitura real: clique em “Leitura real (/sys)” antes de registrar.");
    return;
  }
  fetch("/api/registrar", { method: "POST" }).then(function (r) {
    return r.json().then(function (json) { return { ok: r.ok, json: json }; });
  }).then(function (res) {
    avisar(res.ok
      ? "retrato gravado no histórico local (" + res.json.registrados + " bateria(s)): " + res.json.arquivo
      : "não registrou: " + (res.json.erro || "erro desconhecido"));
  }).catch(function () { avisar("não consegui falar com a API local."); });
});
desenharMarcas();
renderizar();
avisar("frascos de demonstração: dados de exemplo embutidos, sem ler /sys.");
</script>
</body>
</html>
"##;
