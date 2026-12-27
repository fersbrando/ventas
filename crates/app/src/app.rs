//! Estado general, navegación, tareas en segundo plano y avisos.
use crate::{equipo::{self, Suceso}, iconos as i, tema::{self, *}, vistas::*};
use eframe::egui::{self, Id, Key, RichText, Ui, vec2};
use std::{path::PathBuf, sync::mpsc::{Receiver, Sender, channel}, time::{Duration, Instant}};
use ventas_nucleo::{R, Sistema, config::Config, doc::Doc, usuarios::Usuario};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Vista { Vender, Inventario, Comprobantes, Caja, Personas, Compras, Informes, Importar, Cola, Config }
/// Vista, ícono, nombre y permisos que la habilitan (alcanza con uno).
const VISTAS: [(Vista, &str, &str, &[&str]); 10] = [(Vista::Vender, i::VENDER, "Vender", &["vender"]), (Vista::Inventario, i::INVENTARIO, "Inventario", &["vender", "productos"]), (Vista::Comprobantes, i::COMPROBANTES, "Comprobantes", &["vender", "reportes"]), (Vista::Caja, i::CAJA, "Caja", &["caja", "cerrar"]), (Vista::Personas, i::PERSONAS, "Clientes", &["clientes", "compras"]), (Vista::Compras, i::COMPRAS, "Compras", &["compras"]), (Vista::Informes, i::INFORMES, "Informes", &["reportes"]), (Vista::Importar, i::IMPORTAR, "Importar", &["importar"]), (Vista::Cola, i::IMPRIMIR, "Impresión", &["vender"]), (Vista::Config, i::CONFIG, "Ajustes", &["config", "respaldo"])];

pub enum Fase { Asistente(inicio::Asistente), Clave(String, String), Ingreso(String, String, String), Dentro }
/// Lo que un hilo le devuelve a la pantalla.
pub type Fin = Box<dyn FnOnce(&mut App) + Send>;
pub struct Aviso { pub texto: String, pub error: bool, pub hasta: Instant }
pub struct Previa { pub titulo: String, pub doc: Doc, pub pagina: usize, pub contenido: ventas_nucleo::impresion::Contenido }

pub struct App {
    pub ctx: egui::Context, pub dir: PathBuf, pub fase: Fase, pub sis: Option<Sistema>, pub cfg: Config, pub u: Usuario, pub vista: Vista, pub tactil: bool,
    pub avisos: Vec<Aviso>, pub tareas: usize, tx: Sender<Fin>, rx: Receiver<Fin>, pub sucesos: Sender<Suceso>, rs: Receiver<Suceso>, cola_viva: bool,
    pub previa: Option<Previa>, pub logo: Option<egui::TextureHandle>, completa: bool, teclado: bool, trazo: usize,
    /// Sube con cada cambio en los datos: las vistas vuelven a consultar.
    pub cambio: u64,
    pub vender: vender::Vender, pub inv: inventario::Inventario, pub comp: comprobantes::Comprobantes, pub caja: caja::Caja, pub pers: personas::Personas, pub compras: compras::Compras, pub inf: informes::Informes, pub imp: importar::Importar, pub cola: cola::Cola, pub aj: ajustes::Ajustes,
}
impl App {
    pub fn nueva(ctx: &egui::Context, dir: PathBuf, tactil: bool) -> Self {
        equipo::preparar();
        let (tx, rx) = channel(); let (sucesos, rs) = channel();
        let cfg = Config::default();
        tema::letras(ctx, cfg.iconos); tema::aplicar(ctx, &cfg);
        let mut a = Self { ctx: ctx.clone(), dir, fase: Fase::Dentro, sis: None, cfg, u: Usuario::default(), vista: Vista::Vender, tactil, avisos: vec![], tareas: 0, tx, rx, sucesos, rs, cola_viva: false, previa: None, logo: None, completa: false, teclado: false, trazo: 2, cambio: 1,
            vender: Default::default(), inv: Default::default(), comp: Default::default(), caja: Default::default(), pers: Default::default(), compras: Default::default(), inf: Default::default(), imp: Default::default(), cola: Default::default(), aj: Default::default() };
        a.fase = if !Sistema::existe(&a.dir) { Fase::Asistente(Default::default()) } else if Sistema::pide_clave(&a.dir) { Fase::Clave(String::new(), String::new()) } else { match a.abrir(None) { Ok(f) => f, Err(e) => Fase::Clave(String::new(), e.to_string()) } };
        a
    }
    /// Abre la base y devuelve la pantalla que sigue.
    pub fn abrir(&mut self, clave: Option<&str>) -> R<Fase> {
        let s = Sistema::abrir(&self.dir, clave)?;
        // Un asistente interrumpido deja la base sin usuarios.
        let vacia = s.usuarios()?.is_empty();
        s.recuperar_cola()?;
        self.sis = Some(s);
        self.releer();
        if vacia { return Ok(Fase::Asistente(Default::default())) }
        self.hilo_cola();
        self.tarea("copia diaria", |s| { s.copia_diaria()?; Ok(Box::new(|_| {})) });
        Ok(Fase::Ingreso(String::new(), String::new(), String::new()))
    }
    pub fn s(&self) -> &Sistema { self.sis.as_ref().expect("base abierta") }
    /// Vuelve a leer la configuración y la aplica.
    pub fn releer(&mut self) {
        match self.s().config() { Ok(c) => self.cfg = c, Err(e) => self.error(e) }
        if self.trazo != self.cfg.iconos { self.trazo = self.cfg.iconos; tema::letras(&self.ctx, self.trazo) }
        tema::aplicar(&self.ctx, &self.cfg);
        self.logo = self.s().logo().ok().and_then(|b| image::load_from_memory(&b).ok()).map(|l| { let l = l.thumbnail(600, 600).to_rgba8(); self.ctx.load_texture("logo", egui::ColorImage::from_rgba_unmultiplied([l.width() as usize, l.height() as usize], &l), Default::default()) });
        if self.completa != self.cfg.pantalla_completa { self.pantalla(self.cfg.pantalla_completa) }
        self.cambio += 1;
    }
    pub fn pantalla(&mut self, si: bool) { self.completa = si; if !self.tactil { self.ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(si)) } }
    pub fn avisar(&mut self, t: impl Into<String>) { self.avisos.push(Aviso { texto: t.into(), error: false, hasta: Instant::now() + Duration::from_secs(4) }) }
    pub fn error(&mut self, e: impl ToString) { let t = e.to_string(); self.avisos.retain(|a| a.texto != t); self.avisos.push(Aviso { texto: t, error: true, hasta: Instant::now() + Duration::from_secs(9) }) }
    /// Muestra el error, si hubo, y devuelve el valor.
    pub fn ver<T>(&mut self, r: R<T>) -> Option<T> { match r { Ok(v) => Some(v), Err(e) => { self.error(e); None } } }
    pub fn puede(&self, p: &str) -> bool { self.u.puede(p) }
    /// Trabajo lento en otro hilo, con su propia conexión a la base.
    pub fn tarea(&mut self, que: &'static str, f: impl FnOnce(Sistema) -> R<Fin> + Send + 'static) {
        let s = match self.s().otra() { Ok(s) => s, Err(e) => return self.error(e) };
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        self.tareas += 1;
        std::thread::spawn(move || {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(s))).unwrap_or_else(|_| Err(format!("Error interno en {que}").into()));
            let fin: Fin = match r { Ok(f) => f, Err(e) => { let e = e.to_string(); Box::new(move |a: &mut App| a.error(e)) } };
            let _ = tx.send(Box::new(move |a: &mut App| { a.tareas -= 1; fin(a) })); ctx.request_repaint();
        });
    }
    fn hilo_cola(&mut self) {
        if std::mem::replace(&mut self.cola_viva, true) { return }
        let s = match self.s().otra() { Ok(s) => s, Err(e) => return self.error(e) };
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || loop {
            match s.imprimir_siguiente() {
                Ok(true) => {
                    let e = s.cola().ok().and_then(|c| c.into_iter().find(|t| t.estado == "error")).filter(|t| t.fecha >= (chrono::Local::now() - chrono::Duration::seconds(90)).format("%Y-%m-%d %H:%M:%S").to_string());
                    if tx.send(Box::new(move |a: &mut App| { a.cola.version += 1; if let Some(t) = e { a.error(format!("No se imprimió «{}»: {}", t.titulo, t.error)) } })).is_err() { return }
                    ctx.request_repaint();
                }
                _ => std::thread::sleep(Duration::from_millis(500)),
            }
        });
    }
    pub fn salir(&mut self) { if let Some(s) = &mut self.sis { s.usuario = 0 } self.u = Usuario::default(); self.previa = None; self.vender.cobro = None; self.fase = Fase::Ingreso(String::new(), String::new(), String::new()) }
    pub fn entrar(&mut self, u: Usuario) { self.u = u; self.fase = Fase::Dentro; self.cambio += 1; self.vista = VISTAS.iter().find(|v| v.3.iter().any(|p| self.puede(p))).map_or(Vista::Vender, |v| v.0); self.vender.enfocar = true }
    pub fn previsualizar(&mut self, r: R<(String, ventas_nucleo::impresion::Contenido)>) {
        let r = r.and_then(|(titulo, contenido)| Ok(Previa { doc: self.s().dibujar(&contenido)?, titulo, contenido, pagina: 0 }));
        if let Some(p) = self.ver(r) { self.previa = Some(p) }
    }
    pub fn guardar_como(&self, nombre: &str, b: Vec<u8>) { equipo::guardar(nombre, b, self.sucesos.clone(), self.ctx.clone()) }
    pub fn pedir_archivo(&self, p: equipo::Para) { equipo::abrir(p, self.sucesos.clone(), self.ctx.clone()) }
    pub fn exportar(&mut self, t: ventas_nucleo::formatos::Tabla, ext: &str) {
        let r = self.s().logo().and_then(|l| ventas_nucleo::exportar::guardar(&t, ext, &self.cfg, &l));
        if let Some(b) = self.ver(r) { self.guardar_como(&format!("{} {}.{ext}", t.titulo, ventas_nucleo::util::hoy()), b) }
    }

    fn suceso(&mut self, s: Suceso) {
        match s {
            Suceso::Aviso(t) => self.avisar(t),
            Suceso::Error(t) => self.error(t),
            Suceso::Codigo(c) => match self.vista { Vista::Inventario => self.inv.codigo_leido(c), Vista::Compras => self.compra_codigo(&c), _ => { self.vista = Vista::Vender; self.escanear(&c) } },
            Suceso::Abierto(p, n, b) => match p { equipo::Para::Importar => self.importar_abierto(n, b), _ => self.ajustes_abierto(p, n, b) },
        }
    }
    fn barra(&mut self, ui: &mut Ui, angosto: bool) {
        let vs: Vec<_> = VISTAS.iter().filter(|v| v.3.iter().any(|p| self.puede(p))).collect();
        if angosto {
            egui::Panel::bottom("barra").frame(egui::Frame::new().fill(ui.visuals().window_fill).inner_margin(2)).show(ui, |ui| ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.;
                let w = ui.available_width() / 5.;
                for v in vs.iter().take(4) { if icono_grande(ui, v.1, v.2, vec2(w, 54.), self.vista == v.0).clicked() { self.vista = v.0 } }
                let r = icono_grande(ui, i::LISTA, "Más", vec2(w, 54.), vs.iter().skip(4).any(|v| v.0 == self.vista));
                egui::Popup::menu(&r).show(|ui| {
                    for v in vs.iter().skip(4) { if ui.add(boton(v.1, v.2).min_size(vec2(170., 38.))).clicked() { self.vista = v.0; ui.close() } }
                    if ui.add(boton(i::SALIR, "Cambiar usuario").min_size(vec2(170., 38.))).clicked() { self.salir(); ui.close() }
                });
            }));
        } else {
            egui::Panel::left("barra").resizable(false).exact_size(92.).frame(egui::Frame::new().fill(ui.visuals().window_fill).inner_margin(4)).show(ui, |ui| {
                let alto = ((ui.available_height() - 104.) / vs.len() as f32).clamp(40., 62.);
                ui.vertical_centered(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.;
                    for v in &vs { if icono_grande(ui, v.1, v.2, vec2(84., alto), self.vista == v.0).clicked() { self.vista = v.0; if v.0 == Vista::Vender { self.vender.enfocar = true } } }
                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                        let n = self.u.nombre.split(' ').next().unwrap_or("").to_string();
                        if icono_grande(ui, i::SALIR, &n, vec2(84., 50.), false).on_hover_text("Cambiar de usuario").clicked() { self.salir() }
                        if icono_grande(ui, if self.completa { i::REDUCIR } else { i::AMPLIAR }, "F11", vec2(84., 48.), false).on_hover_text("Pantalla completa").clicked() { self.pantalla(!self.completa) }
                    });
                });
            });
        }
    }
    fn ver_previa(&mut self, ctx: &egui::Context) {
        let Some(mut p) = self.previa.take() else { return };
        let (mut cerrar, area) = (false, ctx.content_rect());
        let m = egui::Modal::new(Id::unique("previa")).show(ctx, |ui| {
            ui.set_width((area.width() - 50.).min(720.));
            ui.horizontal_wrapped(|ui| {
                titulo(ui, i::VER, &p.titulo);
                if ui.add(principal(ui, i::IMPRIMIR, "Imprimir")).clicked() { let r = self.s().encolar(&p.titulo, &p.contenido, 1, None); if self.ver(r).is_some() { self.avisar("Enviado a la cola de impresión"); cerrar = true } }
                if ui.add(boton(i::PDF, "Guardar PDF")).clicked() { self.guardar_como(&format!("{}.pdf", p.titulo.replace(['/', '\\', ':'], "-")), p.doc.pdf(&p.titulo)) }
                let n = p.doc.paginas.len();
                if n > 1 { if ui.add_enabled(p.pagina > 0, egui::Button::new("‹")).clicked() { p.pagina -= 1 } ui.label(format!("{} de {n}", p.pagina + 1)); if ui.add_enabled(p.pagina + 1 < n, egui::Button::new("›")).clicked() { p.pagina += 1 } }
                if ui.add(boton(i::CERRAR, "Cerrar")).clicked() { cerrar = true }
            });
            egui::ScrollArea::both().max_height(area.height() - 150.).show(ui, |ui| self.dibujar_doc(ui, &p.doc, p.pagina));
        });
        if !cerrar && !m.should_close() { self.previa = Some(p) }
    }
    pub fn dibujar_doc(&self, ui: &mut Ui, d: &Doc, pagina: usize) {
        use ventas_nucleo::doc::{Letra, Op};
        let k = (ui.available_width() / d.ancho).min(if d.ancho < 300. { 1.6 } else { 3. });
        let (r, p) = ui.allocate_painter(vec2(ui.available_width().max(d.ancho * k), d.alto * k), egui::Sense::hover());
        let o = r.rect.min + vec2(((r.rect.width() - d.ancho * k) / 2.).max(0.), 0.);
        p.rect_filled(egui::Rect::from_min_size(o, vec2(d.ancho, d.alto) * k), 2., egui::Color32::WHITE);
        let c = |c: &[u8; 3]| egui::Color32::from_rgb(c[0], c[1], c[2]);
        for op in d.paginas.get(pagina).into_iter().flatten() { match op {
            Op::Texto { x, y, tam, letra, s, color } => {
                let fija = matches!(letra, Letra::Fija | Letra::FijaNegrita);
                // La letra de pantalla no mide igual que la del papel: se ajusta el tamaño al ancho real.
                let w = ventas_nucleo::doc::ancho(s, *tam, *letra) * k;
                let mut t = tam * k * if fija { 0.98 } else { 1.04 };
                let f = |t: f32| if fija { egui::FontId::monospace(t) } else { egui::FontId::proportional(t) };
                let mut g = p.layout_no_wrap(s.clone(), f(t), c(color));
                if g.size().x > w + 0.5 && g.size().x > 0. { t *= w / g.size().x; g = p.layout_no_wrap(s.clone(), f(t), c(color)) }
                let q = o + vec2(x * k, y * k - g.size().y * 0.79);
                p.galley(q, g.clone(), c(color));
                if matches!(letra, Letra::Negrita | Letra::FijaNegrita) { p.galley(q + vec2(0.4, 0.), g, c(color)); }
            }
            Op::Linea { x1, y1, x2, y2, ancho, color } => { p.line_segment([o + vec2(*x1, *y1) * k, o + vec2(*x2, *y2) * k], egui::Stroke::new((ancho * k).max(0.7), c(color))); }
            Op::Caja { x, y, w, h, color } => { p.rect_filled(egui::Rect::from_min_size(o + vec2(*x, *y) * k, vec2(*w, *h) * k), 0., c(color)); }
            Op::Logo { x, y, w, h } => if let Some(l) = &self.logo { p.image(l.id(), egui::Rect::from_min_size(o + vec2(*x, *y) * k, vec2(*w, *h) * k), egui::Rect::from_min_max(egui::pos2(0., 0.), egui::pos2(1., 1.)), egui::Color32::WHITE); },
        } }
    }
    fn ver_avisos(&mut self, ctx: &egui::Context) {
        let ya = Instant::now();
        self.avisos.retain(|a| a.hasta > ya);
        if self.avisos.is_empty() { return }
        let mut quitar = None;
        egui::Area::new(Id::unique("avisos")).order(egui::Order::Tooltip).anchor(egui::Align2::CENTER_TOP, vec2(0., 12.)).show(ctx, |ui| for (k, a) in self.avisos.iter().enumerate() {
            let c = if a.error { egui::Color32::from_rgb(158, 34, 28) } else { egui::Color32::from_rgb(24, 104, 60) };
            let r = egui::Frame::new().fill(c).corner_radius(8).inner_margin(egui::Margin::symmetric(14, 9)).show(ui, |ui| { ui.set_max_width((ctx.content_rect().width() - 60.).min(560.)); ui.add(egui::Label::new(RichText::new(format!("{}  {}", if a.error { i::AVISO } else { i::SI }, a.texto)).color(egui::Color32::WHITE)).wrap()) });
            if r.response.interact(egui::Sense::click()).clicked() { quitar = Some(k) }
        });
        if let Some(k) = quitar { self.avisos.remove(k); }
        ctx.request_repaint_after(Duration::from_millis(500));
    }
}
impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if let Some([l, t, r, b]) = equipo::bordes() && let Some(z) = &mut raw.screen_rect { let k = ctx.pixels_per_point(); *z = egui::Rect::from_min_max(z.min + vec2(l as f32, t as f32) / k, z.max - vec2(r as f32, b as f32) / k) }
    }
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) { self.cuadro(ui) }
}
impl App {
    pub fn cuadro(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        while let Ok(f) = self.rx.try_recv() { f(self) }
        equipo::sucesos(&self.sucesos);
        while let Ok(s) = self.rs.try_recv() { self.suceso(s) }
        if self.tactil {
            ctx.request_repaint_after(Duration::from_millis(300));
            let t = ctx.egui_wants_keyboard_input(); if t != self.teclado { self.teclado = t; equipo::teclado(t) }
        }
        if ctx.input(|x| x.key_pressed(Key::F11)) { self.pantalla(!self.completa) }
        if !matches!(self.fase, Fase::Dentro) { egui::CentralPanel::default().show(ui, |ui| self.inicio(ui)); self.ver_avisos(&ctx); return }
        let angosto = ctx.content_rect().width() < 760.;
        self.barra(ui, angosto);
        if matches!(self.fase, Fase::Dentro) {
            egui::CentralPanel::default().frame(egui::Frame::new().fill(ui.visuals().panel_fill).inner_margin(if angosto { 8 } else { 14 })).show(ui, |ui| match self.vista {
                Vista::Vender => self.ver_vender(ui, angosto), Vista::Inventario => self.ver_inventario(ui), Vista::Comprobantes => self.ver_comprobantes(ui), Vista::Caja => self.ver_caja(ui), Vista::Personas => self.ver_personas(ui),
                Vista::Compras => self.ver_compras(ui), Vista::Informes => self.ver_informes(ui), Vista::Importar => self.ver_importar(ui), Vista::Cola => self.ver_cola(ui), Vista::Config => self.ver_ajustes(ui),
            });
            self.dialogos(&ctx);
            self.ver_previa(&ctx);
        }
        if self.tareas > 0 { egui::Area::new(Id::unique("tareas")).order(egui::Order::Foreground).anchor(egui::Align2::RIGHT_BOTTOM, vec2(-14., if angosto { -70. } else { -14. })).show(&ctx, |ui| { ui.spinner(); }); }
        self.ver_avisos(&ctx);
    }
}
