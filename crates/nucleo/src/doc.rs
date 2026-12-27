//! Documentos como lista de dibujos: el mismo documento se ve en pantalla, sale a PDF y va a la impresora.
use crate::{R, util};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum Letra { Normal, Negrita, Fija, FijaNegrita }
/// Medidas en puntos (1/72 de pulgada), desde la esquina superior izquierda. En los textos, `y` es la línea base.
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub enum Op {
    Texto { x: f32, y: f32, tam: f32, letra: Letra, s: String, color: [u8; 3] },
    Linea { x1: f32, y1: f32, x2: f32, y2: f32, ancho: f32, color: [u8; 3] },
    Caja { x: f32, y: f32, w: f32, h: f32, color: [u8; 3] },
    Logo { x: f32, y: f32, w: f32, h: f32 },
}
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug, Default)]
pub struct Doc { pub ancho: f32, pub alto: f32, pub paginas: Vec<Vec<Op>>, /** PNG o JPG. */ pub logo: Vec<u8> }

const HELV: [u16; 95] = [278,278,355,556,556,889,667,191,333,333,389,584,278,333,278,278,556,556,556,556,556,556,556,556,556,556,278,278,584,584,584,556,1015,667,667,722,722,667,611,778,722,278,500,667,556,833,722,778,667,778,722,667,611,722,667,944,667,667,611,278,278,278,469,556,333,556,556,500,556,556,278,556,556,222,222,500,222,833,556,556,556,556,333,500,278,556,500,722,500,500,500,334,260,334,584];
const HELVB: [u16; 95] = [278,333,474,556,556,889,722,238,333,333,389,584,278,333,278,278,556,556,556,556,556,556,556,556,556,556,333,333,584,584,584,611,975,722,722,722,722,667,611,778,722,278,556,722,611,833,722,778,667,778,722,667,611,722,667,944,667,667,611,333,278,333,584,556,333,556,611,556,611,556,333,611,611,278,278,556,278,889,611,611,611,611,389,556,333,611,556,778,556,556,500,389,280,389,584];
pub fn ancho(s: &str, tam: f32, l: Letra) -> f32 {
    let t = match l { Letra::Normal => &HELV, Letra::Negrita => &HELVB, _ => return s.chars().count() as f32 * 0.6 * tam };
    s.chars().map(|c| match c { '¿' => 611, '¡' => 333, '°' | 'º' | 'ª' => 400, '«' | '»' => 556, '·' => 278, '…' => 1000, c => { let u = util::sin_acento(c) as u32; if (32..127).contains(&u) { t[u as usize - 32] } else { 556 } } } as f32).sum::<f32>() * tam / 1000.
}
/// Corta el texto para que entre en el ancho.
pub fn recortar(s: &str, tam: f32, l: Letra, w: f32) -> String {
    if ancho(s, tam, l) <= w { return s.into() }
    let mut o = String::new();
    for c in s.chars() { o.push(c); if ancho(&o, tam, l) + ancho("…", tam, l) > w { o.pop(); break } }
    o.trim_end().to_string() + "…"
}
/// Parte en renglones por palabras.
pub fn renglones(s: &str, mut entra: impl FnMut(&str) -> bool) -> Vec<String> {
    let mut v = vec![];
    for p in s.lines() {
        let mut a = String::new();
        for w in p.split_whitespace() {
            let t = if a.is_empty() { w.to_string() } else { format!("{a} {w}") };
            if entra(&t) { a = t; continue }
            if !a.is_empty() { v.push(std::mem::take(&mut a)) }
            for c in w.chars() { a.push(c); if !entra(&a) && a.chars().count() > 1 { a.pop(); v.push(std::mem::replace(&mut a, c.to_string())) } }
        }
        v.push(a);
    }
    v
}
pub const NEGRO: [u8; 3] = [0; 3];
pub const GRIS: [u8; 3] = [110; 3];
impl Doc {
    pub fn nuevo(ancho: f32, alto: f32, logo: Vec<u8>) -> Self { Self { ancho, alto, paginas: vec![vec![]], logo } }
    pub fn op(&mut self, o: Op) { self.paginas.last_mut().unwrap().push(o) }
    pub fn texto(&mut self, x: f32, y: f32, tam: f32, letra: Letra, s: &str) { self.op(Op::Texto { x, y, tam, letra, s: s.into(), color: NEGRO }) }
    pub fn derecha(&mut self, x: f32, y: f32, tam: f32, letra: Letra, s: &str) { self.texto(x - ancho(s, tam, letra), y, tam, letra, s) }
    pub fn centro(&mut self, x: f32, y: f32, tam: f32, letra: Letra, s: &str) { self.texto(x - ancho(s, tam, letra) / 2., y, tam, letra, s) }
    pub fn linea(&mut self, x1: f32, y: f32, x2: f32, ancho: f32) { self.op(Op::Linea { x1, y1: y, x2, y2: y, ancho, color: [150; 3] }) }
    pub fn qr(&mut self, x: f32, y: f32, lado: f32, s: &str) -> R<()> {
        let q = qrcode::QrCode::with_error_correction_level(s, qrcode::EcLevel::M)?;
        let n = q.width();
        let m = lado / n as f32;
        let c = q.to_colors();
        for f in 0..n {
            let mut i = 0;
            while i < n {
                if c[f * n + i] == qrcode::Color::Dark {
                    let j = (i..n).find(|j| c[f * n + j] != qrcode::Color::Dark).unwrap_or(n);
                    self.op(Op::Caja { x: x + i as f32 * m, y: y + f as f32 * m, w: (j - i) as f32 * m, h: m * 1.02, color: NEGRO });
                    i = j;
                } else { i += 1 }
            }
        }
        Ok(())
    }
    pub fn barras(&mut self, x: f32, y: f32, w: f32, h: f32, s: &str) -> R<()> {
        let b = barras(s)?;
        let m = w / b.len() as f32;
        let mut i = 0;
        while i < b.len() { if b[i] { let j = (i..b.len()).find(|j| !b[*j]).unwrap_or(b.len()); self.op(Op::Caja { x: x + i as f32 * m, y, w: (j - i) as f32 * m, h, color: NEGRO }); i = j } else { i += 1 } }
        Ok(())
    }
    /// Alto que corresponde al logo para que entre en la caja sin deformarse: (ancho, alto).
    pub fn medida_logo(&self, w: f32, h: f32) -> Option<(f32, f32)> {
        let i = image::load_from_memory(&self.logo).ok()?;
        let k = (w / i.width() as f32).min(h / i.height() as f32);
        Some((i.width() as f32 * k, i.height() as f32 * k))
    }
    pub fn pdf(&self, titulo: &str) -> Vec<u8> {
        use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref, Str, TextStr};
        let mut p = Pdf::new();
        let n = self.paginas.len() as i32;
        let (cat, arbol, info, res, img) = (Ref::new(1), Ref::new(2), Ref::new(3), Ref::new(4), Ref::new(5));
        let letras = [("F0", "Helvetica"), ("F1", "Helvetica-Bold"), ("F2", "Courier"), ("F3", "Courier-Bold")];
        p.catalog(cat).pages(arbol);
        p.document_info(info).title(TextStr(titulo)).producer(TextStr("Ventas"));
        p.pages(arbol).kids((0..n).map(|i| Ref::new(20 + i * 2))).count(n);
        for (i, (_, f)) in letras.iter().enumerate() { p.type1_font(Ref::new(10 + i as i32)).base_font(Name(f.as_bytes())).encoding_predefined(Name(b"WinAnsiEncoding")); }
        let logo = image::load_from_memory(&self.logo).ok();
        {
            let mut r = p.indirect(res).start::<pdf_writer::writers::Resources>();
            let mut f = r.fonts();
            for (i, (n, _)) in letras.iter().enumerate() { f.pair(Name(n.as_bytes()), Ref::new(10 + i as i32)); }
            f.finish();
            if logo.is_some() { r.x_objects().pair(Name(b"L"), img); }
        }
        if let Some(l) = logo {
            let l = l.thumbnail(1000.min(l.width()), 1000.min(l.height()));
            // El PDF va sobre papel blanco: la transparencia se aplana.
            let (w, h) = (l.width(), l.height());
            let b: Vec<u8> = l.to_rgba8().pixels().flat_map(|p| { let a = p[3] as u32; [0, 1, 2].map(|i| ((p[i] as u32 * a + 255 * (255 - a)) / 255) as u8) }).collect();
            let z = miniz_oxide::deflate::compress_to_vec_zlib(&b, 6);
            let mut x = p.image_xobject(img, &z);
            x.width(w as i32).height(h as i32).bits_per_component(8);
            x.filter(Filter::FlateDecode);
            x.color_space().device_rgb();
        }
        let h = self.alto;
        let k = |c: &[u8; 3]| c.map(|x| x as f32 / 255.);
        for (i, pg) in self.paginas.iter().enumerate() {
            let (id, cid) = (Ref::new(20 + i as i32 * 2), Ref::new(21 + i as i32 * 2));
            let mut g = p.page(id);
            g.media_box(Rect::new(0., 0., self.ancho, h)).parent(arbol).contents(cid);
            g.pair(Name(b"Resources"), res);
            g.finish();
            let mut c = Content::new();
            for o in pg {
                match o {
                    Op::Texto { x, y, tam, letra, s, color } => {
                        let [r, v, a] = k(color);
                        c.set_fill_rgb(r, v, a).begin_text().set_font(Name(letras[*letra as usize].0.as_bytes()), *tam).next_line(*x, h - y).show(Str(&crate::formatos::windows1252(s))).end_text();
                    }
                    Op::Linea { x1, y1, x2, y2, ancho, color } => { let [r, v, a] = k(color); c.set_stroke_rgb(r, v, a).set_line_width(*ancho).move_to(*x1, h - y1).line_to(*x2, h - y2).stroke(); }
                    Op::Caja { x, y, w, h: a, color } => { let [r, v, b] = k(color); c.set_fill_rgb(r, v, b).rect(*x, h - y - a, *w, *a).fill_nonzero(); }
                    Op::Logo { x, y, w, h: a } => { c.save_state().transform([*w, 0., 0., *a, *x, h - y - a]).x_object(Name(b"L")).restore_state(); }
                }
            }
            let z = miniz_oxide::deflate::compress_to_vec_zlib(&c.finish(), 6);
            p.stream(cid, &z).filter(Filter::FlateDecode);
        }
        p.finish()
    }
}

/// Módulos de un código de barras: EAN-13 si son 13 números con verificador correcto (o 12, y se agrega); si no, Code 128.
pub fn barras(s: &str) -> R<Vec<bool>> {
    let dig = s.bytes().all(|b| b.is_ascii_digit());
    let mut o = String::new();
    if dig && s.len() == 13 && util::ean_control(&s[..12]).to_string() == s[12..] {
        const L: [&str; 10] = ["0001101", "0011001", "0010011", "0111101", "0100011", "0110001", "0101111", "0111011", "0110111", "0001011"];
        const P: [&str; 10] = ["LLLLLL", "LLGLGG", "LLGGLG", "LLGGGL", "LGLLGG", "LGGLLG", "LGGGLL", "LGLGLG", "LGLGGL", "LGGLGL"];
        let d: Vec<usize> = s.bytes().map(|b| (b - b'0') as usize).collect();
        let inv = |x: &str| x.chars().map(|c| if c == '1' { '0' } else { '1' }).collect::<String>();
        o += "101";
        for (i, p) in P[d[0]].chars().enumerate() { let l = L[d[i + 1]]; o += &if p == 'L' { l.to_string() } else { inv(l).chars().rev().collect() } }
        o += "01010";
        for x in &d[7..] { o += &inv(L[*x]) }
        o += "101";
    } else {
        if s.is_empty() || s.len() > 48 || !s.bytes().all(|b| (32..127).contains(&b)) { return Err(format!("«{s}» no se puede imprimir como código de barras").into()) }
        // Con pares de números va el juego C, que ocupa la mitad.
        let v: Vec<usize> = if dig && s.len() % 2 == 0 { std::iter::once(105).chain((0..s.len()).step_by(2).map(|i| s[i..i + 2].parse().unwrap())).collect() } else { std::iter::once(104).chain(s.bytes().map(|b| b as usize - 32)).collect() };
        let k = v.iter().enumerate().map(|(i, x)| x * i.max(1)).sum::<usize>() % 103;
        for x in v.into_iter().chain([k, 106]) { for (i, a) in C128[x].bytes().enumerate() { for _ in 0..a - b'0' { o.push(if i % 2 == 0 { '1' } else { '0' }) } } }
    }
    Ok(o.bytes().map(|b| b == b'1').collect())
}
const C128: [&str; 107] = ["212222","222122","222221","121223","121322","131222","122213","122312","132212","221213","221312","231212","112232","122132","122231","113222","123122","123221","223211","221132","221231","213212","223112","312131","311222","321122","321221","312212","322112","322211","212123","212321","232121","111323","131123","131321","112313","132113","132311","211313","231113","231311","112133","112331","132131","113123","113321","133121","313121","211331","231131","213113","213311","213131","311123","311321","331121","312113","312311","332111","314111","221411","431111","111224","111422","121124","121421","141122","141221","112214","112412","122114","122411","142112","142211","241211","221114","413111","241112","134111","111242","121142","121241","114212","124112","124211","411212","421112","421211","212141","214121","412121","111143","111341","131141","114113","114311","411113","411311","113141","114131","311141","411131","211412","211214","211232","2331112"];
#[cfg(test)]
mod t {
    use super::*;
    #[test] fn codigos_de_barras() {
        assert!(C128[..106].iter().all(|s| s.bytes().map(|b| b - b'0').sum::<u8>() == 11));
        assert_eq!(C128.iter().collect::<std::collections::HashSet<_>>().len(), 107);
        assert_eq!(barras("7791234567898").unwrap().len(), 95);
        assert_eq!(barras("ABC").unwrap().len(), 11 * 5 + 13);
        assert!(barras("ñ").is_err());
    }
    #[test] fn renglones_largos() {
        assert_eq!(renglones("uno dos tres", |s| s.len() <= 7), ["uno dos", "tres"]);
        assert_eq!(renglones("abcdefgh", |s| s.len() <= 3), ["abc", "def", "gh"]);
    }
}
