pub mod ajustes;
pub mod caja;
pub mod cola;
pub mod compras;
pub mod comprobantes;
pub mod importar;
pub mod informes;
pub mod inicio;
pub mod inventario;
pub mod personas;
pub mod vender;
use crate::app::App;
use eframe::egui::{self, Id, Ui};

impl App {
    pub fn dialogos(&mut self, ctx: &egui::Context) {
        self.dialogos_vender(ctx); self.dialogos_inventario(ctx); self.dialogos_comprobantes(ctx); self.dialogos_caja(ctx); self.dialogos_personas(ctx); self.dialogos_ajustes(ctx);
    }
}
/// Ventana modal del ancho pedido. Devuelve false si se cerró tocando afuera o con Escape.
pub fn modal(ctx: &egui::Context, id: &str, ancho: f32, f: impl FnOnce(&mut Ui)) -> bool {
    let a = ctx.content_rect();
    let m = egui::Modal::new(Id::unique(id)).show(ctx, |ui| { ui.set_width(ancho.min(a.width() - 44.)); egui::ScrollArea::vertical().max_height(a.height() - 60.).show(ui, f) });
    !m.should_close()
}
pub fn intro(ui: &Ui, r: &egui::Response) -> bool { r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) }
