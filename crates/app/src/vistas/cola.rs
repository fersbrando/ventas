use crate::{app::App, iconos as i, tema::*};
use eframe::egui::Ui;
use ventas_nucleo::{impresion::Trabajo, util};
#[derive(Default)]
pub struct Cola { pub version: u64, vista: Option<(u64, u64)>, v: Vec<Trabajo>, sel: Option<i64> }
impl App {
    pub fn ver_cola(&mut self, ui: &mut Ui) {
        let viva = self.cola.v.iter().any(|t| matches!(t.estado.as_str(), "pendiente" | "imprimiendo"));
        if viva || self.cola.vista != Some((self.cola.version, self.cambio)) { let r = self.s().cola(); self.cola.v = self.ver(r).unwrap_or_default(); self.cola.vista = Some((self.cola.version, self.cambio)); if viva { ui.ctx().request_repaint_after(std::time::Duration::from_millis(400)) } }
        let mut r = Ok(()); let mut toco = false;
        let sel = self.cola.sel.and_then(|id| self.cola.v.iter().find(|t| t.id == id)).cloned();
        ui.horizontal_wrapped(|ui| {
            titulo(ui, i::IMPRIMIR, "Cola de impresión");
            if let Some(t) = &sel {
                if ui.add(principal(ui, i::REPETIR, "Reimprimir")).clicked() { r = self.s().reimprimir(t.id); toco = true }
                if t.clase != "cajón" && ui.add(boton(i::VER, "Ver")).clicked() { let c = self.s().contenido_cola(t.id).map(|c| (t.titulo.clone(), c)); self.previsualizar(c) }
                if matches!(t.estado.as_str(), "pendiente" | "error") && ui.add(boton(i::CERRAR, "Cancelar")).clicked() { r = self.s().cancelar_impresion(t.id); toco = true }
            }
            if ui.add(boton(i::BORRAR, "Quitar terminados")).clicked() { r = self.s().limpiar_cola(); toco = true }
        });
        if toco { self.cola.version += 1; self.ver(r); }
        nota(ui, &format!("Tickets: {} · Hojas: {}. Tocá un trabajo para reimprimirlo, verlo o cancelarlo.", ventas_nucleo::impresion::nombre(&self.cfg.termica.conexion), ventas_nucleo::impresion::nombre(&self.cfg.hojas.conexion)));
        let v = &self.cola.v;
        let r = tabla(ui, "cola", &[("Fecha", 125., false), ("Documento", 230., false), ("Impresora", 170., false), ("Copias", 55., true), ("Estado", 105., false), ("Detalle", 0., false)], v.len(), self.cola.sel.and_then(|s| v.iter().position(|t| t.id == s)), |ui, f, k| { let t = &v[f]; match k { 0 => { ui.label(util::fecha_ar(&t.fecha)); } 1 => { ui.label(&t.titulo); } 2 => { ui.label(&t.impresora); } 3 => { ui.label(t.copias.to_string()); } 4 => { let c = match t.estado.as_str() { "error" => peligro(ui), "listo" => bien(ui), _ => ui.visuals().text_color() }; ui.colored_label(c, match t.estado.as_str() { "listo" => "Impreso", "error" => "Error", "pendiente" => "En espera", "imprimiendo" => "Imprimiendo", _ => "Cancelado" }); } _ => { ui.label(&t.error).on_hover_text(&t.error); } } });
        if let Some(k) = r { self.cola.sel = Some(self.cola.v[k].id) }
    }
}
