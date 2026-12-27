use crate::{app::App, iconos as i, tema::*};
use eframe::egui::{self, Ui, vec2};
use ventas_nucleo::{formatos::{Tabla, informe}, impresion::Contenido, reportes::{Informe, Totales}, util::{self, leer_fecha, pesos, plata}};
type Clave = (Informe, String, String, u64);
pub struct Informes { k: Informe, desde: String, hasta: String, t: Tabla, g: Vec<(String, i64)>, tot: Totales, clave: Option<Clave> }
impl Default for Informes { fn default() -> Self { let h = util::hoy(); Self { k: Informe::Dia, desde: format!("01/{}/{}", &h[5..7], &h[..4]), hasta: util::fecha_ar(&h), t: Tabla::default(), g: vec![], tot: Totales::default(), clave: None } } }
impl App {
    pub fn ver_informes(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            titulo(ui, i::INFORMES, "Informes");
            for (ic, e) in [(i::PDF, "pdf"), (i::XLS, "xlsx"), (i::CSV, "csv")] { if ui.add(boton(ic, &e.to_uppercase())).clicked() { self.exportar(self.inf.t.clone(), e) } }
            if ui.add(boton(i::IMPRIMIR, "Imprimir")).clicked() { let r = self.s().logo().map(|l| (self.inf.t.titulo.clone(), Contenido::Hoja(informe(&self.inf.t, &self.cfg, &l)))); self.previsualizar(r) }
        });
        ui.horizontal_wrapped(|ui| {
            let v = &mut self.inf;
            elegir(ui, "inf", "Informe", &mut v.k, &Informe::TODOS.map(|x| (x.0, x.1.into()))); campo_ancho(ui, "Desde", &mut v.desde, 110.); campo_ancho(ui, "Hasta", &mut v.hasta, 110.);
            let h = chrono::Local::now().date_naive();
            for (t, d) in [("Hoy", 0), ("7 días", 6), ("30 días", 29), ("Año", 364)] { if ui.button(t).clicked() { v.desde = util::fecha_ar(&(h - chrono::Duration::days(d)).to_string()); v.hasta = util::fecha_ar(&h.to_string()) } }
        });
        let (Some(d), Some(h)) = (leer_fecha(&self.inf.desde), leer_fecha(&self.inf.hasta)) else { ui.label("Escribí las fechas como día/mes/año."); return };
        let k = (self.inf.k, d.clone(), h.clone(), self.cambio);
        if self.inf.clave.as_ref() != Some(&k) { self.inf.clave = Some(k); let r = self.s().informe(self.inf.k, &d, &h).and_then(|x| Ok((x, self.s().totales(&d, &h)?))); match self.ver(r) { Some(((t, g), o)) => { self.inf.t = t; self.inf.g = g; self.inf.tot = o } None => { self.inf.t = Tabla::default(); self.inf.g.clear() } } }
        let o = self.inf.tot;
        ui.horizontal_wrapped(|ui| for (t, v) in [("Vendido", pesos(o.total)), ("Ganancia estimada", pesos(o.ganancia)), ("Ventas", o.ventas.to_string()), ("Promedio por venta", pesos(o.promedio))] { tarjeta(ui, |ui| ui.vertical(|ui| { ui.set_min_width(130.); nota(ui, t); grande(ui, &v, 20.) })); });
        if self.inf.g.len() > 1 { grafico(ui, &self.inf.g, !matches!(self.inf.k, Informe::Dia | Informe::Hora)) }
        let t = &self.inf.t;
        let s: f32 = t.columnas.iter().map(|c| c.peso).sum::<f32>().max(1.); let w = ui.available_width().max(640.) - 30. - t.columnas.len() as f32 * 9.;
        let cs: Vec<(&str, f32, bool)> = t.columnas.iter().map(|c| (c.titulo.as_str(), c.peso / s * w, c.derecha)).collect();
        for (a, b) in &t.pie { ui.strong(format!("{a}: $ {b}")); }
        if t.filas.is_empty() { ui.label("No hay datos en ese período."); } else { tabla(ui, &format!("inf{:?}", self.inf.k), &cs, t.filas.len(), None, |ui, f, k| { let x = &t.filas[f][k]; ui.label(x).on_hover_text(x); }); }
    }
}
/// Barras de un solo color: horizontales para comparar nombres, verticales para el tiempo.
fn grafico(ui: &mut Ui, g: &[(String, i64)], horizontal: bool) {
    let max = g.iter().map(|x| x.1).max().unwrap_or(0).max(1) as f32; let (a, texto, tenue) = (acento(ui), ui.visuals().text_color(), suave(ui));
    let f = egui::FontId::proportional(11.5);
    if horizontal {
        let v = &g[..g.len().min(8)];
        let (r, p) = ui.allocate_painter(vec2(ui.available_width().min(860.), v.len() as f32 * 23. + 4.), egui::Sense::hover());
        let (x0, w) = (r.rect.left() + 170., r.rect.width() - 280.);
        for (k, (n, m)) in v.iter().enumerate() {
            let y = r.rect.top() + k as f32 * 23. + 11.; let l = w * (*m as f32 / max).max(0.);
            let t = ui.painter().layout_job({ let mut j = egui::text::LayoutJob::simple_singleline(n.clone(), f.clone(), texto); j.wrap = egui::text::TextWrapping::truncate_at_width(160.); j }); p.galley(egui::pos2(x0 - 8. - t.size().x, y - t.size().y / 2.), t, texto);
            p.rect_filled(egui::Rect::from_min_size(egui::pos2(x0, y - 8.), vec2(l.max(2.), 16.)), egui::CornerRadius { ne: 4, se: 4, ..Default::default() }, a); p.text(egui::pos2(x0 + l + 6., y), egui::Align2::LEFT_CENTER, plata(*m), f.clone(), texto);
        }
    } else {
        let v = &g[g.len().saturating_sub(62)..]; let (r, p) = ui.allocate_painter(vec2(ui.available_width(), 150.), egui::Sense::hover());
        let (z, w) = (r.rect, r.rect.width() / v.len() as f32); let base = z.bottom() - 18.; let alto = base - z.top() - 16.;
        p.line_segment([egui::pos2(z.left(), base), egui::pos2(z.right(), base)], egui::Stroke::new(1., tenue)); let cada = (52. / w).ceil().max(1.) as usize;
        for (k, (n, m)) in v.iter().enumerate() {
            let x = z.left() + k as f32 * w; let h = alto * (*m as f32 / max).max(0.); let caja = egui::Rect::from_min_max(egui::pos2(x + 1., base - h), egui::pos2(x + (w - 1.).min(46.).max(2.), base));
            let sobre = r.hover_pos().is_some_and(|q| q.x >= x && q.x < x + w); p.rect_filled(caja, egui::CornerRadius { nw: 4, ne: 4, ..Default::default() }, if sobre { mezcla(a, texto, 0.35) } else { a });
            if k % cada == 0 { p.text(egui::pos2(x + 1., base + 4.), egui::Align2::LEFT_TOP, n.get(..5).unwrap_or(n), f.clone(), tenue); }
            if sobre { p.text(egui::pos2(z.right(), z.top()), egui::Align2::RIGHT_TOP, format!("{n}: {}", pesos(*m)), egui::FontId::proportional(13.), texto); }
        }
    }
}
