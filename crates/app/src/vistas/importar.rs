use crate::{app::{App, Fin}, equipo::Para, iconos as i, tema::*};
use eframe::egui::{self, Ui};
use std::sync::{Arc, atomic::{AtomicUsize, Ordering}};
use ventas_nucleo::{importar::{Campo, ModoStock, Opciones, Planilla, Resultado, leer, sugerir}, util};
#[derive(Default)]
pub struct Importar { nombre: String, bytes: Arc<Vec<u8>>, p: Arc<Planilla>, mapa: Vec<Option<Campo>>, op: Opciones, sep: Option<u8>, margen: String, r: Option<(bool, Resultado)>, avance: Option<Arc<AtomicUsize>> }
impl App {
    pub fn importar_abierto(&mut self, n: String, b: Vec<u8>) { self.imp = Importar { nombre: n, bytes: Arc::new(b), ..Default::default() }; self.vista = crate::app::Vista::Importar; self.releer_lista(0) }
    fn releer_lista(&mut self, hoja: usize) {
        let (n, b, sep, ex) = (self.imp.nombre.clone(), self.imp.bytes.clone(), self.imp.sep, self.cfg.extras.clone());
        self.tarea("importador", move |_| { let p = leer(&n, &b, hoja, sep)?; let ancho = p.filas.iter().map(Vec::len).max().unwrap_or(0); let mut m = sugerir(p.filas.first().map_or(&[], |f| f), &ex); m.resize(ancho, None); Ok(Box::new(move |a: &mut App| { a.imp.op.encabezado = m.iter().any(Option::is_some); a.imp.mapa = m; a.imp.p = Arc::new(p); a.imp.r = None }) as Fin) });
    }
    fn importar_ya(&mut self, simular: bool) {
        self.imp.op.margen = if self.imp.margen.trim().is_empty() { None } else { util::numero(&self.imp.margen, 100, true) };
        let (p, m, op, k) = (self.imp.p.clone(), self.imp.mapa.clone(), self.imp.op.clone(), Arc::new(AtomicUsize::new(0)));
        self.imp.avance = Some(k.clone());
        self.tarea("importador", move |s| { let r = s.importar(&p.filas, &m, &op, simular, |n| k.store(n, Ordering::Relaxed)); Ok(Box::new(move |a: &mut App| { a.imp.avance = None; if let Some(r) = a.ver(r) { if !simular { a.cambio += 1; a.avisar(format!("Importación terminada: {} nuevos y {} actualizados", r.nuevos, r.actualizados)) } a.imp.r = Some((simular, r)) } }) as Fin) });
    }
    pub fn ver_importar(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| { titulo(ui, i::IMPORTAR, "Importar productos"); if ui.add(principal(ui, i::XLS, "Elegir archivo")).clicked() { self.pedir_archivo(Para::Importar) } if !self.imp.nombre.is_empty() { ui.label(&self.imp.nombre); nota(ui, &self.imp.p.detalle); } });
        if self.imp.p.filas.is_empty() { tarjeta(ui, |ui| { ui.label("Sirven listas en CSV, TXT, Excel (XLSX, XLS, XLSB) y LibreOffice (ODS)."); ui.label("El programa reconoce la codificación, el separador y las columnas. Antes de guardar podés probar: te muestra cuántos productos son nuevos, cuántos cambian y qué filas tienen errores."); }); return }
        if let Some(k) = &self.imp.avance { let (n, t) = (k.load(Ordering::Relaxed), self.imp.p.filas.len()); ui.add(egui::ProgressBar::new(n as f32 / t.max(1) as f32).text(format!("{n} de {t}"))); ui.ctx().request_repaint_after(std::time::Duration::from_millis(150)); return }
        let p = self.imp.p.clone(); let mut releer = None;
        tarjeta(ui, |ui| ui.horizontal_wrapped(|ui| {
            let v = &mut self.imp;
            if p.hojas.len() > 1 { let mut h = p.hoja; if elegir(ui, "hoja", "Hoja", &mut h, &p.hojas.iter().cloned().enumerate().collect::<Vec<_>>()) { releer = Some(h) } }
            if p.hojas.is_empty() && elegir(ui, "sep", "Separador", &mut v.sep, &[(None, "Automático"), (Some(b';'), "Punto y coma"), (Some(b','), "Coma"), (Some(b'\t'), "Tabulación"), (Some(b'|'), "Barra |")].map(|x| (x.0, x.1.into()))) { releer = Some(0) }
            elegir(ui, "ms", "Stock de los que ya existen", &mut v.op.stock, &[(ModoStock::Reemplazar, "Reemplazar"), (ModoStock::Sumar, "Sumar"), (ModoStock::Ignorar, "No tocar")].map(|x| (x.0, x.1.into())));
            campo_ancho(ui, "Si no hay precio, costo + %", &mut v.margen, 150.); campo_ancho(ui, "Categoría por defecto", &mut v.op.categoria, 160.);
            ui.vertical(|ui| { ui.checkbox(&mut v.op.encabezado, "La primera fila son títulos"); ui.checkbox(&mut v.op.punto_decimal, "El punto separa decimales (1.250 = 1,25)"); });
            ui.vertical(|ui| { ui.checkbox(&mut v.op.crear, "Crear los nuevos"); ui.checkbox(&mut v.op.actualizar, "Actualizar los existentes"); ui.checkbox(&mut v.op.por_nombre, "Si no hay código, buscar por nombre"); });
        }));
        if let Some(h) = releer { self.releer_lista(h); return }
        ui.horizontal_wrapped(|ui| {
            if ui.add(boton(i::VER, "Probar sin guardar")).clicked() { self.importar_ya(true) }
            if ui.add(principal(ui, i::IMPORTAR, &format!("Importar {} filas", p.filas.len() - self.imp.op.encabezado as usize))).clicked() { self.importar_ya(false) }
            if let Some((s, r)) = &self.imp.r { ui.strong(format!("{}{} nuevos · {} actualizados · {} iguales · {} salteados · {} con error", if *s { "Prueba: " } else { "" }, r.nuevos, r.actualizados, r.iguales, r.salteados, r.errores.len())); }
        });
        if let Some((_, r)) = &self.imp.r && !r.errores.is_empty() { egui::CollapsingHeader::new("Ver filas con error").show(ui, |ui| egui::ScrollArea::vertical().max_height(130.).show(ui, |ui| for (f, e) in r.errores.iter().take(500) { ui.label(format!("Fila {f}: {e}")); })); }
        nota(ui, "Indicá qué es cada columna:");
        let ops: Vec<(Option<Campo>, String)> = std::iter::once((None, "— no usar —".to_string())).chain(Campo::FIJOS.into_iter().chain(self.cfg.extras.iter().cloned().map(Campo::Extra)).map(|c| { let n = c.nombre().to_string(); (Some(c), n) })).collect();
        egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| egui::Grid::new("previa-imp").striped(true).min_col_width(130.).show(ui, |ui| {
            for k in 0..self.imp.mapa.len() { let mut v = self.imp.mapa[k].clone(); if elegir(ui, &format!("m{k}"), "", &mut v, &ops) { if v.is_some() { for x in &mut self.imp.mapa { if *x == v { *x = None } } } self.imp.mapa[k] = v; self.imp.r = None } } ui.end_row();
            for (n, f) in p.filas.iter().take(40).enumerate() { for k in 0..self.imp.mapa.len() { let t = f.get(k).map_or("", |s| s); let t: String = t.chars().take(40).collect(); if n == 0 && self.imp.op.encabezado { ui.strong(t); } else { ui.label(t); } } ui.end_row() }
        }));
    }
}
