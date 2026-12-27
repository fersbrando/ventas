//! Ingreso de mercadería.
use super::intro;
use crate::{app::App, equipo, iconos as i, tema::*};
use eframe::egui::{self, Ui};
use ventas_nucleo::{catalogo::{Filtro, Persona, Producto}, config::Clase, util::{leer_cant, leer_plata, pesos, plata}, ventas::{Item, Nuevo, Pago, Tipo}};

pub struct Compras { pub persona: Option<Persona>, texto: String, filas: Vec<(Producto, String, String)>, nota: String, medio: usize, precios: bool }
impl Default for Compras { fn default() -> Self { Self { persona: None, texto: String::new(), filas: vec![], nota: String::new(), medio: 0, precios: true } } }
impl App {
    pub fn compra_codigo(&mut self, c: &str) { let r = self.s().por_codigo(c); match self.ver(r) { Some(Some(p)) => self.compra_mas(p), Some(None) => self.error(format!("No hay ningún producto con el código «{c}»")), None => {} } }
    fn compra_mas(&mut self, p: Producto) { match self.compras.filas.iter_mut().find(|f| f.0.id == p.id) { Some(f) => f.1 = ventas_nucleo::util::cant(leer_cant(&f.1).unwrap_or(0) + 1000), None => { let c = plata(p.costo); self.compras.filas.push((p, "1".into(), c)) } } self.compras.texto.clear() }
    pub fn ver_compras(&mut self, ui: &mut Ui) {
        titulo(ui, i::COMPRAS, "Compra de mercadería");
        ui.horizontal_wrapped(|ui| {
            let n = self.compras.persona.as_ref().map_or("Elegir proveedor".into(), |p| p.nombre.clone());
            if ui.add(boton(i::COMPRAS, &n)).clicked() { self.elegir_proveedor() }
            ui.add(egui::TextEdit::singleline(&mut self.compras.nota).hint_text("N.º de factura o remito del proveedor").desired_width(260.));
        });
        ui.horizontal(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut self.compras.texto).hint_text(format!("{}  Buscar o leer código", i::BUSCAR)).desired_width(ui.available_width() - 60.));
            if equipo::hay_camara() && ui.add(boton(i::CAMARA, "")).clicked() { equipo::escanear(); }
            if intro(ui, &r) { let t = self.compras.texto.trim().to_string(); if !t.is_empty() && let Ok(Some(p)) = self.s().por_codigo(&t) { self.compra_mas(p) } r.request_focus() }
        });
        if !self.compras.texto.trim().is_empty() {
            let r = self.s().buscar(&Filtro { texto: self.compras.texto.clone(), limite: 8, ..Default::default() }); let v = self.ver(r).unwrap_or_default(); let mut el = None;
            tarjeta(ui, |ui| { if v.is_empty() { ui.label("No se encontró. Los productos nuevos se crean en Inventario."); } for p in &v { if ui.add(egui::Button::new(format!("{}   {}   costo {}", p.codigo, p.titulo(), plata(p.costo))).min_size(egui::vec2(ui.available_width(), 30.)).truncate()).clicked() { el = Some(p.clone()) } } });
            if let Some(p) = el { self.compra_mas(p) }
        }
        let mut quitar = None; let mut total = 0;
        egui::ScrollArea::vertical().max_height((ui.available_height() - 100.).max(120.)).show(ui, |ui| for (k, (p, q, c)) in self.compras.filas.iter_mut().enumerate() { tarjeta(ui, |ui| ui.horizontal_wrapped(|ui| {
            ui.add_sized([230., 40.], egui::Label::new(p.titulo()).truncate()); campo_ancho(ui, &format!("Cantidad ({})", p.unidad), q, 100.); campo_ancho(ui, "Costo unitario", c, 120.);
            let t = ventas_nucleo::util::divr(leer_plata(c).unwrap_or(0) as i128 * leer_cant(q).unwrap_or(0) as i128, 1000); total += t; ui.strong(pesos(t)); if ui.add(boton(i::BORRAR, "")).clicked() { quitar = Some(k) }
        })); });
        if let Some(k) = quitar { self.compras.filas.remove(k); }
        if self.compras.filas.is_empty() { nota(ui, "Agregá los productos que llegaron: suman stock y actualizan el costo."); return }
        ui.horizontal_wrapped(|ui| {
            let ms: Vec<_> = self.cfg.medios.iter().enumerate().filter(|m| m.1.activo).map(|(k, m)| (k, m.nombre.clone())).collect();
            elegir(ui, "mc", "Se paga con", &mut self.compras.medio, &ms); ui.checkbox(&mut self.compras.precios, "Actualizar el precio de venta con la misma ganancia");
            grande(ui, &pesos(total), 24.);
            if ui.add(principal(ui, i::SI, "Registrar compra")).clicked() {
                let items: Option<Vec<Item>> = self.compras.filas.iter().map(|(p, q, c)| Some(Item { precio: leer_plata(c)?, costo: leer_plata(c)?, ..Item::de(p, leer_cant(q)?) })).collect();
                let r = match (items, self.cfg.medios.get(self.compras.medio)) { (Some(items), Some(m)) => { let tot = items.iter().map(Item::total).sum(); if m.clase == Clase::Cuenta && self.compras.persona.is_none() { Err("Elegí el proveedor para dejarla en cuenta corriente".into()) } else { self.s().comprar(&Nuevo { tipo: Tipo::Compra, persona: self.compras.persona.clone(), items, pagos: vec![Pago { medio: m.nombre.clone(), clase: m.clase, monto: tot, referencia: String::new() }], nota: self.compras.nota.clone(), mueve_stock: true, ..Default::default() }, self.compras.precios) } } _ => Err("Revisá las cantidades y los costos".into()) };
                if self.ver(r).is_some() { self.compras = Default::default(); self.cambio += 1; self.avisar("Compra registrada") }
            }
        });
    }
}
