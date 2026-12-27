//! Cola de impresión y envío a cada tipo de impresora.
use crate::{R, Sistema, config::{Conexion, Config, Hojas}, doc::Doc, formatos::{self, Lt}, util};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{io::Write, path::PathBuf, sync::OnceLock, time::Duration};

#[derive(Clone, Serialize, Deserialize, Debug)]
pub enum Contenido { Ticket(Vec<Lt>), Hoja(Doc), Cajon }
#[derive(Clone, Debug)]
pub struct Trabajo { pub id: i64, pub fecha: String, pub titulo: String, pub clase: String, pub impresora: String, pub copias: i64, pub estado: String, pub error: String, pub intentos: i64 }
/// Lo que solo puede hacer el sistema del teléfono: Bluetooth y su servicio de impresión.
pub enum Externo<'a> { Bluetooth(&'a str, &'a [u8]), Pdf(&'a str, &'a [u8]) }
type Puente = Box<dyn Fn(Externo) -> R<()> + Send + Sync>;
static PUENTE: OnceLock<Puente> = OnceLock::new();
pub fn poner_puente(p: Puente) { let _ = PUENTE.set(p); }
fn externo(e: Externo) -> R<()> { PUENTE.get().ok_or("Esta conexión solo funciona en el teléfono")?(e) }

pub fn nombre(c: &Conexion) -> String { match c { Conexion::Sistema(s) => if s.is_empty() { "Impresora del sistema".into() } else { s.clone() }, Conexion::Red(s) => format!("Red {s}"), Conexion::Bluetooth(s) => format!("Bluetooth {s}"), Conexion::Puerto(s) => format!("Puerto {s}"), Conexion::Archivo => "Guardar en PDF".into() } }

impl Sistema {
    pub fn encolar(&self, titulo: &str, c: &Contenido, copias: u8, comp: Option<i64>) -> R<i64> {
        let cfg = self.config()?;
        let (clase, con) = match c { Contenido::Hoja(_) => ("hoja", &cfg.hojas.conexion), Contenido::Ticket(_) => ("ticket", &cfg.termica.conexion), Contenido::Cajon => { if cfg.termica.conexion == Conexion::Archivo { return Err("El cajón se abre a través de la impresora térmica: configurala primero".into()) } ("cajón", &cfg.termica.conexion) } };
        self.db.execute("INSERT INTO cola(fecha,titulo,clase,impresora,contenido,copias,comprobante_id) VALUES(?,?,?,?,?,?,?)", params![util::ahora(), titulo, clase, nombre(con), serde_json::to_vec(c)?, copias.max(1), comp])?;
        Ok(self.db.last_insert_rowid())
    }
    pub fn logo(&self) -> R<Vec<u8>> { Ok(self.dato("logo")?.unwrap_or_default()) }
    pub fn contenido_comprobante(&self, id: i64, hoja: bool) -> R<(String, Contenido)> {
        let (c, cfg) = (self.comprobante(id)?, self.config()?);
        Ok((c.titulo(), if hoja { Contenido::Hoja(formatos::hoja(&c, &cfg, &self.logo()?)?) } else { Contenido::Ticket(formatos::ticket(&c, &cfg)) }))
    }
    pub fn imprimir_comprobante(&self, id: i64, hoja: bool, copias: u8) -> R<()> { let (t, c) = self.contenido_comprobante(id, hoja)?; self.encolar(&t, &c, copias, Some(id))?; Ok(()) }
    /// Documento dibujable de cualquier contenido, para verlo o guardarlo.
    pub fn dibujar(&self, c: &Contenido) -> R<Doc> { match c { Contenido::Hoja(d) => Ok(d.clone()), Contenido::Ticket(l) => formatos::ticket_doc(l, &self.config()?.termica, &self.logo()?), Contenido::Cajon => Err("No tiene vista previa".into()) } }
    pub fn cola(&self) -> R<Vec<Trabajo>> {
        let mut q = self.db.prepare_cached("SELECT id,fecha,titulo,clase,impresora,copias,estado,error,intentos FROM cola ORDER BY id DESC LIMIT 300")?;
        let v = q.query_map([], |r| Ok(Trabajo { id: r.get(0)?, fecha: r.get(1)?, titulo: r.get(2)?, clase: r.get(3)?, impresora: r.get(4)?, copias: r.get(5)?, estado: r.get(6)?, error: r.get(7)?, intentos: r.get(8)? }))?.collect::<Result<_, _>>()?; Ok(v)
    }
    pub fn contenido_cola(&self, id: i64) -> R<Contenido> { Ok(serde_json::from_slice(&self.db.query_row("SELECT contenido FROM cola WHERE id=?", [id], |r| r.get::<_, Vec<u8>>(0))?)?) }
    /// Vuelve a mandar un trabajo ya impreso, cancelado o con error. Uno en espera no se duplica.
    pub fn reimprimir(&self, id: i64) -> R<()> { self.db.execute("UPDATE cola SET estado='pendiente',error='',fecha=? WHERE id=? AND estado<>'imprimiendo'", params![util::ahora(), id])?; Ok(()) }
    pub fn cancelar_impresion(&self, id: i64) -> R<()> { if self.db.execute("UPDATE cola SET estado='cancelado' WHERE id=? AND estado IN('pendiente','error')", [id])? == 0 { return Err("Ya se envió a la impresora".into()) } Ok(()) }
    pub fn limpiar_cola(&self) -> R<()> { self.db.execute("DELETE FROM cola WHERE estado IN('listo','cancelado')", [])?; Ok(()) }
    /// Al arrancar: lo que quedó a medias no se repite solo, para no imprimir dos veces. También borra lo impreso hace más de 30 días.
    pub fn recuperar_cola(&self) -> R<()> {
        self.db.execute("UPDATE cola SET estado='error',error='El programa se cerró mientras imprimía. Revisá si salió y, si no, reimprimí.' WHERE estado='imprimiendo'", [])?;
        self.db.execute("DELETE FROM cola WHERE estado IN('listo','cancelado') AND fecha<?", [(chrono::Local::now() - chrono::Duration::days(30)).format("%Y-%m-%d").to_string()])?; Ok(())
    }
    /// Imprime el siguiente trabajo pendiente. Devuelve false si no había.
    pub fn imprimir_siguiente(&self) -> R<bool> {
        let t: Option<(i64, String, Vec<u8>, i64)> = self.db.prepare_cached("UPDATE cola SET estado='imprimiendo',intentos=intentos+1 WHERE id=(SELECT id FROM cola WHERE estado='pendiente' ORDER BY id LIMIT 1) RETURNING id,titulo,contenido,copias")?.query_row([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional()?;
        let Some((id, titulo, c, copias)) = t else { return Ok(false) };
        let r = (|| -> R<String> { let cfg = self.config()?; let c: Contenido = serde_json::from_slice(&c)?; let mut d = String::new(); for _ in 0..copias { d = self.enviar(&cfg, &titulo, &c)? } Ok(d) })();
        let (e, m) = match r { Ok(d) => ("listo", d), Err(e) => ("error", e.to_string()) };
        self.db.execute("UPDATE cola SET estado=?,error=? WHERE id=?", params![e, m, id])?;
        Ok(true)
    }
    fn enviar(&self, cfg: &Config, titulo: &str, c: &Contenido) -> R<String> {
        match c {
            Contenido::Hoja(d) => self.hoja(&cfg.hojas, titulo, d),
            Contenido::Cajon => crudo(&cfg.termica.conexion, titulo, &formatos::CAJON),
            Contenido::Ticket(l) => {
                let t = &cfg.termica;
                if t.grafica || t.conexion == Conexion::Archivo { return self.hoja(&Hojas { conexion: t.conexion.clone(), ..cfg.hojas.clone() }, titulo, &formatos::ticket_doc(l, t, &self.logo()?)?) }
                crudo(&t.conexion, titulo, &formatos::escpos(l, t, &self.logo()?)?)
            }
        }
    }
    fn hoja(&self, h: &Hojas, titulo: &str, d: &Doc) -> R<String> {
        match &h.conexion {
            Conexion::Archivo => { let p = self.guardar_pdf(titulo, d)?; Ok(format!("Guardado en {}", p.display())) }
            Conexion::Sistema(n) => { sistema(n, titulo, d)?; Ok(String::new()) }
            _ => Err("Para hojas elegí una impresora del sistema o guardar en PDF".into()),
        }
    }
    pub fn guardar_pdf(&self, titulo: &str, d: &Doc) -> R<PathBuf> {
        let dir = self.dir.join("documentos"); std::fs::create_dir_all(&dir)?;
        let n: String = titulo.chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { '_' }).collect();
        let p = dir.join(format!("{n}_{}.pdf", chrono::Local::now().format("%Y%m%d-%H%M%S%3f")));
        std::fs::write(&p, d.pdf(titulo))?; Ok(p)
    }
}
fn crudo(c: &Conexion, titulo: &str, b: &[u8]) -> R<String> {
    match c {
        Conexion::Red(d) => {
            use std::net::ToSocketAddrs;
            let d = if d.contains(':') { d.clone() } else { format!("{d}:9100") };
            let a = d.to_socket_addrs().map_err(|_| format!("Dirección de impresora inválida: {d}"))?.next().ok_or("Dirección de impresora inválida")?;
            let mut s = std::net::TcpStream::connect_timeout(&a, Duration::from_secs(5)).map_err(|e| format!("La impresora {d} no responde: {e}"))?;
            s.set_write_timeout(Some(Duration::from_secs(20)))?; s.write_all(b)?; s.flush()?;
        }
        Conexion::Puerto(p) => {
            let p = if cfg!(windows) && !p.starts_with("\\\\") { format!("\\\\.\\{p}") } else { p.clone() };
            let mut f = std::fs::OpenOptions::new().write(true).open(&p).map_err(|e| format!("No se pudo abrir {p}: {e}"))?; f.write_all(b)?; f.flush()?;
        }
        Conexion::Bluetooth(d) => externo(Externo::Bluetooth(d, b))?,
        Conexion::Sistema(n) => sistema_crudo(n, titulo, b)?,
        Conexion::Archivo => return Err("No hay una impresora térmica configurada".into()),
    }
    Ok(String::new())
}

#[cfg(all(unix, not(target_os = "android")))]
mod so {
    use super::*;
    use std::process::{Command, Stdio};
    fn lp(n: &str, titulo: &str, b: &[u8], op: &[String]) -> R<()> {
        let mut c = Command::new("lp");
        if !n.is_empty() { c.args(["-d", n]); }
        c.args(["-t", titulo]);
        for o in op { c.args(["-o", o]); }
        let mut h = c.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().map_err(|_| "No está instalado CUPS (orden lp)")?;
        let e = h.stdin.take().unwrap().write_all(b);
        let s = h.wait_with_output()?;
        if !s.status.success() { return Err(format!("CUPS: {}", String::from_utf8_lossy(&s.stderr).trim()).into()) }
        e?; Ok(())
    }
    pub fn sistema_crudo(n: &str, t: &str, b: &[u8]) -> R<()> { lp(n, t, b, &["raw".into()]) }
    pub fn sistema(n: &str, t: &str, d: &Doc) -> R<()> {
        let (w, h) = (d.ancho * 25.4 / 72., d.alto * 25.4 / 72.);
        let m = [("A2", 420.), ("A3", 297.), ("A4", 210.), ("A5", 148.), ("A6", 105.)].into_iter().find(|x| (x.1 - w.min(h)).abs() < 1. && (w.max(h) / w.min(h) - 1.414).abs() < 0.02).map_or(format!("Custom.{w:.0}x{h:.0}mm"), |x| x.0.into());
        lp(n, t, &d.pdf(t), &[format!("media={m}")])
    }
    pub fn impresoras() -> Vec<String> { Command::new("lpstat").arg("-e").output().map(|o| String::from_utf8_lossy(&o.stdout).lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect()).unwrap_or_default() }
}
#[cfg(target_os = "android")]
mod so {
    use super::*;
    pub fn sistema_crudo(_: &str, _: &str, _: &[u8]) -> R<()> { Err("En el teléfono la térmica se conecta por red o Bluetooth".into()) }
    pub fn sistema(_: &str, t: &str, d: &Doc) -> R<()> { externo(Externo::Pdf(t, &d.pdf(t))) }
    pub fn impresoras() -> Vec<String> { vec!["Servicio de impresión".into()] }
}
#[cfg(windows)]
mod so {
    use super::*;
    use crate::doc::{Letra, Op};
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{Foundation::*, Graphics::{Gdi::*, Printing::*}, Storage::Xps::*};
    fn w(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
    fn falla(q: &str) -> Box<dyn std::error::Error + Send + Sync> { format!("{q}: {}", std::io::Error::last_os_error()).into() }
    fn elegida(n: &str) -> R<String> {
        if !n.is_empty() { return Ok(n.into()) }
        let mut b = [0u16; 512]; let mut k = 512;
        if unsafe { GetDefaultPrinterW(b.as_mut_ptr(), &mut k) } == 0 { return Err("No hay impresora predeterminada".into()) }
        Ok(String::from_utf16_lossy(&b[..k as usize - 1]))
    }
    pub fn sistema_crudo(n: &str, t: &str, b: &[u8]) -> R<()> {
        let (n, mut t, mut tipo) = (w(&elegida(n)?), w(t), w("RAW"));
        unsafe {
            let mut h: PRINTER_HANDLE = std::mem::zeroed();
            if OpenPrinterW(n.as_ptr(), &mut h, null()) == 0 { return Err(falla("No se pudo abrir la impresora")) }
            let d = DOC_INFO_1W { pDocName: t.as_mut_ptr(), pOutputFile: null_mut(), pDatatype: tipo.as_mut_ptr() };
            let mut r = Ok(());
            if StartDocPrinterW(h, 1, &d) == 0 { r = Err(falla("La impresora no aceptó el trabajo")) } else {
                StartPagePrinter(h);
                let mut i = 0;
                while i < b.len() { let mut k = 0; if WritePrinter(h, b[i..].as_ptr().cast(), (b.len() - i) as u32, &mut k) == 0 || k == 0 { r = Err(falla("Se cortó el envío a la impresora")); break } i += k as usize }
                EndPagePrinter(h); EndDocPrinter(h);
            }
            ClosePrinter(h); r
        }
    }
    pub fn sistema(n: &str, t: &str, d: &Doc) -> R<()> {
        let (n, t, drv) = (w(&elegida(n)?), w(t), w("WINSPOOL"));
        unsafe {
            // Papel y orientación del documento.
            let mut h: PRINTER_HANDLE = std::mem::zeroed();
            if OpenPrinterW(n.as_ptr(), &mut h, null()) == 0 { return Err(falla("No se pudo abrir la impresora")) }
            let k = DocumentPropertiesW(null_mut(), h, n.as_ptr(), null_mut(), null(), 0);
            let mut dm = vec![0u64; (k.max(0) as usize).div_ceil(8) + 1];
            let ok = k > 0 && DocumentPropertiesW(null_mut(), h, n.as_ptr(), dm.as_mut_ptr().cast(), null(), DM_OUT_BUFFER as u32) >= 0;
            if ok {
                let m = &mut *dm.as_mut_ptr().cast::<DEVMODEW>();
                let (a, b) = (d.ancho * 25.4 / 72., d.alto * 25.4 / 72.);
                let papel = [(66, 420.), (8, 297.), (9, 210.), (11, 148.), (70, 105.)].into_iter().find(|x: &(i16, f32)| (x.1 - a.min(b)).abs() < 1. && (a.max(b) / a.min(b) - 1.414).abs() < 0.02);
                m.dmFields |= DM_ORIENTATION | DM_PAPERSIZE;
                let q = &mut m.Anonymous1.Anonymous1;
                match papel { Some(p) => { q.dmPaperSize = p.0; q.dmOrientation = if a > b { 2 } else { 1 } } None => { q.dmPaperSize = 256; q.dmOrientation = 1; q.dmPaperWidth = (a * 10.) as i16; q.dmPaperLength = (b * 10.).min(32000.) as i16; m.dmFields |= DM_PAPERWIDTH | DM_PAPERLENGTH } }
                DocumentPropertiesW(null_mut(), h, n.as_ptr(), dm.as_mut_ptr().cast(), dm.as_ptr().cast(), (DM_IN_BUFFER | DM_OUT_BUFFER) as u32);
            }
            ClosePrinter(h);
            let dc = CreateDCW(drv.as_ptr(), n.as_ptr(), null(), if ok { dm.as_ptr().cast() } else { null() });
            if dc.is_null() { return Err(falla("No se pudo preparar la impresora")) }
            let r = dibujar(dc, &t, d);
            DeleteDC(dc); r
        }
    }
    unsafe fn dibujar(dc: HDC, t: &[u16], d: &Doc) -> R<()> { unsafe {
        let (kx, ky) = (GetDeviceCaps(dc, LOGPIXELSX as i32) as f32 / 72., GetDeviceCaps(dc, LOGPIXELSY as i32) as f32 / 72.);
        let (ox, oy) = (GetDeviceCaps(dc, PHYSICALOFFSETX as i32), GetDeviceCaps(dc, PHYSICALOFFSETY as i32));
        let px = |x: f32| (x * kx).round() as i32 - ox;
        let py = |y: f32| (y * ky).round() as i32 - oy;
        let rgb = |c: &[u8; 3]| c[0] as u32 | (c[1] as u32) << 8 | (c[2] as u32) << 16;
        let di = DOCINFOW { cbSize: size_of::<DOCINFOW>() as i32, lpszDocName: t.as_ptr(), lpszOutput: null(), lpszDatatype: null(), fwType: 0 };
        if StartDocW(dc, &di) <= 0 { return Err(falla("La impresora no aceptó el documento")) }
        SetBkMode(dc, TRANSPARENT as i32); SetTextAlign(dc, TA_BASELINE | TA_LEFT);
        let logo = image::load_from_memory(&d.logo).ok().map(|i| { let i = i.to_rgba8(); let (a, b) = i.dimensions(); (a, b, i.pixels().flat_map(|p| { let k = p[3] as u32; let f = |v: u8| ((v as u32 * k + 255 * (255 - k)) / 255) as u8; [f(p[2]), f(p[1]), f(p[0]), 0] }).collect::<Vec<u8>>()) });
        let caja = |x: f32, y: f32, a: f32, b: f32, c: &[u8; 3]| { let br = CreateSolidBrush(rgb(c)); let r = RECT { left: px(x), top: py(y), right: px(x + a).max(px(x) + 1), bottom: py(y + b).max(py(y) + 1) }; FillRect(dc, &r, br); DeleteObject(br as _); };
        for p in &d.paginas {
            if StartPage(dc) <= 0 { AbortDoc(dc); return Err(falla("Error al imprimir la página")) }
            for o in p { match o {
                Op::Texto { x, y, tam, letra, s, color } => {
                    let f = w(if matches!(letra, Letra::Normal | Letra::Negrita) { "Arial" } else { "Courier New" });
                    let h = CreateFontW(-(tam * ky).round() as i32, 0, 0, 0, if matches!(letra, Letra::Negrita | Letra::FijaNegrita) { 700 } else { 400 }, 0, 0, 0, DEFAULT_CHARSET as _, 0, 0, 0, 0, f.as_ptr());
                    let a = SelectObject(dc, h as _); SetTextColor(dc, rgb(color));
                    let s: Vec<u16> = s.encode_utf16().collect(); TextOutW(dc, px(*x), py(*y), s.as_ptr(), s.len() as i32);
                    SelectObject(dc, a); DeleteObject(h as _);
                }
                Op::Linea { x1, y1, x2, y2, ancho, color } => caja(x1.min(*x2) - ancho / 2., y1.min(*y2) - ancho / 2., (x1 - x2).abs() + ancho, (y1 - y2).abs() + ancho, color),
                Op::Caja { x, y, w, h, color } => caja(*x, *y, *w, *h, color),
                Op::Logo { x, y, w, h } => if let Some((a, b, v)) = &logo {
                    let mut i: BITMAPINFO = std::mem::zeroed();
                    i.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: *a as i32, biHeight: -(*b as i32), biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
                    StretchDIBits(dc, px(*x), py(*y), (w * kx) as i32, (h * ky) as i32, 0, 0, *a as i32, *b as i32, v.as_ptr().cast(), &i, DIB_RGB_COLORS, SRCCOPY);
                },
            } }
            if EndPage(dc) <= 0 { AbortDoc(dc); return Err(falla("Error al imprimir la página")) }
        }
        if EndDoc(dc) <= 0 { return Err(falla("No se pudo terminar la impresión")) }
        Ok(())
    } }
    pub fn impresoras() -> Vec<String> { unsafe {
        let f = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
        let (mut n, mut k) = (0, 0);
        EnumPrintersW(f, null(), 4, null_mut(), 0, &mut n, &mut k);
        if n == 0 { return vec![] }
        let mut b = vec![0u64; (n as usize).div_ceil(8)];
        if EnumPrintersW(f, null(), 4, b.as_mut_ptr().cast(), n, &mut n, &mut k) == 0 { return vec![] }
        std::slice::from_raw_parts(b.as_ptr().cast::<PRINTER_INFO_4W>(), k as usize).iter().map(|p| { let mut l = 0; while *p.pPrinterName.add(l) != 0 { l += 1 } String::from_utf16_lossy(std::slice::from_raw_parts(p.pPrinterName, l)) }).collect()
    } }
}
pub use so::impresoras;
use so::{sistema, sistema_crudo};
