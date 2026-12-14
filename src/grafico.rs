//! Gráfico SVG desenhado à mão pelo próprio código: saúde (%) ao longo
//! dos ciclos, em papel de caderno de laboratório, com o limiar de troca
//! de 80% tracejado. Saída determinística — conferida byte a byte em
//! teste e no CI contra `assets/grafico.svg`.

use crate::historico::Registro;
use crate::nucleo::fmt_pt;

fn esc_svg(texto: &str) -> String {
    texto
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Gera o SVG (820×460) da saúde ao longo dos ciclos.
/// Registros sem saúde ou sem ciclos são ignorados no traço.
pub fn grafico_svg(registros: &[Registro], titulo: &str, subtitulo: &str) -> String {
    let largura = 820.0;
    let altura = 460.0;
    // Área do gráfico
    let (x0, x1) = (92.0, 768.0);
    let (y0, y1) = (96.0, 386.0); // y0 = topo (100%), y1 = base (60%)
    let (saude_min, saude_max) = (60.0_f64, 100.0_f64);

    let pontos: Vec<(i64, f64)> = registros
        .iter()
        .filter_map(|r| match (r.ciclos, r.saude_pct) {
            (Some(c), Some(s)) => Some((c, s)),
            _ => None,
        })
        .collect();
    let ciclos_max = pontos.iter().map(|p| p.0).max().unwrap_or(100).max(10) as f64;
    // Eixo x arredondado para a centena seguinte, para a grade ficar limpa.
    let eixo_x_max = ((ciclos_max / 100.0).ceil() * 100.0).max(100.0);

    let px = |ciclos: f64| x0 + (ciclos / eixo_x_max) * (x1 - x0);
    let py = |saude: f64| {
        y1 - ((saude.clamp(saude_min, saude_max) - saude_min) / (saude_max - saude_min))
            * (y1 - y0)
    };

    let mut s = String::new();
    s.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"820\" height=\"460\" viewBox=\"0 0 820 460\" role=\"img\" aria-label=\"{}\">\n",
        esc_svg(titulo)
    ));
    // Papel pautado de caderno
    s.push_str("<rect x=\"0\" y=\"0\" width=\"820\" height=\"460\" fill=\"#f3ead2\"/>\n");
    let mut pauta = 36.0;
    while pauta < altura {
        s.push_str(&format!(
            "<line x1=\"0\" y1=\"{:.0}\" x2=\"820\" y2=\"{:.0}\" stroke=\"#d9c9a3\" stroke-width=\"1\"/>\n",
            pauta, pauta
        ));
        pauta += 28.0;
    }
    s.push_str("<line x1=\"64\" y1=\"0\" x2=\"64\" y2=\"460\" stroke=\"#c98a7d\" stroke-width=\"2\"/>\n");
    // Título manuscrito
    s.push_str(&format!(
        "<text x=\"92\" y=\"48\" font-family=\"'Segoe Script','Bradley Hand','Comic Sans MS',cursive\" font-size=\"27\" fill=\"#3d2c1e\">{}</text>\n",
        esc_svg(titulo)
    ));
    s.push_str(&format!(
        "<text x=\"92\" y=\"74\" font-family=\"Georgia,'Times New Roman',serif\" font-size=\"14\" font-style=\"italic\" fill=\"#6b543a\">{}</text>\n",
        esc_svg(subtitulo)
    ));

    // Grade horizontal a cada 10% de saúde
    let mut saude = 60.0;
    while saude <= 100.0 {
        let y = py(saude);
        s.push_str(&format!(
            "<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"#cbb98f\" stroke-width=\"1\"/>\n",
            x0, y, x1, y
        ));
        s.push_str(&format!(
            "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"end\" font-family=\"Georgia,serif\" font-size=\"12\" fill=\"#6b543a\">{}%</text>\n",
            x0 - 8.0,
            y + 4.0,
            saude as i64
        ));
        saude += 10.0;
    }
    // Grade vertical a cada 100 ciclos
    let mut ciclo = 0.0;
    while ciclo <= eixo_x_max {
        let x = px(ciclo);
        s.push_str(&format!(
            "<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"#e0d0a8\" stroke-width=\"1\"/>\n",
            x, y0, x, y1
        ));
        s.push_str(&format!(
            "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-family=\"Georgia,serif\" font-size=\"12\" fill=\"#6b543a\">{}</text>\n",
            x,
            y1 + 20.0,
            ciclo as i64
        ));
        ciclo += 100.0;
    }
    // Eixos
    s.push_str(&format!(
        "<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"#3d2c1e\" stroke-width=\"2\"/>\n",
        x0, y0, x0, y1
    ));
    s.push_str(&format!(
        "<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"#3d2c1e\" stroke-width=\"2\"/>\n",
        x0, y1, x1, y1
    ));
    s.push_str(&format!(
        "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-family=\"Georgia,serif\" font-size=\"13\" fill=\"#3d2c1e\">ciclos acumulados</text>\n",
        (x0 + x1) / 2.0,
        y1 + 44.0
    ));
    s.push_str(&format!(
        "<text x=\"30\" y=\"{:.1}\" text-anchor=\"middle\" font-family=\"Georgia,serif\" font-size=\"13\" fill=\"#3d2c1e\" transform=\"rotate(-90 30 {:.1})\">saúde da bateria</text>\n",
        (y0 + y1) / 2.0,
        (y0 + y1) / 2.0
    ));

    // Limiar de troca de 80%
    let y80 = py(80.0);
    s.push_str(&format!(
        "<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"#a63d2a\" stroke-width=\"2\" stroke-dasharray=\"7 5\"/>\n",
        x0, y80, x1, y80
    ));
    s.push_str(&format!(
        "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"end\" font-family=\"Georgia,serif\" font-size=\"12\" font-style=\"italic\" fill=\"#a63d2a\">limiar de troca: 80%</text>\n",
        x1 - 4.0,
        y80 - 7.0
    ));

    if pontos.is_empty() {
        s.push_str(
            "<text x=\"430\" y=\"245\" text-anchor=\"middle\" font-family=\"Georgia,serif\" font-size=\"16\" font-style=\"italic\" fill=\"#6b543a\">sem registros com saúde e ciclos para traçar</text>\n",
        );
    } else {
        // Área sob a curva, cor de líquido de frasco
        let mut area = format!("M {:.1} {:.1}", px(pontos[0].0 as f64), y1);
        for (c, saude) in &pontos {
            area.push_str(&format!(" L {:.1} {:.1}", px(*c as f64), py(*saude)));
        }
        area.push_str(&format!(
            " L {:.1} {:.1} Z",
            px(pontos[pontos.len() - 1].0 as f64),
            y1
        ));
        s.push_str(&format!(
            "<path d=\"{}\" fill=\"#7fae8e\" fill-opacity=\"0.35\" stroke=\"none\"/>\n",
            area
        ));
        // Linha da saúde, tinta azul de caneta
        let linha: Vec<String> = pontos
            .iter()
            .map(|(c, saude)| format!("{:.1},{:.1}", px(*c as f64), py(*saude)))
            .collect();
        s.push_str(&format!(
            "<polyline points=\"{}\" fill=\"none\" stroke=\"#27436b\" stroke-width=\"3\" stroke-linejoin=\"round\" stroke-linecap=\"round\"/>\n",
            linha.join(" ")
        ));
        for (c, saude) in &pontos {
            s.push_str(&format!(
                "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"4.5\" fill=\"#f3ead2\" stroke=\"#27436b\" stroke-width=\"2.5\"/>\n",
                px(*c as f64),
                py(*saude)
            ));
        }
        // Anotações do primeiro e do último retrato
        let (c_ini, s_ini) = pontos[0];
        let (c_fim, s_fim) = pontos[pontos.len() - 1];
        s.push_str(&format!(
            "<text x=\"{:.1}\" y=\"{:.1}\" font-family=\"'Segoe Script','Bradley Hand','Comic Sans MS',cursive\" font-size=\"15\" fill=\"#27436b\">{}% · {} ciclos</text>\n",
            px(c_ini as f64) + 8.0,
            py(s_ini) - 10.0,
            fmt_pt(s_ini, 1),
            c_ini
        ));
        s.push_str(&format!(
            "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"end\" font-family=\"'Segoe Script','Bradley Hand','Comic Sans MS',cursive\" font-size=\"15\" fill=\"#27436b\">{}% · {} ciclos</text>\n",
            px(c_fim as f64) - 8.0,
            py(s_fim) - 12.0,
            fmt_pt(s_fim, 1),
            c_fim
        ));
    }

    // Carimbo do laboratório
    s.push_str(&format!(
        "<g transform=\"rotate(-6 {:.0} {:.0})\"><rect x=\"{:.0}\" y=\"{:.0}\" width=\"196\" height=\"34\" rx=\"4\" fill=\"none\" stroke=\"#a63d2a\" stroke-width=\"2\"/><text x=\"{:.0}\" y=\"{:.0}\" text-anchor=\"middle\" font-family=\"Georgia,serif\" font-size=\"13\" letter-spacing=\"2\" fill=\"#a63d2a\">ARA 487 · BATERIA</text></g>\n",
        largura - 118.0,
        34.0,
        largura - 216.0,
        17.0,
        largura - 118.0,
        39.0
    ));
    s.push_str("</svg>\n");
    s
}

/// Gráfico da demonstração (histórico embutido do frasco BAT0).
pub fn grafico_demo() -> String {
    grafico_svg(
        &crate::historico::historico_demo(),
        "Desgaste do frasco BAT0",
        "saúde ao longo dos ciclos — 12 retratos mensais de 2026 (demonstração)",
    )
}
