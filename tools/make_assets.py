#!/usr/bin/env python3
"""Gera assets/print.png e assets/demo.gif (820x460) do ARA 487 Bateria.

A cena — bancada de madeira escura, frascos de vidro com placas de cobre
e zinco, voltímetro de agulha e caderno — é desenhada com PIL a partir
da saída real de `ara487 demo --json`: nível do líquido, rótulos,
agulha e anotações vêm dos valores da demo, nada é inventado aqui.
"""

import json
import math
import subprocess
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

RAIZ = Path(__file__).resolve().parent.parent
LARGURA, ALTURA = 820, 460

FONTES = {
    "titulo": ("/usr/share/fonts/truetype/dejavu/DejaVuSerif-Bold.ttf", 30),
    "slogan": ("/usr/share/fonts/truetype/dejavu/DejaVuSerif-Italic.ttf", 17),
    "rotulo": ("/usr/share/fonts/truetype/dejavu/DejaVuSerif-Italic.ttf", 20),
    "rotulo_pequeno": ("/usr/share/fonts/truetype/dejavu/DejaVuSerif-Italic.ttf", 14),
    "caderno": ("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", 14),
    "caderno_titulo": ("/usr/share/fonts/truetype/dejavu/DejaVuSerif-Italic.ttf", 18),
    "pequena": ("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", 12),
    "numero": ("/usr/share/fonts/truetype/dejavu/DejaVuSerif.ttf", 14),
    "carimbo": ("/usr/share/fonts/truetype/dejavu/DejaVuSerif-Bold.ttf", 24),
}


def fonte(nome):
    caminho, tamanho = FONTES[nome]
    return ImageFont.truetype(caminho, tamanho)


def pt(valor, casas=1):
    return f"{valor:.{casas}f}".replace(".", ",")


def tempo_texto(horas):
    minutos = round(horas * 60)
    if minutos < 60:
        return f"{minutos} min"
    return f"{minutos // 60}h{minutos % 60:02d}"


def dados_da_demo():
    binario = RAIZ / "target" / "release" / "ara487"
    if not binario.exists():
        subprocess.run(
            ["cargo", "build", "--release"], cwd=RAIZ, check=True,
            stdout=subprocess.DEVNULL,
        )
    saida = subprocess.run(
        [str(binario), "demo", "--json"], cwd=RAIZ, check=True,
        capture_output=True, text=True,
    )
    return json.loads(saida.stdout)


def fundo(desenho, img):
    # Parede de tábuas escuras com luz quente de lamparina no topo.
    for y in range(ALTURA):
        t = y / ALTURA
        cor = (int(58 - 26 * t), int(45 - 21 * t), int(32 - 16 * t))
        desenho.line([(0, y), (LARGURA, y)], fill=cor)
    for x in range(0, LARGURA, 118):
        desenho.line([(x, 0), (x, 392)], fill=(24, 17, 11), width=2)
    brilho = Image.new("RGBA", (LARGURA, ALTURA), (0, 0, 0, 0))
    bd = ImageDraw.Draw(brilho)
    bd.ellipse([-160, -260, 980, 240], fill=(255, 190, 90, 42))
    img.paste(Image.alpha_composite(img.convert("RGBA"), brilho).convert("RGB"), (0, 0))
    desenho = ImageDraw.Draw(img)
    # Prateleira e tampo da bancada.
    desenho.rectangle([24, 372, 796, 392], fill=(74, 48, 24))
    desenho.rectangle([24, 372, 796, 376], fill=(140, 102, 58))
    for x in range(24, 796, 92):
        desenho.line([(x, 372), (x, 392)], fill=(44, 28, 13), width=2)
    desenho.rectangle([0, 414, LARGURA, ALTURA], fill=(43, 28, 14))
    desenho.rectangle([0, 414, LARGURA, 418], fill=(110, 78, 42))
    for x in range(0, LARGURA, 150):
        desenho.line([(x, 414), (x, ALTURA)], fill=(26, 17, 8), width=2)
    return desenho


def fio(desenho, inicio, fim, altura, cor):
    """Fio curvo (Bézier quadrática) entre dois terminais."""
    controle = ((inicio[0] + fim[0]) / 2, min(inicio[1], fim[1]) - altura)
    pontos = []
    for i in range(41):
        t = i / 40
        x = (1 - t) ** 2 * inicio[0] + 2 * (1 - t) * t * controle[0] + t ** 2 * fim[0]
        y = (1 - t) ** 2 * inicio[1] + 2 * (1 - t) * t * controle[1] + t ** 2 * fim[1]
        pontos.append((x, y))
    desenho.line(pontos, fill=cor, width=3)


def frasco(img, desenho, centro_x, bateria, quadro, total_quadros):
    topo, base, meia = 118, 372, 82
    # Gargalo e rolha.
    desenho.rounded_rectangle(
        [centro_x - 42, topo, centro_x + 42, topo + 52], radius=9,
        fill=(96, 86, 70), outline=(196, 216, 206), width=3,
    )
    for i in range(7):
        x = centro_x - 46 + i * 14
        desenho.rectangle([x, topo - 14, x + 12, topo + 4],
                          fill=(169, 124, 79) if i % 2 == 0 else (143, 101, 57))
    desenho.rounded_rectangle([centro_x - 48, topo - 15, centro_x + 48, topo + 5],
                              radius=6, outline=(90, 62, 34), width=2)
    # Vidro e líquido (nível = carga real da demo).
    caixa = [centro_x - meia, topo + 42, centro_x + meia, base]
    desenho.rounded_rectangle(caixa, radius=24, fill=(52, 54, 46))
    altura_util = base - (topo + 58)
    nivel = base - 4 - int(altura_util * max(0.04, bateria["carga_pct"] / 100))
    onda = int(2.5 * math.sin(quadro / total_quadros * math.tau * 2 + centro_x))
    camada = Image.new("RGBA", (LARGURA, ALTURA), (0, 0, 0, 0))
    cd = ImageDraw.Draw(camada)
    cd.rounded_rectangle([caixa[0] + 3, nivel + onda, caixa[2] - 3, base - 3],
                         radius=20, fill=(84, 140, 104, 235))
    cd.rectangle([caixa[0] + 3, nivel + onda, caixa[2] - 3, nivel + onda + 26],
                 fill=(120, 178, 138, 235))
    cd.ellipse([caixa[0] + 4, nivel + onda - 7, caixa[2] - 4, nivel + onda + 7],
               fill=(220, 245, 222, 150))
    # Bolhas subindo (determinísticas por quadro).
    quantidade = 14 if bateria["estado_bruto"] == "Charging" else 8
    for i in range(quantidade):
        semente = (i * 53 + centro_x) % 130
        progresso = ((quadro * 3 + i * 17) % 90) / 90
        bx = centro_x - 62 + semente
        by = base - 14 - progresso * (base - nivel - 24)
        r = 4 + (i * 7) % 7
        if by > nivel + 8:
            cd.ellipse([bx - r, by - r, bx + r, by + r],
                       outline=(235, 255, 240, 200), width=2)
    img.paste(Image.alpha_composite(img.convert("RGBA"), camada).convert("RGB"), (0, 0))
    desenho = ImageDraw.Draw(img)
    # Placas de cobre e zinco.
    for desloc, cores in ((-46, ((138, 74, 36), (217, 138, 78), (124, 63, 28))),
                          (20, ((109, 114, 120), (185, 190, 196), (92, 97, 103)))):
        x0 = centro_x + desloc
        desenho.rounded_rectangle([x0, topo + 48, x0 + 26, base - 26], radius=5,
                                  fill=cores[1], outline=cores[2], width=2)
        desenho.rectangle([x0 + 3, topo + 52, x0 + 8, base - 30], fill=cores[0])
        desenho.ellipse([x0 + 6, topo + 34, x0 + 20, topo + 48],
                        fill=(214, 178, 106), outline=(61, 44, 18), width=2)
    # Reflexo do vidro e contorno.
    desenho.rounded_rectangle(caixa, radius=24, outline=(205, 226, 216), width=3)
    desenho.line([(centro_x - meia + 14, topo + 70), (centro_x - meia + 14, base - 40)],
                 fill=(235, 245, 240), width=4)
    # Rótulo manuscrito com os valores da demo.
    rotulo = Image.new("RGBA", (142, 76), (0, 0, 0, 0))
    rd = ImageDraw.Draw(rotulo)
    rd.rounded_rectangle([2, 2, 140, 74], radius=4, fill=(246, 236, 210, 255),
                         outline=(179, 155, 102), width=2)
    rd.text((71, 8), bateria["nome"], font=fonte("rotulo"), fill=(61, 44, 30),
            anchor="ma")
    rd.text((71, 34), f"{pt(bateria['carga_pct'])}%", font=fonte("rotulo"),
            fill=(39, 67, 107), anchor="ma")
    rd.text((71, 58), bateria["estado"].lower(), font=fonte("rotulo_pequeno"),
            fill=(107, 84, 58), anchor="ma")
    rotulo = rotulo.rotate(2.5, expand=True, resample=Image.BICUBIC)
    img.paste(rotulo, (centro_x - rotulo.width // 2, base - 104), rotulo)
    return ImageDraw.Draw(img)


def voltimetro(desenho, centro, raio, tensao_v, quadro, total_quadros):
    cx, cy = centro
    desenho.ellipse([cx - raio, cy - raio, cx + raio, cy + raio],
                    fill=(166, 124, 61), outline=(61, 44, 18), width=3)
    desenho.ellipse([cx - raio + 14, cy - raio + 14, cx + raio - 14, cy + raio - 14],
                    fill=(246, 238, 216), outline=(138, 106, 53), width=2)
    for meio in range(31):
        v = meio * 0.5
        angulo = math.radians(-120 + v / 15 * 240)
        maior = v % 3 == 0
        r1 = raio - 34 if maior else raio - 26
        r2 = raio - 18
        desenho.line(
            [(cx + r1 * math.sin(angulo), cy - r1 * math.cos(angulo)),
             (cx + r2 * math.sin(angulo), cy - r2 * math.cos(angulo))],
            fill=(61, 44, 30), width=3 if maior else 1,
        )
        if maior:
            rt = raio - 50
            desenho.text((cx + rt * math.sin(angulo), cy - rt * math.cos(angulo)),
                         f"{int(v)}", font=fonte("numero"), fill=(61, 44, 30),
                         anchor="mm")
    desenho.text((cx, cy + raio - 62), "V O L T S", font=fonte("pequena"),
                 fill=(107, 84, 58), anchor="ma")
    # Agulha: varre do repouso até a tensão da demo e assenta com leve tremor.
    alvo = -120 + min(15, max(0, tensao_v)) / 15 * 240
    progresso = min(1.0, quadro / max(1, total_quadros * 0.55))
    suavizado = 1 - (1 - progresso) ** 3
    tremor = 1.6 * math.sin(quadro * 1.7) * (1 - progresso) if progresso < 1 else 0.4 * math.sin(quadro)
    graus = -120 + (alvo + 120) * suavizado + tremor
    angulo = math.radians(graus)
    ponta = (cx + (raio - 30) * math.sin(angulo), cy - (raio - 30) * math.cos(angulo))
    perpendicular = (math.cos(angulo) * 5, math.sin(angulo) * 5)
    desenho.polygon(
        [ponta,
         (cx + perpendicular[0], cy + perpendicular[1]),
         (cx - perpendicular[0], cy - perpendicular[1])],
        fill=(166, 61, 42),
    )
    desenho.ellipse([cx - 12, cy - 12, cx + 12, cy + 12],
                    fill=(166, 124, 61), outline=(61, 44, 18), width=2)
    desenho.text((cx, cy + raio - 46), f"{pt(tensao_v, 3)} V", font=fonte("rotulo"),
                 fill=(39, 67, 107), anchor="ma")


def caderno(img, bateria, nota_geral):
    folha = Image.new("RGBA", (312, 146), (0, 0, 0, 0))
    fd = ImageDraw.Draw(folha)
    fd.rounded_rectangle([2, 2, 310, 144], radius=6, fill=(247, 239, 218, 255),
                         outline=(179, 155, 102), width=2)
    for y in range(66, 142, 22):
        fd.line([(8, y), (304, y)], fill=(220, 201, 160), width=1)
    fd.line([(34, 4), (34, 142)], fill=(201, 138, 125), width=2)
    fd.text((44, 10), f"frasco {bateria['nome']}",
            font=fonte("caderno_titulo"), fill=(39, 67, 107))
    fd.text((44, 36), bateria["estado"].lower(),
            font=fonte("caderno"), fill=(107, 84, 58))
    linhas = [
        f"saúde {pt(bateria['saude_pct'])}% · desgaste {pt(bateria['desgaste_pct'])}%",
        f"ciclos {bateria['ciclos']} · potência {pt(bateria['potencia_w'], 2)} W",
        f"tempo restante {tempo_texto(bateria['tempo_horas'])} · geral {nota_geral}/100",
    ]
    for i, linha in enumerate(linhas):
        fd.text((44, 72 + i * 22), linha, font=fonte("caderno"), fill=(46, 42, 34))
    fd.ellipse([240, 8, 300, 68], outline=(166, 61, 42), width=3)
    fd.text((270, 16), str(bateria["nota"]), font=fonte("carimbo"),
            fill=(166, 61, 42), anchor="ma")
    fd.text((270, 46), "/100", font=fonte("pequena"), fill=(166, 61, 42), anchor="ma")
    folha = folha.rotate(-1.2, expand=True, resample=Image.BICUBIC)
    img.paste(folha, (478, 300), folha)
    return ImageDraw.Draw(img)


_BASE = None


def cena(dados, quadro, total_quadros):
    global _BASE
    if _BASE is None:
        base = Image.new("RGB", (LARGURA, ALTURA), (44, 33, 23))
        fundo(ImageDraw.Draw(base), base)
        _BASE = base
    img = _BASE.copy()
    desenho = ImageDraw.Draw(img)
    baterias = dados["baterias"]
    # Fios dos frascos ao voltímetro.
    fio(desenho, (150, 104), (566, 128), 34, (185, 106, 51))
    fio(desenho, (362, 104), (586, 112), 40, (141, 147, 154))
    desenho.text((36, 22), "ARA 487 · BATERIA", font=fonte("titulo"),
                 fill=(240, 226, 189))
    desenho.text((38, 62), "saúde da bateria, lida no frasco",
                 font=fonte("slogan"), fill=(217, 198, 154))
    desenho = frasco(img, desenho, 150, baterias[0], quadro, total_quadros)
    desenho = frasco(img, desenho, 362, baterias[1], quadro + 5, total_quadros)
    desenho.rectangle([628, 300, 644, 372], fill=(122, 90, 44), outline=(61, 44, 18), width=2)
    desenho.rectangle([596, 362, 676, 374], fill=(166, 124, 61), outline=(61, 44, 18), width=2)
    voltimetro(desenho, (636, 196), 112, baterias[0]["tensao_v"], quadro, total_quadros)
    desenho = caderno(img, baterias[0], dados["nota_geral"])
    desenho.text((36, 430), "laboratório local · 127.0.0.1:4870 · sem nuvem",
                 font=fonte("pequena"), fill=(191, 168, 126))
    return img


def main():
    dados = dados_da_demo()
    total = 36
    quadros = [cena(dados, i, total) for i in range(total)]
    destino_print = RAIZ / "assets" / "print.png"
    destino_gif = RAIZ / "assets" / "demo.gif"
    quadros[-1].save(destino_print)
    quadros[0].save(
        destino_gif, save_all=True, append_images=quadros[1:],
        duration=90, loop=0, optimize=True,
    )
    bat0, bat1 = dados["baterias"]
    print(f"print: {destino_print} ({destino_print.stat().st_size} bytes)")
    print(f"gif:   {destino_gif} ({destino_gif.stat().st_size} bytes, {total} quadros)")
    print(
        "valores da demo usados na cena: "
        f"{bat0['nome']} {pt(bat0['carga_pct'])}% saúde {pt(bat0['saude_pct'])}% "
        f"{pt(bat0['tensao_v'], 3)} V nota {bat0['nota']} · "
        f"{bat1['nome']} {pt(bat1['carga_pct'])}% nota {bat1['nota']} · "
        f"nota geral {dados['nota_geral']}/100"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
