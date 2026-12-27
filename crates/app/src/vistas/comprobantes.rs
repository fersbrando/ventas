//! Ventas, presupuestos, remitos, recibos: ver, reimprimir, devolver, anular y facturar.
use super::modal;
use crate::{app::{App, Fin}, iconos as i, tema::*};
use eframe::egui::{self, Ui, vec2};
use ventas_nucleo::{config::Clase, mp, util::{self, cant, leer_cant, leer_fecha, pesos, plata}, ventas::{Comprobante, FiltroC, Nuevo, Tipo}};

pub struct Comprobantes { f: FiltroC, desde: String, hasta: String, res: Vec<Comprobante>, clave: Option<(FiltroC, u64)>, ver: Option<Detalle> }
impl Default for Comprobantes { fn default() -> Self { let h = util::fecha_ar(&util::hoy()); Self { f: Default::default(), desde: h.clone(), hasta: h, res: vec![], clave: None, ver: None } } }
struct Detalle { c: Comprobante, dev: Vec<String>, max: Vec<i64>, motivo: String, medio: Option<usize>, accion: u8 }

impl App {
    fn detalle(&mut self, id: i64) { let r = self.s().comprobante(id).and_then(|c| Ok(Detalle { max: if c.tipo == Tipo::Venta { self.s().devolvible(id)? } else { vec![] }, dev: vec![String::new(); c.items.len()], c, motivo: String::new(), medio: None, accion: 0 })); if let Some(d) = self.ver(r) { self.comp.ver = Some(d) } }
    pub fn ver_comprobantes(&mut self, ui: &mut Ui) {
        titulo(ui, i::COMPROBANTES, "Comprobantes");
        ui.horizontal_wrapped(|ui| {
            let v = &mut self.comp;
            elegir(ui, "tc", "Tipo", &mut v.f.tipo, &std::iter::once((None, "Todos".into())).chain(Tipo::TODOS.map(|t| (Some(t), t.nombre().into()))).collect::<Vec<_>>());
            campo_ancho(ui, "Desde", &mut v.desde, 110.); campo_ancho(ui, "Hasta", &mut v.hasta, 110.); campo(ui, "Número, cliente o producto", &mut v.f.texto);
            if self.cfg.arca.activo { ui.checkbox(&mut v.f.sin_cae, "Facturas pendientes de ARCA"); }
        });
        if let Some(d) = leer_fecha(&self.comp.desde) { self.comp.f.desde = d } if let Some(h) = leer_fecha(&self.comp.hasta) { self.comp.f.hasta = h }
        let k = (self.comp.f.clone(), self.cambio);
        if self.comp.clave.as_ref() != Some(&k) { let r = self.s().comprobantes(&k.0, 1000); self.comp.res = self.ver(r).unwrap_or_default(); self.comp.clave = Some(k) }
        let v = &self.comp.res;
        let s: i64 = v.iter().filter(|c| c.anulado.is_none()).map(|c| match c.tipo { Tipo::Venta => c.total, Tipo::Devolucion => -c.total, _ => 0 }).sum();
        nota(ui, &format!("{} comprobantes · ventas menos devoluciones {}", v.len(), pesos(s)));
        let r = tabla(ui, "comp", &[("Fecha", 125., false), ("Comprobante", 220., false), ("Cliente", 0., false), ("Vendedor", 110., false), ("Estado", 130., false), ("Total", 115., true)], v.len(), None, |ui, f, k| { let c = &v[f]; match k {
            0 => { ui.label(util::fecha_ar(&c.fecha)); } 1 => { ui.label(c.titulo()); } 2 => { ui.label(c.persona.as_ref().map_or("", |p| &p.nombre)); } 3 => { ui.label(&c.usuario); }
            4 => { if c.anulado.is_some() { let k = peligro(ui); ui.colored_label(k, "Anulado"); } else if c.cae.is_some() { let k = bien(ui); ui.colored_label(k, format!("{} Con CAE", i::FACTURA)); } else if !c.arca_estado.is_empty() { let k = peligro(ui); ui.colored_label(k, "Sin autorizar").on_hover_text(&c.arca_error); } }
            _ => { ui.strong(plata(c.total)); } } });
        if let Some(k) = r { let id = self.comp.res[k].id; self.detalle(id) }
    }
    pub fn dialogos_comprobantes(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.comp.ver.take() else { return };
        let c = d.c.clone(); let (mut cerrar, mut hacer) = (false, ""); let anula = self.puede("anular");
        let medios = self.cfg.medios.clone();
        let ab = modal(ctx, "comprobante", 640., |ui| {
            titulo(ui, i::COMPROBANTES, &c.titulo());
            ui.label(format!("{} · {} · {}", util::fecha_ar(&c.fecha), c.persona.as_ref().map_or("Consumidor final", |p| &p.nombre), c.usuario));
            if let Some(a) = &c.anulado { let k = peligro(ui); ui.colored_label(k, format!("Anulado: {a}")); }
            if !c.arca_error.is_empty() { let k = peligro(ui); ui.colored_label(k, &c.arca_error); }
            egui::Grid::new("its").num_columns(4).striped(true).spacing(vec2(16., 6.)).show(ui, |ui| for (k, x) in c.items.iter().enumerate() {
                ui.label(format!("{} {}", cant(x.cantidad), x.unidad)); ui.add(egui::Label::new(&x.nombre).wrap()); ui.label(plata(x.total()));
                if d.accion == 1 { ui.add(egui::TextEdit::singleline(&mut d.dev[k]).hint_text(format!("de {}", cant(d.max[k]))).desired_width(70.)); }
                ui.end_row();
            });
            if c.ajuste != 0 { ui.label(format!("{}: {}", if c.ajuste < 0 { "Descuento" } else { "Recargo" }, pesos(c.ajuste))); }
            grande(ui, &pesos(c.total), 24.);
            for p in &c.pagos { ui.label(format!("{}: {}{}", p.medio, pesos(p.monto), if p.referencia.is_empty() { String::new() } else { format!("  ({})", p.referencia) })); }
            if !c.nota.is_empty() { ui.label(&c.nota); }
            ui.separator();
            if d.accion == 0 { ui.horizontal_wrapped(|ui| {
                if ui.add(principal(ui, i::IMPRIMIR, "Reimprimir ticket")).clicked() { hacer = "ticket" }
                if ui.add(boton(i::PDF, "Ver en hoja")).clicked() { hacer = "hoja" }
                if ui.add(boton(i::VER, "Ver ticket")).clicked() { hacer = "ver" }
                if ui.add(boton(i::COPIAR, "Usar en una venta nueva")).clicked() { hacer = "copiar" }
                let vig = c.anulado.is_none();
                if self.cfg.arca.activo && vig && c.cae.is_none() && matches!(c.tipo, Tipo::Venta | Tipo::Devolucion) && ui.add(boton(i::FACTURA, if c.arca_estado.is_empty() { "Facturar en ARCA" } else { "Reintentar en ARCA" })).clicked() { hacer = "arca" }
                if anula && vig { if c.tipo == Tipo::Venta && d.max.iter().any(|m| *m > 0) && ui.add(boton(i::DEVOLVER, "Devolver")).clicked() { d.accion = 1 } if ui.add(boton(i::BORRAR, "Anular")).clicked() { d.accion = 2 } }
                if anula && !vig_mp(&c).is_empty() && !self.cfg.mp.token.is_empty() && ui.add(boton(i::QR, "Reembolsar en Mercado Pago")).clicked() { d.accion = 3 }
                cerrar = ui.add(boton(i::CERRAR, "Cerrar")).clicked();
            }); } else {
                ui.strong(match d.accion { 1 => "Devolución: escribí cuánto se devuelve de cada producto", 2 if c.cae.is_some() => "Esta factura tiene CAE: se va a emitir una nota de crédito", 2 => "Anular: se revierten el stock, la caja y la cuenta corriente", _ => "Se devuelve el total del cobro a quien pagó con Mercado Pago" });
                if d.accion < 3 { campo_ancho(ui, "Motivo", &mut d.motivo, 400.); }
                if d.accion == 1 { ui.horizontal(|ui| { elegir(ui, "md", "Se devuelve por", &mut d.medio, &std::iter::once((None, "El mismo medio de pago".into())).chain(medios.iter().enumerate().filter(|m| m.1.activo).map(|(k, m)| (Some(k), m.nombre.clone()))).collect::<Vec<_>>()); if ui.button("Devolver todo").clicked() { d.dev = d.max.iter().map(|m| cant(*m)).collect() } }); }
                ui.horizontal(|ui| { if ui.add(principal(ui, i::SI, "Confirmar")).clicked() { hacer = match d.accion { 1 => "devolver", 2 => "anular", _ => "reembolsar" } } if ui.add(boton(i::CERRAR, "Volver")).clicked() { d.accion = 0 } });
            }
        });
        let id = c.id;
        match hacer {
            "ticket" => { let r = self.s().imprimir_comprobante(id, false, 1); if self.ver(r).is_some() { self.avisar("Enviado a la cola de impresión") } }
            "hoja" => { let r = self.s().contenido_comprobante(id, true); self.previsualizar(r) }
            "ver" => { let r = self.s().contenido_comprobante(id, false); self.previsualizar(r) }
            "copiar" => { if self.vender.carrito.is_empty() { self.cargar(Nuevo { items: c.items.clone(), persona: c.persona.clone(), ajuste: c.ajuste.min(0), nota: String::new(), ..Default::default() }); return } self.error("Primero cobrá o dejá en espera la venta actual") }
            "arca" => { self.facturar(id, 1, 1); return }
            "anular" => { let r = self.s().anular(id, &d.motivo); if let Some(nc) = self.ver(r) { self.cambio += 1; if let Some(nc) = nc { self.facturar(nc, 1, 1) } else { self.avisar("Comprobante anulado") } return } }
            "devolver" => {
                let q: Option<Vec<i64>> = d.dev.iter().map(|s| if s.trim().is_empty() { Some(0) } else { leer_cant(s) }).collect();
                let m = d.medio.map(|k| (medios[k].nombre.clone(), medios[k].clase));
                let r = match q { Some(q) if q.iter().any(|x| *x > 0) => self.s().devolver(id, &q, m, &d.motivo), Some(_) => Err("Escribí qué cantidad se devuelve".into()), None => Err("Hay una cantidad que no es un número".into()) };
                if let Some(n) = self.ver(r) { self.cambio += 1; if c.cae.is_some() { self.facturar(n, 1, 1) } else { let r = self.s().imprimir_comprobante(n, false, 1); self.ver(r); self.avisar("Devolución registrada") } return }
            }
            "reembolsar" => { let (t, o) = (self.cfg.mp.token.clone(), vig_mp(&c)); let r = self.s().auditar("Reembolso Mercado Pago", &format!("{} {o}", c.titulo())); self.ver(r); self.tarea("Mercado Pago", move |_| { mp::reembolsar(&t, &o)?; Ok(Box::new(|a: &mut App| a.avisar("Mercado Pago devolvió el dinero")) as Fin) }); d.accion = 0 }
            _ => {}
        }
        if ab && !cerrar { self.comp.ver = Some(d) }
    }
}
fn vig_mp(c: &Comprobante) -> String { if c.tipo != Tipo::Venta { return String::new() } c.pagos.iter().find(|p| p.clase == Clase::MercadoPago && p.referencia.starts_with("ORD")).map(|p| p.referencia.clone()).unwrap_or_default() }
