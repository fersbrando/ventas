//! Cómo se ve cada comprobante: ticket térmico, hoja, cierre de caja, etiquetas e informes.
use crate::{R, arca, caja::Resumen, catalogo::Producto, config::{Config, Hojas, Letras, Termica, iva_cliente}, doc::*, util::{self, cant, pesos, plata}, ventas::{Comprobante, Tipo}};
use serde::{Deserialize, Serialize};

pub fn windows1252(s: &str) -> Vec<u8> { s.chars().map(|c| match c as u32 { u @ (32..=126 | 160..=255) => u as u8, 0x2026 => 0x85, 0x20AC => 0x80, 0x2013 | 0x2014 | 0x2212 => 0x96, 0x2018 | 0x2019 => b'\'', 0x201C | 0x201D => b'"', 9 => b' ', _ => b'?' }).collect() }

#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub enum Lt { Izq(String), Centro(String), Titulo(String), Negrita(String), Par(String, String), Total(String, String), Sep, Qr(String), Barras(String), Logo, Salto }

fn comunes(cfg: &Config, v: &mut Vec<Lt>) {
    let n = &cfg.negocio;
    if cfg.ticket.logo { v.push(Lt::Logo) }
    if !n.nombre.is_empty() { v.push(Lt::Titulo(n.nombre.clone())) }
    for l in cfg.ticket.encabezado.lines() { v.push(Lt::Centro(l.into())) }
}
fn fiscales(cfg: &Config) -> Vec<String> {
    let n = &cfg.negocio;
    [(&n.razon, "Razón social: "), (&n.cuit, "CUIT: "), (&n.iibb, "Ingresos Brutos: "), (&n.inicio, "Inicio de actividades: "), (&n.direccion, "Domicilio: "), (&n.telefono, "Tel.: ")].into_iter().filter(|x| !x.0.is_empty()).map(|(a, b)| format!("{b}{a}")).chain([n.iva.nombre().to_string()]).collect()
}
fn numero(c: &Comprobante) -> String { match (c.pto_vta, c.cbte_nro, &c.cae) { (Some(p), Some(n), Some(_)) => format!("{p:05}-{n:08}"), _ => format!("{:08}", c.numero) } }
fn nombre(c: &Comprobante) -> String { match (&c.cae, c.cbte_tipo) { (Some(_), Some(t)) => arca::nombre_cbte(t).to_uppercase(), _ => match c.tipo { Tipo::Venta => "COMPROBANTE DE VENTA".into(), t => t.nombre().to_uppercase() } } }
/// Los comprobantes A discriminan el IVA en cada renglón.
fn neto(c: &Comprobante, v: i64, iva: i64) -> i64 { if c.cae.is_some() && matches!(c.cbte_tipo, Some(1 | 3)) && iva > 0 { util::divr(v as i128 * 10_000, 10_000 + iva as i128) } else { v } }
fn pie_fiscal(c: &Comprobante, cfg: &Config) -> Vec<(String, String)> {
    let mut v = vec![];
    let Ok(m) = arca::montos(c, cfg.negocio.iva) else { return v };
    match (c.cae.is_some(), c.cbte_tipo) {
        (true, Some(1 | 3)) => { v.push(("Neto gravado".into(), pesos(m.neto))); if m.exento > 0 { v.push(("Exento".into(), pesos(m.exento))) } for (_, t, _, i) in &m.iva { v.push((format!("IVA {} %", plata(*t).trim_end_matches('0').trim_end_matches(',')), pesos(*i))) } }
        (true, Some(6 | 8)) => v.push(("IVA contenido (Ley 27.743)".into(), pesos(m.total_iva()))),
        _ => {}
    }
    v
}
pub fn ticket(c: &Comprobante, cfg: &Config) -> Vec<Lt> {
    let mut v = vec![];
    comunes(cfg, &mut v);
    if c.cae.is_some() { v.extend(fiscales(cfg).into_iter().map(Lt::Izq)) } else { for s in [&cfg.negocio.direccion, &cfg.negocio.telefono] { if !s.is_empty() { v.push(Lt::Centro(s.clone())) } } }
    v.push(Lt::Sep);
    v.push(Lt::Negrita(nombre(c)));
    v.push(Lt::Par(format!("N.º {}", numero(c)), util::fecha_ar(&c.fecha)));
    if c.cae.is_none() && !matches!(c.tipo, Tipo::Compra | Tipo::Pago) { v.push(Lt::Centro("Documento no válido como factura".into())) }
    if let Some(p) = &c.persona { v.push(Lt::Izq(format!("{}: {}", if matches!(c.tipo, Tipo::Compra | Tipo::Pago) { "Proveedor" } else { "Cliente" }, p.nombre))); if !p.doc.is_empty() { v.push(Lt::Izq(format!("{}: {}", if p.doc.len() == 11 { "CUIT" } else { "DNI" }, p.doc))) } if c.cae.is_some() { v.push(Lt::Izq(iva_cliente(p.iva).into())) } }
    else if c.cae.is_some() { v.push(Lt::Izq("A consumidor final".into())) }
    if cfg.ticket.vendedor && !c.usuario.is_empty() { v.push(Lt::Izq(format!("Atendió: {}", c.usuario))) }
    v.push(Lt::Sep);
    for i in &c.items {
        v.push(Lt::Izq(if cfg.ticket.codigos && !i.codigo.is_empty() { format!("{} {}", i.codigo, i.nombre) } else { i.nombre.clone() }));
        if c.tipo == Tipo::Remito { v.push(Lt::Par("  Cantidad".into(), format!("{} {}", cant(i.cantidad), i.unidad))); continue }
        v.push(Lt::Par(format!("  {} {} x {}", cant(i.cantidad), i.unidad, plata(neto(c, i.precio, i.iva))), plata(neto(c, i.total() + i.descuento, i.iva))));
        if i.descuento > 0 { v.push(Lt::Par("  Descuento".into(), plata(-neto(c, i.descuento, i.iva)))) }
    }
    if !c.items.is_empty() { v.push(Lt::Sep) }
    if c.tipo != Tipo::Remito {
        if c.ajuste != 0 { v.push(Lt::Par("Subtotal".into(), pesos(c.bruto))); v.push(Lt::Par(if c.ajuste < 0 { "Descuento" } else { "Recargo" }.into(), pesos(c.ajuste))) }
        for (a, b) in pie_fiscal(c, cfg) { v.push(Lt::Par(a, b)) }
        v.push(Lt::Total("TOTAL".into(), pesos(c.total)));
        for p in &c.pagos { v.push(Lt::Par(p.medio.clone(), pesos(p.monto))) }
    }
    if !c.nota.is_empty() { v.push(Lt::Izq(c.nota.clone())) }
    if let Some(a) = &c.anulado { v.push(Lt::Titulo("*** ANULADO ***".into())); v.push(Lt::Centro(a.clone())) }
    if let (Some(cae), Some(q)) = (&c.cae, arca::qr(c, &cfg.negocio.cuit)) { v.push(Lt::Sep); v.push(Lt::Qr(q)); v.push(Lt::Centro(format!("CAE {cae}"))); v.push(Lt::Centro(format!("Vencimiento CAE {}", util::fecha_ar(c.cae_vence.as_deref().unwrap_or(""))))) }
    if c.tipo == Tipo::Remito { v.extend([Lt::Salto, Lt::Salto, Lt::Izq("Recibí conforme: ....................".into())]) }
    if !cfg.ticket.qr_propio.is_empty() && c.cae.is_none() { v.push(Lt::Qr(cfg.ticket.qr_propio.clone())) }
    for l in cfg.ticket.pie.lines() { v.push(Lt::Centro(l.into())) }
    v
}
pub fn ticket_caja(r: &Resumen, cfg: &Config) -> Vec<Lt> {
    let mut v = vec![];
    comunes(cfg, &mut v);
    v.extend([Lt::Sep, Lt::Negrita(if r.cerrada { "CIERRE DE CAJA (Z)" } else { "CIERRE PARCIAL (X)" }.into()), Lt::Par("Caja n.º".into(), r.sesion.to_string()), Lt::Par("Abierta".into(), util::fecha_ar(&r.abierta)), Lt::Par("Hasta".into(), util::fecha_ar(&r.hasta)), Lt::Par("Abrió".into(), r.usuario.clone()), Lt::Sep,
        Lt::Par("Ventas".into(), r.ventas.to_string()), Lt::Par("Total vendido".into(), pesos(r.ventas_total)), Lt::Par("Devoluciones".into(), pesos(r.devoluciones)), Lt::Par("Anulados".into(), r.anuladas.to_string()), Lt::Sep, Lt::Negrita("Por medio de pago".into())]);
    v.extend(r.medios.iter().map(|(a, b)| Lt::Par(a.clone(), pesos(*b))));
    v.push(Lt::Sep); v.push(Lt::Negrita("Por movimiento".into()));
    v.extend(r.tipos.iter().map(|(a, b)| Lt::Par(a.clone(), pesos(*b))));
    v.extend([Lt::Sep, Lt::Par("Inicial en efectivo".into(), pesos(r.inicial)), Lt::Total("ESPERADO".into(), pesos(r.esperado))]);
    if let Some(c) = r.contado { v.push(Lt::Par("Contado".into(), pesos(c))); let d = c - r.esperado; v.push(Lt::Par(match d { 0 => "Sin diferencia", d if d > 0 => "Sobrante", _ => "Faltante" }.into(), pesos(d))) }
    if !r.nota.is_empty() { v.push(Lt::Izq(r.nota.clone())) }
    v.extend([Lt::Salto, Lt::Salto, Lt::Centro("....................".into()), Lt::Centro("Firma".into())]);
    v
}
pub fn ticket_prueba(cfg: &Config) -> Vec<Lt> {
    let mut v = vec![];
    comunes(cfg, &mut v);
    let n = cfg.termica.columnas;
    v.extend([Lt::Sep, Lt::Negrita("PRUEBA DE IMPRESIÓN".into()), Lt::Izq((0..n).map(|i| char::from(b'0' + (i % 10) as u8)).collect()), Lt::Centro("áéíóú ñÑ üÜ ¿? ¡! °".into()), Lt::Par("Izquierda".into(), "Derecha".into()), Lt::Total("TOTAL".into(), pesos(123456)), Lt::Barras("7791234567898".into()), Lt::Qr("Ventas: prueba de QR".into()), Lt::Centro(format!("{} mm · {n} letras", cfg.termica.ancho_mm))]);
    v
}
fn par(a: &str, b: &str, n: usize) -> Vec<String> {
    let (la, lb) = (a.chars().count(), b.chars().count());
    if la + lb < n { return vec![format!("{a}{}{b}", " ".repeat(n - la - lb))] }
    let mut v = renglones(a, |s| s.chars().count() <= n);
    v.push(format!("{b:>n$}"));
    v
}
/// Ticket como documento, para la vista previa, el PDF y las impresoras que no entienden ESC/POS.
pub fn ticket_doc(l: &[Lt], t: &Termica, logo: &[u8]) -> R<Doc> {
    let w = t.ancho_mm * 72. / 25.4;
    let m = (t.ancho_mm - t.puntos as f32 / 8.).clamp(4., 12.) / 2. * 72. / 25.4;
    let n = t.columnas.max(10);
    let tam = (w - 2. * m) / n as f32 / 0.6;
    let alto = tam * 1.25;
    let mut d = Doc::nuevo(w, 0., logo.into());
    let mut y = m;
    let fila = |d: &mut Doc, y: &mut f32, s: &str, k: f32, neg: bool, cen: bool| { *y += alto * k; let l = if neg { Letra::FijaNegrita } else { Letra::Fija }; if cen { d.centro(w / 2., *y - alto * k * 0.22, tam * k, l, s) } else { d.texto(m, *y - alto * k * 0.22, tam * k, l, s) } };
    for x in l {
        match x {
            Lt::Izq(s) => for r in renglones(s, |s| s.chars().count() <= n) { fila(&mut d, &mut y, &r, 1., false, false) },
            Lt::Centro(s) => for r in renglones(s, |s| s.chars().count() <= n) { fila(&mut d, &mut y, &r, 1., false, true) },
            Lt::Negrita(s) => for r in renglones(s, |s| s.chars().count() <= n) { fila(&mut d, &mut y, &r, 1., true, true) },
            Lt::Titulo(s) => for r in renglones(s, |s| s.chars().count() <= n / 2) { fila(&mut d, &mut y, &r, 2., true, true) },
            Lt::Par(a, b) => for r in par(a, b, n) { fila(&mut d, &mut y, &r, 1., false, false) },
            Lt::Total(a, b) => { let g = if a.chars().count() + b.chars().count() < n * 2 / 3 { 1.5 } else { 1. }; for r in par(a, b, (n as f32 / g) as usize) { fila(&mut d, &mut y, &r, g, true, false) } }
            Lt::Sep => { y += alto * 0.5; d.linea(m, y, w - m, 0.6); y += alto * 0.3 }
            Lt::Salto => y += alto,
            Lt::Qr(s) => { let q = (w - 2. * m).min(100.); d.qr((w - q) / 2., y + 4., q, s)?; y += q + 10. }
            Lt::Barras(s) => { let a = (w - 2. * m) * 0.85; d.barras((w - a) / 2., y + 4., a, 34., s)?; y += 38.; fila(&mut d, &mut y, s, 1., false, true) }
            Lt::Logo => if let Some((a, h)) = d.medida_logo((w - 2. * m) * 0.7, 70.) { d.op(Op::Logo { x: (w - a) / 2., y, w: a, h }); y += h + 4. },
        }
    }
    d.alto = y + m;
    Ok(d)
}
/// Bytes para la impresora térmica.
pub fn escpos(l: &[Lt], t: &Termica, logo: &[u8]) -> R<Vec<u8>> {
    let n = t.columnas.max(10);
    let mut o = vec![0x1b, b'@'];
    if t.letras != Letras::SinAcentos { o.extend([0x1b, b't', t.tabla]) }
    let cod = |s: &str| -> Vec<u8> { s.chars().map(|c| letra_esc(c, t.letras)).collect() };
    let fila = |o: &mut Vec<u8>, s: &str| { o.extend(cod(s)); o.push(b'\n') };
    for x in l {
        let (al, neg, gr) = match x { Lt::Centro(_) | Lt::Qr(_) | Lt::Barras(_) | Lt::Logo => (1, 0, 0), Lt::Titulo(_) => (1, 1, 0x11), Lt::Negrita(_) => (1, 1, 0), Lt::Total(..) => (0, 1, 1), _ => (0, 0, 0) };
        o.extend([0x1b, b'a', al, 0x1b, b'E', neg, 0x1d, b'!', gr]);
        match x {
            Lt::Izq(s) | Lt::Centro(s) | Lt::Negrita(s) => for r in renglones(s, |s| s.chars().count() <= n) { fila(&mut o, &r) },
            Lt::Titulo(s) => for r in renglones(s, |s| s.chars().count() <= n / 2) { fila(&mut o, &r) },
            Lt::Par(a, b) | Lt::Total(a, b) => for r in par(a, b, n) { fila(&mut o, &r) },
            Lt::Sep => fila(&mut o, &"-".repeat(n)),
            Lt::Salto => o.push(b'\n'),
            Lt::Qr(s) if t.qr_imagen => {
                let q = qrcode::QrCode::with_error_correction_level(s, qrcode::EcLevel::M)?;
                let (w, c) = (q.width(), q.to_colors());
                let k = (t.puntos * 6 / 10 / w).clamp(2, 8);
                trama(&mut o, w * k, w * k, |x, y| c[y / k * w + x / k] == qrcode::Color::Dark);
            }
            Lt::Qr(s) => {
                let k = (s.len() + 3) as u16;
                let punto = if s.len() > 150 { 4 } else { 6 };
                o.extend([0x1d, b'(', b'k', 4, 0, 49, 65, 50, 0, 0x1d, b'(', b'k', 3, 0, 49, 67, punto, 0x1d, b'(', b'k', 3, 0, 49, 69, 49, 0x1d, b'(', b'k', k as u8, (k >> 8) as u8, 49, 80, 48]);
                o.extend(s.as_bytes()); o.extend([0x1d, b'(', b'k', 3, 0, 49, 81, 48, b'\n']);
            }
            Lt::Barras(s) => {
                let b = barras(s)?;
                let k = ((t.puntos - 32) / b.len()).clamp(1, 3);
                trama(&mut o, b.len() * k, 70, |x, _| b[x / k]);
                fila(&mut o, s);
            }
            Lt::Logo => if let Ok(i) = image::load_from_memory(logo) {
                let w = (t.puntos as u32 * 7 / 10).min(i.width().max(200));
                let i = i.resize(w, 200, image::imageops::FilterType::Triangle).to_rgba8();
                let (w, h) = (i.width() as usize, i.height() as usize);
                // Grises a puntos por difusión de error.
                let mut g: Vec<f32> = i.pixels().map(|p| { let a = p[3] as f32 / 255.; (p[0] as f32 * 0.3 + p[1] as f32 * 0.59 + p[2] as f32 * 0.11) * a + 255. * (1. - a) }).collect();
                let mut b = vec![false; w * h];
                for y in 0..h { for x in 0..w {
                    let v = g[y * w + x]; b[y * w + x] = v < 128.;
                    let e = v - if v < 128. { 0. } else { 255. };
                    for (dx, dy, k) in [(1i32, 0usize, 7.), (-1, 1, 3.), (0, 1, 5.), (1, 1, 1.)] { let nx = x as i32 + dx; if nx >= 0 && (nx as usize) < w && y + dy < h { g[(y + dy) * w + nx as usize] += e * k / 16. } }
                } }
                trama(&mut o, w, h, |x, y| b[y * w + x]);
            },
        }
    }
    o.extend([0x1d, b'!', 0, 0x1b, b'E', 0, 0x1b, b'd', t.avance]);
    if t.corte { o.extend([0x1d, b'V', 66, 0]) }
    Ok(o)
}
pub const CAJON: [u8; 5] = [0x1b, b'p', 0, 60, 240];
fn trama(o: &mut Vec<u8>, w: usize, h: usize, f: impl Fn(usize, usize) -> bool) {
    let b = w.div_ceil(8);
    o.extend([0x1d, b'v', b'0', 0, b as u8, (b >> 8) as u8, h as u8, (h >> 8) as u8]);
    for y in 0..h { for x in 0..b { o.push((0..8).fold(0, |a, i| a << 1 | (x * 8 + i < w && f(x * 8 + i, y)) as u8)) } }
}
fn letra_esc(c: char, l: Letras) -> u8 {
    if (' '..='~').contains(&c) { return c as u8 }
    let c = match c { '…' | '·' => return b'.', '–' | '—' => return b'-', '«' | '»' | '“' | '”' => return b'"', '‘' | '’' => return b'\'', c => c };
    match l {
        Letras::Windows1252 => windows1252(&c.to_string())[0],
        Letras::Pc850 | Letras::Pc858 => match c {
            'á' => 0xA0, 'é' => 0x82, 'í' => 0xA1, 'ó' => 0xA2, 'ú' => 0xA3, 'ñ' => 0xA4, 'Ñ' => 0xA5, 'ü' => 0x81, 'Ü' => 0x9A, 'Á' => 0xB5, 'É' => 0x90, 'Í' => 0xD6, 'Ó' => 0xE0, 'Ú' => 0xE9,
            '¿' => 0xA8, '¡' => 0xAD, '°' => 0xF8, 'º' => 0xA7, 'ª' => 0xA6, 'ç' => 0x87, 'Ç' => 0x80, '€' if l == Letras::Pc858 => 0xD5, _ => b'?',
        },
        Letras::SinAcentos => match util::sin_acento(c) { c if c.is_ascii() => c as u8, 'º' | '°' => b'o', 'ª' => b'a', '¿' | '¡' => b' ', _ => b'?' },
    }
}

/// Hoja lista para dibujar: ancho y alto en unidades propias; al final se lleva a la medida del papel.
struct Hoja { d: Doc, k: f32, w: f32, h: f32 }
impl Hoja {
    fn nueva(h: &Hojas, logo: &[u8]) -> Self {
        use crate::config::Papel::*;
        let (mut a, mut b) = h.papel.mm();
        if h.apaisado { (a, b) = (b, a) }
        let k = match h.papel { A2 => 1.4, A3 => 1.15, A4 => 1., A5 => 0.85, A6 => 0.72 };
        let (w, h) = (a * 72. / 25.4 / k, b * 72. / 25.4 / k);
        Self { d: Doc::nuevo(w, h, logo.into()), k, w, h }
    }
    fn fin(mut self) -> Doc {
        let k = self.k;
        self.d.ancho *= k; self.d.alto *= k;
        for o in self.d.paginas.iter_mut().flatten() { match o {
            Op::Texto { x, y, tam, .. } => { *x *= k; *y *= k; *tam *= k }
            Op::Linea { x1, y1, x2, y2, ancho, .. } => for v in [x1, y1, x2, y2, ancho] { *v *= k },
            Op::Caja { x, y, w, h, .. } | Op::Logo { x, y, w, h } => for v in [x, y, w, h] { *v *= k },
        } }
        self.d
    }
}
#[derive(Clone, Debug)]
pub struct Columna { pub titulo: String, pub peso: f32, pub derecha: bool }
pub fn col(t: &str, peso: f32, derecha: bool) -> Columna { Columna { titulo: t.into(), peso, derecha } }
#[derive(Clone, Debug, Default)]
pub struct Tabla { pub titulo: String, pub detalle: String, pub columnas: Vec<Columna>, pub filas: Vec<Vec<String>>, pub pie: Vec<(String, String)> }

const M: f32 = 32.;
/// Dibuja filas a partir de `y`, abriendo páginas cuando hace falta. Devuelve dónde quedó.
fn filas(j: &mut Hoja, mut y: f32, cs: &[Columna], fs: &[Vec<String>], fondo: f32, color: [u8; 3]) -> f32 {
    let util = j.w - 2. * M;
    let s: f32 = cs.iter().map(|c| c.peso).sum();
    let enc = |j: &mut Hoja, y: f32| {
        j.d.op(Op::Caja { x: M, y, w: util, h: 18., color });
        let claro = color.iter().map(|x| *x as u32).sum::<u32>() > 420;
        let mut x = M;
        for c in cs { let w = c.peso / s * util; let t = recortar(&c.titulo, 8.5, Letra::Negrita, w - 6.); let px = if c.derecha { x + w - 3. - ancho(&t, 8.5, Letra::Negrita) } else { x + 3. }; j.d.op(Op::Texto { x: px, y: y + 12., tam: 8.5, letra: Letra::Negrita, s: t, color: if claro { NEGRO } else { [255; 3] } }); x += w }
        y + 18.
    };
    y = enc(j, y);
    for f in fs {
        // El primer texto largo se parte en renglones; lo demás se recorta.
        let cel: Vec<Vec<String>> = f.iter().zip(cs).map(|(t, c)| { let w = c.peso / s * util - 6.; let mut v = renglones(t, |t| ancho(t, 8.5, Letra::Normal) <= w); v.truncate(3); v }).collect();
        let n = cel.iter().map(Vec::len).max().unwrap_or(1).max(1);
        let alto = n as f32 * 11. + 5.;
        if y + alto > j.h - fondo { j.d.paginas.push(vec![]); y = enc(j, M) }
        let mut x = M;
        for (t, c) in cel.iter().zip(cs) { let w = c.peso / s * util; for (k, t) in t.iter().enumerate() { let yy = y + 11. + k as f32 * 11.; if c.derecha { j.d.derecha(x + w - 3., yy, 8.5, Letra::Normal, t) } else { j.d.texto(x + 3., yy, 8.5, Letra::Normal, t) } } x += w }
        y += alto; j.d.linea(M, y, j.w - M, 0.4);
    }
    y
}
fn numerar(j: &mut Hoja) {
    let n = j.d.paginas.len();
    for i in 0..n { let s = format!("Página {} de {n}", i + 1); let x = j.w - M - ancho(&s, 7.5, Letra::Normal); let y = j.h - 14.; j.d.paginas[i].push(Op::Texto { x, y, tam: 7.5, letra: Letra::Normal, s, color: GRIS }) }
}
pub fn informe(t: &Tabla, cfg: &Config, logo: &[u8]) -> Doc {
    let mut j = Hoja::nueva(&cfg.hojas, logo);
    j.d.texto(M, M + 14., 15., Letra::Negrita, &t.titulo);
    j.d.derecha(j.w - M, M + 12., 9., Letra::Normal, &cfg.negocio.nombre);
    j.d.derecha(j.w - M, M + 24., 7.5, Letra::Normal, &util::fecha_ar(&util::ahora()));
    j.d.texto(M, M + 28., 8.5, Letra::Normal, &t.detalle);
    let mut y = filas(&mut j, M + 40., &t.columnas, &t.filas, 40., acento(cfg));
    if y + t.pie.len() as f32 * 14. > j.h - 40. { j.d.paginas.push(vec![]); y = M }
    for (a, b) in &t.pie { y += 14.; j.d.derecha(j.w - M - 110., y, 9., Letra::Normal, a); j.d.derecha(j.w - M - 3., y, 9.5, Letra::Negrita, b) }
    numerar(&mut j);
    j.fin()
}
pub fn acento(cfg: &Config) -> [u8; 3] { if cfg.tema == crate::config::Tema::Personalizado { cfg.paleta.acento } else { cfg.acento.unwrap_or(match cfg.rubro { crate::config::Rubro::General => [31, 90, 128], crate::config::Rubro::Ferreteria => [168, 74, 20], crate::config::Rubro::Kiosko => [122, 46, 110], crate::config::Rubro::Roticeria => [165, 42, 42], crate::config::Rubro::Farmacia => [20, 112, 82], crate::config::Rubro::Ropa => [58, 64, 122] }) } }
/// Comprobante en hoja A2 a A6.
pub fn hoja(c: &Comprobante, cfg: &Config, logo: &[u8]) -> R<Doc> {
    let mut j = Hoja::nueva(&cfg.hojas, logo);
    let (w, medio) = (j.w, j.w / 2.);
    let mut x = M;
    if let Some((a, h)) = j.d.medida_logo(w * 0.16, 52.) { j.d.op(Op::Logo { x: M, y: M, w: a, h }); x += a + 10. }
    let tope = medio - 26.;
    let nom = recortar(&cfg.negocio.nombre, 14., Letra::Negrita, tope - x);
    j.d.texto(x, M + 14., 14., Letra::Negrita, &nom);
    let mut y = M + 27.;
    for s in fiscales(cfg) { for r in renglones(&s, |r| ancho(r, 7.8, Letra::Normal) <= tope - x) { j.d.texto(x, y, 7.8, Letra::Normal, &r); y += 10. } }
    // Recuadro con la letra.
    let l = if c.cae.is_some() { arca::letra(c.cbte_tipo.unwrap_or(0)) } else if c.tipo == Tipo::Remito { "R" } else { "X" };
    for (x1, y1, x2, y2) in [(medio - 17., M, medio + 17., M), (medio + 17., M, medio + 17., M + 38.), (medio + 17., M + 38., medio - 17., M + 38.), (medio - 17., M + 38., medio - 17., M)] { j.d.op(Op::Linea { x1, y1, x2, y2, ancho: 0.8, color: NEGRO }) }
    j.d.centro(medio, M + 23., 22., Letra::Negrita, l);
    if c.cae.is_some() { j.d.centro(medio, M + 34., 6.5, Letra::Normal, &format!("Cód. {:02}", c.cbte_tipo.unwrap_or(0))) }
    let xd = medio + 28.;
    let nd = recortar(&nombre(c), 13., Letra::Negrita, w - M - xd);
    j.d.texto(xd, M + 13., 13., Letra::Negrita, &nd);
    j.d.texto(xd, M + 28., 10., Letra::Normal, &format!("N.º {}", numero(c)));
    j.d.texto(xd, M + 41., 9., Letra::Normal, &format!("Fecha: {}", util::fecha_ar(c.arca_fecha.as_deref().unwrap_or(&c.fecha))));
    if c.cae.is_none() { j.d.texto(xd, M + 53., 7.5, Letra::Normal, "Documento no válido como factura") }
    y = y.max(M + 62.) + 2.;
    j.d.linea(M, y, w - M, 0.8);
    let p = c.persona.clone().unwrap_or_else(|| crate::catalogo::Persona { nombre: "Consumidor final".into(), ..Default::default() });
    let rot = if matches!(c.tipo, Tipo::Compra | Tipo::Pago) { "Proveedor" } else { "Cliente" };
    let a = recortar(&format!("{rot}: {}", p.nombre), 9.5, Letra::Negrita, medio - M);
    j.d.texto(M, y + 14., 9.5, Letra::Negrita, &a);
    j.d.texto(M, y + 26., 8.5, Letra::Normal, iva_cliente(p.iva));
    if !p.doc.is_empty() { j.d.texto(medio + 10., y + 14., 8.5, Letra::Normal, &format!("{}: {}", if p.doc.len() == 11 { "CUIT" } else { "DNI" }, p.doc)) }
    if !p.direccion.is_empty() { let s = recortar(&p.direccion, 8.5, Letra::Normal, w - M - medio - 10.); j.d.texto(medio + 10., y + 26., 8.5, Letra::Normal, &s) }
    y += 36.;
    let remito = c.tipo == Tipo::Remito;
    if !c.items.is_empty() {
        let mut cs = vec![col("Código", 1.6, false), col("Descripción", 4., false), col("Cantidad", 1.2, true)];
        if !remito { cs.extend([col("Precio", 1.5, true), col("Importe", 1.6, true)]) }
        let fs: Vec<Vec<String>> = c.items.iter().map(|i| {
            let mut f = vec![i.codigo.clone(), if i.descuento > 0 { format!("{} (desc. {})", i.nombre, pesos(neto(c, i.descuento, i.iva))) } else { i.nombre.clone() }, format!("{} {}", cant(i.cantidad), i.unidad)];
            if !remito { f.extend([plata(neto(c, i.precio, i.iva)), plata(neto(c, i.total(), i.iva))]) }
            f
        }).collect();
        y = filas(&mut j, y, &cs, &fs, 48., acento(cfg));
    }
    let mut tot: Vec<(String, String)> = vec![];
    if !remito { if c.ajuste != 0 { tot.push(("Subtotal".into(), pesos(c.bruto))); tot.push((if c.ajuste < 0 { "Descuento" } else { "Recargo" }.into(), pesos(c.ajuste))) } tot.extend(pie_fiscal(c, cfg)) }
    let alto = (tot.len() as f32 * 13. + 28.).max(if c.cae.is_some() { 96. } else { 40. }) + c.pagos.len() as f32 * 11. + 24.;
    if y + alto > j.h - 30. { j.d.paginas.push(vec![]); y = M }
    let y0 = y + 6.;
    for (a, b) in &tot { y += 13.; j.d.derecha(w - M - 100., y, 9., Letra::Normal, a); j.d.derecha(w - M - 3., y, 9., Letra::Normal, b) }
    if !remito { y += 20.; j.d.derecha(w - M - 110., y, 13., Letra::Negrita, "TOTAL"); j.d.derecha(w - M - 3., y, 13., Letra::Negrita, &pesos(c.total)); for p in &c.pagos { y += 12.; j.d.derecha(w - M - 3., y, 8., Letra::Normal, &format!("{}: {}", p.medio, pesos(p.monto))) } }
    if let (Some(cae), Some(q)) = (&c.cae, arca::qr(c, &cfg.negocio.cuit)) { j.d.qr(M, y0, 84., &q)?; j.d.texto(M + 92., y0 + 14., 9., Letra::Negrita, &format!("CAE N.º {cae}")); j.d.texto(M + 92., y0 + 27., 8.5, Letra::Normal, &format!("Vencimiento: {}", util::fecha_ar(c.cae_vence.as_deref().unwrap_or("")))); y = y.max(y0 + 88.) }
    if !c.nota.is_empty() { for r in renglones(&c.nota, |r| ancho(r, 8.5, Letra::Normal) <= w - 2. * M) { y += 12.; j.d.texto(M, y, 8.5, Letra::Normal, &r) } }
    if let Some(a) = &c.anulado { y += 18.; j.d.op(Op::Texto { x: M, y, tam: 13., letra: Letra::Negrita, s: format!("ANULADO {a}"), color: [190, 30, 30] }) }
    if matches!(c.tipo, Tipo::Remito | Tipo::Recibo | Tipo::Pago) { y += 46.; for (x, s) in [(M, "Firma"), (medio + 10., "Aclaración y documento")] { j.d.linea(x, y, x + medio - M - 20., 0.6); j.d.texto(x, y + 10., 8., Letra::Normal, s) } y += 12. }
    for l in cfg.ticket.pie.lines() { y += 14.; j.d.centro(medio, y, 8.5, Letra::Normal, l) }
    numerar(&mut j);
    Ok(j.fin())
}
/// Hoja de etiquetas con código de barras o QR.
pub fn etiquetas(ps: &[(Producto, usize)], cfg: &Config, columnas: usize, filas: usize, qr: bool) -> R<Doc> {
    let (mut a, mut b) = cfg.hojas.papel.mm();
    if cfg.hojas.apaisado { (a, b) = (b, a) }
    let mut d = Doc::nuevo(a * 72. / 25.4, b * 72. / 25.4, vec![]);
    let (nc, nf) = (columnas.clamp(1, 12), filas.clamp(1, 40));
    let m = 18.;
    let (w, h) = ((d.ancho - 2. * m) / nc as f32, (d.alto - 2. * m) / nf as f32);
    let mut i = 0;
    for p in ps.iter().flat_map(|(p, n)| std::iter::repeat_n(p, *n)) {
        if p.codigo.is_empty() { return Err(format!("«{}» no tiene código", p.nombre).into()) }
        if i > 0 && i % (nc * nf) == 0 { d.paginas.push(vec![]) }
        let k = i % (nc * nf);
        let (x, y) = (m + (k % nc) as f32 * w + 4., m + (k / nc) as f32 * h + 3.);
        let (aw, ah) = (w - 8., h - 6.);
        let t = (ah * 0.13).clamp(4., 11.);
        if qr {
            let l = ah.min(aw * 0.45); d.qr(x, y, l, &p.codigo)?;
            let tx = x + l + 4.;
            for (n, r) in renglones(&p.titulo(), |s| ancho(s, t, Letra::Normal) <= aw - l - 4.).iter().take(3).enumerate() { d.texto(tx, y + t * (n as f32 * 1.15 + 1.), t, Letra::Normal, r) }
            let s = recortar(&pesos(p.precio), t * 1.5, Letra::Negrita, aw - l - 4.); d.texto(tx, y + ah - 2., t * 1.5, Letra::Negrita, &s);
        } else {
            let s = recortar(&p.titulo(), t, Letra::Normal, aw); d.centro(x + aw / 2., y + t, t, Letra::Normal, &s);
            d.centro(x + aw / 2., y + t * 2.6, t * 1.5, Letra::Negrita, &pesos(p.precio));
            let bh = ah - t * 4.2; d.barras(x + aw * 0.05, y + t * 3., aw * 0.9, bh.max(6.), &p.codigo)?;
            d.centro(x + aw / 2., y + ah, t * 0.85, Letra::Normal, &p.codigo);
        }
        i += 1;
    }
    if i == 0 { return Err("Elegí al menos una etiqueta".into()) }
    Ok(d)
}
pub fn etiqueta_termica(p: &Producto, qr: bool) -> R<Vec<Lt>> {
    if p.codigo.is_empty() { return Err(format!("«{}» no tiene código", p.nombre).into()) }
    Ok(vec![Lt::Negrita(p.titulo()), Lt::Titulo(pesos(p.precio)), if qr { Lt::Qr(p.codigo.clone()) } else { Lt::Barras(p.codigo.clone()) }])
}
