//! Apertura, movimientos, cierre parcial y cierre de caja.
use super::modal;
use crate::{app::App, iconos as i, tema::*};
use eframe::egui::{self, Ui, vec2};
use ventas_nucleo::{caja::Resumen, formatos, impresion::Contenido, util::{self, leer_plata, pesos, plata}};

#[derive(Default)]
pub struct Caja { inicial: String, mov: Option<(bool, String, String)>, cierre: Option<Cierre>, historial: bool }
#[derive(Default)]
struct Cierre { contado: String, nota: String, billetes: [u32; 9], contar: bool }
const BILLETES: [i64; 9] = [20_000, 10_000, 2_000, 1_000, 500, 200, 100, 50, 10];

impl App {
    fn imprimir_caja(&mut self, r: &Resumen, ver: bool) { let c = Contenido::Ticket(formatos::ticket_caja(r, &self.cfg)); let t = format!("{} {}", if r.cerrada { "Cierre de caja" } else { "Cierre parcial" }, r.sesion); if ver { self.previsualizar(Ok((t, c))) } else { let r = self.s().encolar(&t, &c, 1, None); self.ver(r); } }
    pub fn ver_caja(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| { titulo(ui, i::CAJA, "Caja"); ui.selectable_value(&mut self.caja.historial, false, "Actual"); ui.selectable_value(&mut self.caja.historial, true, "Cierres anteriores"); });
        if self.caja.historial {
            let r = self.s().sesiones(); let v: Vec<_> = self.ver(r).unwrap_or_default().into_iter().filter(|s| s.cerrada.is_some()).collect();
            let r = tabla(ui, "ses", &[("N.º", 50., false), ("Abierta", 130., false), ("Cerrada", 130., false), ("Usuario", 0., false), ("Esperado", 115., true), ("Contado", 115., true), ("Diferencia", 110., true)], v.len(), None, |ui, f, k| { let s = &v[f]; let d = s.contado.unwrap_or(0) - s.esperado.unwrap_or(0); match k { 0 => { ui.label(s.id.to_string()); } 1 => { ui.label(util::fecha_ar(&s.abierta)); } 2 => { ui.label(util::fecha_ar(s.cerrada.as_deref().unwrap_or(""))); } 3 => { ui.label(&s.usuario); } 4 => { ui.label(plata(s.esperado.unwrap_or(0))); } 5 => { ui.label(plata(s.contado.unwrap_or(0))); } _ => { if d < 0 { let c = peligro(ui); ui.colored_label(c, plata(d)); } else { ui.label(plata(d)); } } } });
            if let Some(k) = r { let r = self.s().resumen_caja(v[k].id); if let Some(r) = self.ver(r) { self.imprimir_caja(&r, true) } }
            return;
        }
        let r = self.s().sesion();
        let Some(s) = self.ver(r).flatten() else {
            tarjeta(ui, |ui| { ui.label("La caja está cerrada. Contá el efectivo que dejás para dar cambio y abrila."); campo(ui, "Efectivo inicial", &mut self.caja.inicial); if ui.add_enabled(self.puede("caja"), principal(ui, i::CAJA, "Abrir caja")).clicked() { let m = if self.caja.inicial.trim().is_empty() { Some(0) } else { leer_plata(&self.caja.inicial) }; let r = match m { Some(m) => self.s().abrir_caja(m), None => Err("El importe no es un número".into()) }; if self.ver(r).is_some() { self.caja.inicial.clear(); self.cambio += 1; self.avisar("Caja abierta") } } });
            return;
        };
        let r = self.s().resumen_caja(s.id); let Some(r) = self.ver(r) else { return };
        nota(ui, &format!("Caja n.º {} abierta el {} por {}", s.id, util::fecha_ar(&s.abierta), s.usuario));
        ui.horizontal_wrapped(|ui| {
            for (t, v) in [("Efectivo esperado", pesos(r.esperado)), ("Vendido", pesos(r.ventas_total)), ("Ventas", r.ventas.to_string()), ("Devoluciones", pesos(r.devoluciones))] { tarjeta(ui, |ui| ui.vertical(|ui| { ui.set_min_width(125.); nota(ui, t); grande(ui, &v, 20.) })); }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.add(boton(i::MAS, "Ingreso")).clicked() { self.caja.mov = Some((true, String::new(), String::new())) }
            if ui.add(boton(i::MENOS, "Egreso o retiro")).clicked() { self.caja.mov = Some((false, String::new(), String::new())) }
            if ui.add(boton(i::RELOJ, "Cierre parcial (X)")).clicked() { let r = self.s().cierre_parcial(); if let Some(r) = self.ver(r) { self.imprimir_caja(&r, true) } }
            if self.puede("cerrar") && ui.add(principal(ui, i::LLAVE, "Cerrar caja (Z)")).clicked() { self.caja.cierre = Some(Default::default()) }
        });
        if !r.medios.is_empty() { ui.horizontal_wrapped(|ui| for (m, v) in &r.medios { ui.label(format!("{m}: {}", pesos(*v))); ui.separator(); }); }
        let m = self.s().movimientos_caja(s.id); let m = self.ver(m).unwrap_or_default();
        tabla(ui, "mcaja", &[("Fecha", 125., false), ("Tipo", 115., false), ("Medio", 130., false), ("Detalle", 0., false), ("Usuario", 100., false), ("Importe", 115., true)], m.len(), None, |ui, f, k| { let x = &m[f]; match k { 0 => { ui.label(util::fecha_ar(&x.fecha)); } 1 => { ui.label(&x.tipo); } 2 => { ui.label(&x.medio); } 3 => { ui.label(&x.nota); } 4 => { ui.label(&x.usuario); } _ => { if x.monto < 0 { let c = peligro(ui); ui.colored_label(c, plata(x.monto)); } else { ui.label(plata(x.monto)); } } } });
    }
    pub fn dialogos_caja(&mut self, ctx: &egui::Context) {
        if let Some(mut m) = self.caja.mov.take() {
            let mut ok = false;
            let ab = modal(ctx, "mov", 340., |ui| { titulo(ui, i::EFECTIVO, if m.0 { "Ingreso de efectivo" } else { "Egreso de efectivo" }); campo(ui, "Importe", &mut m.1); campo(ui, "Motivo", &mut m.2); ok = ui.add(principal(ui, i::SI, "Registrar")).clicked() });
            if ok { let r = self.s().ingreso_egreso(m.0, leer_plata(&m.1).unwrap_or(0), &m.2); if self.ver(r).is_some() { self.cambio += 1; self.avisar("Movimiento registrado"); return } }
            if ab { self.caja.mov = Some(m) }
        }
        if let Some(mut c) = self.caja.cierre.take() {
            let mut ok = false;
            let ab = modal(ctx, "cierre", 400., |ui| {
                titulo(ui, i::LLAVE, "Cerrar caja"); ui.label("Contá el efectivo del cajón y escribí el total.");
                campo(ui, "Efectivo contado", &mut c.contado);
                ui.checkbox(&mut c.contar, "Contar por billetes");
                if c.contar { let mut ch = false; egui::Grid::new("bil").num_columns(4).spacing(vec2(12., 6.)).show(ui, |ui| for (k, b) in BILLETES.iter().enumerate() { ui.label(pesos(b * 100).trim_end_matches(",00")); ch |= ui.add(egui::DragValue::new(&mut c.billetes[k]).range(0..=9999)).changed(); if k % 2 == 1 { ui.end_row() } }); if ch { c.contado = plata(BILLETES.iter().zip(c.billetes).map(|(b, n)| b * 100 * n as i64).sum()) } }
                campo_ancho(ui, "Observaciones", &mut c.nota, 340.);
                ok = ui.add(principal(ui, i::SI, "Cerrar e imprimir")).clicked();
            });
            if ok { let r = match leer_plata(&c.contado) { Some(v) => self.s().cerrar_caja(v, &c.nota), None => Err("Escribí el efectivo contado (0 si no hay)".into()) }; if let Some(r) = self.ver(r) { self.cambio += 1; self.imprimir_caja(&r, false); self.imprimir_caja(&r, true); return } }
            if ab { self.caja.cierre = Some(c) }
        }
    }
}
