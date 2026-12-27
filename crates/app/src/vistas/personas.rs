//! Clientes y proveedores, con su cuenta corriente, recibos y pagos.
use super::modal;
use crate::{app::App, iconos as i, tema::*};
use eframe::egui::{self, Ui};
use ventas_nucleo::{catalogo::Persona, config::{Clase, IVA_CLIENTE, iva_cliente}, util::{self, leer_plata, pesos, plata}, ventas::{Nuevo, Pago, Tipo}};

#[derive(Default)]
pub struct Personas { proveedores: bool, texto: String, /** Persona, límite escrito y si se está editando. */ pub editar: Option<(Persona, String, bool)>, pago: Option<(Persona, String, usize, String)> }
impl App {
    pub fn ver_personas(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            titulo(ui, i::PERSONAS, "Clientes y proveedores");
            ui.selectable_value(&mut self.pers.proveedores, false, "Clientes"); if self.puede("compras") { ui.selectable_value(&mut self.pers.proveedores, true, "Proveedores"); } else { self.pers.proveedores = false }
            if ui.add(principal(ui, i::MAS, if self.pers.proveedores { "Proveedor" } else { "Cliente" })).clicked() { self.pers.editar = Some((Persona { tipo: if self.pers.proveedores { "proveedor" } else { "cliente" }.into(), ..Default::default() }, String::new(), true)) }
        });
        ui.add(egui::TextEdit::singleline(&mut self.pers.texto).hint_text(format!("{}  Nombre, documento, teléfono o correo", i::BUSCAR)).desired_width(ui.available_width() - 10.));
        let r = self.s().personas(if self.pers.proveedores { "proveedor" } else { "cliente" }, &self.pers.texto); let v = self.ver(r).unwrap_or_default();
        let r = tabla(ui, "pers", &[("Nombre", 0., false), ("Documento", 120., false), ("Condición", 180., false), ("Teléfono", 120., false), (if self.pers.proveedores { "Le debo" } else { "Debe" }, 115., true)], v.len(), None, |ui, f, k| { let p = &v[f]; match k { 0 => { ui.label(&p.nombre); } 1 => { ui.label(&p.doc); } 2 => { ui.label(iva_cliente(p.iva)); } 3 => { ui.label(&p.telefono); } _ => { if p.saldo > 0 { let c = peligro(ui); ui.colored_label(c, plata(p.saldo)); } else { ui.label(plata(p.saldo)); } } } });
        if let Some(k) = r { let p = v[k].clone(); self.pers.editar = Some((p.clone(), if p.limite > 0 { plata(p.limite) } else { String::new() }, false)) }
    }
    pub fn dialogos_personas(&mut self, ctx: &egui::Context) {
        if let Some((mut p, mut lim, mut edita)) = self.pers.editar.take() {
            let prov = p.tipo == "proveedor"; let (mut ok, mut cobrar) = (false, false);
            let movs = if p.id > 0 && !edita { self.s().cuenta(p.id).unwrap_or_default() } else { vec![] };
            let ab = modal(ctx, "ficha-p", 560., |ui| {
                titulo(ui, i::USUARIO, if p.id == 0 { if prov { "Proveedor nuevo" } else { "Cliente nuevo" } } else { &p.nombre });
                if edita {
                    ui.horizontal_wrapped(|ui| {
                        campo_ancho(ui, "Nombre o razón social", &mut p.nombre, 330.); campo_ancho(ui, "DNI o CUIT", &mut p.doc, 150.);
                        elegir(ui, "civa", "Condición frente al IVA", &mut p.iva, &IVA_CLIENTE.map(|x| (x.0, x.1.into())));
                        campo(ui, "Teléfono", &mut p.telefono); campo(ui, "Correo", &mut p.email); campo_ancho(ui, "Dirección", &mut p.direccion, 330.);
                        if !prov { campo_ancho(ui, "Límite de cuenta corriente", &mut lim, 180.); } campo_ancho(ui, "Notas", &mut p.notas, 480.);
                    });
                    ui.horizontal(|ui| { ok = ui.add(principal(ui, i::GUARDAR, "Guardar")).clicked(); if p.id > 0 && ui.add(boton(i::BORRAR, "Dar de baja")).clicked() { p.activo = false; ok = true } });
                } else {
                    ui.label([iva_cliente(p.iva), &p.doc, &p.telefono, &p.email, &p.direccion].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ")); if !p.notas.is_empty() { ui.label(&p.notas); }
                    grande(ui, &format!("{} {}", if prov { "Le debo" } else { "Debe" }, pesos(p.saldo)), 22.);
                    ui.horizontal(|ui| { cobrar = ui.add(principal(ui, i::RECIBO, if prov { "Registrar pago" } else { "Cobrar y dar recibo" })).clicked(); if ui.add(boton(i::EDITAR, "Editar")).clicked() { edita = true } });
                    ui.set_min_height(280.);
                    tabla(ui, "cta", &[("Fecha", 130., false), ("Detalle", 0., false), ("Importe", 120., true)], movs.len(), None, |ui, f, k| { let m = &movs[f]; ui.label(match k { 0 => util::fecha_ar(&m.0), 1 => m.1.clone(), _ => plata(m.2) }); });
                }
            });
            if cobrar { let s = if p.saldo > 0 { plata(p.saldo) } else { String::new() }; self.pers.pago = Some((p, s, 0, String::new())); return }
            if ok {
                p.limite = leer_plata(&lim).unwrap_or(0);
                let r = self.s().guardar_persona(&p);
                if let Some(id) = self.ver(r) { p.id = id; self.cambio += 1; self.avisar("Guardado"); if self.vista == crate::app::Vista::Vender && !prov { self.vender.persona = Some(p) } else if self.vista == crate::app::Vista::Compras && prov { self.compras.persona = Some(p) } return }
                p.activo = true;
            }
            if ab { self.pers.editar = Some((p, lim, edita)) }
        }
        if let Some(mut g) = self.pers.pago.take() {
            let prov = g.0.tipo == "proveedor"; let mut ok = false;
            let ms: Vec<_> = self.cfg.medios.iter().filter(|m| m.activo && m.clase != Clase::Cuenta).cloned().collect();
            let ab = modal(ctx, "pago", 380., |ui| {
                titulo(ui, i::RECIBO, if prov { "Pago a proveedor" } else { "Cobro de cuenta corriente" }); ui.label(format!("{} · saldo {}", g.0.nombre, pesos(g.0.saldo)));
                campo(ui, "Importe", &mut g.1); elegir(ui, "mp", "Medio", &mut g.2, &ms.iter().enumerate().map(|(k, m)| (k, m.nombre.clone())).collect::<Vec<_>>()); campo_ancho(ui, "Concepto", &mut g.3, 320.);
                ok = ui.add(principal(ui, i::SI, if prov { "Registrar pago" } else { "Emitir recibo" })).clicked();
            });
            if ok && let Some(m) = ms.get(g.2) {
                let n = Nuevo { tipo: if prov { Tipo::Pago } else { Tipo::Recibo }, persona: Some(g.0.clone()), pagos: vec![Pago { medio: m.nombre.clone(), clase: m.clase, monto: leer_plata(&g.1).unwrap_or(0), referencia: String::new() }], nota: g.3.clone(), ..Default::default() };
                let r = self.s().emitir(&n).and_then(|id| self.s().contenido_comprobante(id, false));
                if let Some(c) = self.ver(r) { self.cambio += 1; self.previsualizar(Ok(c)); return }
            }
            if ab { self.pers.pago = Some(g) }
        }
    }
}
