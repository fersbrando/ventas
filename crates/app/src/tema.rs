//! Los cinco temas, los cinco trazos de ícono y los controles comunes.
use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, RichText, Stroke, Ui, Vec2, vec2};
use ventas_nucleo::{config::{Config, Paleta, Tema}, formatos};

pub const TRAZOS: [(&str, &[u8]); 5] = [("Fino", include_bytes!("../fuentes/Phosphor-Thin.ttf")), ("Liviano", include_bytes!("../fuentes/Phosphor-Light.ttf")), ("Normal", include_bytes!("../fuentes/Phosphor-Regular.ttf")), ("Grueso", include_bytes!("../fuentes/Phosphor-Bold.ttf")), ("Relleno", include_bytes!("../fuentes/Phosphor-Fill.ttf"))];
fn c(x: [u8; 3]) -> Color32 { Color32::from_rgb(x[0], x[1], x[2]) }
pub fn mezcla(a: Color32, b: Color32, k: f32) -> Color32 { let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * k) as u8; Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b())) }
fn claridad(x: [u8; 3]) -> f32 { (x[0] as f32 * 0.3 + x[1] as f32 * 0.59 + x[2] as f32 * 0.11) / 255. }
pub fn sobre(x: Color32) -> Color32 { if claridad([x.r(), x.g(), x.b()]) > 0.58 { Color32::from_rgb(20, 24, 28) } else { Color32::WHITE } }

pub fn paleta(cfg: &Config) -> Paleta {
    let p = |fondo, panel, texto, borde| Paleta { fondo, panel, texto, borde, acento: formatos::acento(cfg) };
    let mut p = match cfg.tema {
        Tema::Claro => p([243, 245, 247], [255, 255, 255], [29, 37, 44], [211, 218, 224]),
        Tema::MedioClaro => p([214, 220, 225], [231, 235, 238], [30, 38, 45], [176, 186, 194]),
        Tema::MedioOscuro => p([55, 65, 74], [68, 79, 89], [240, 243, 245], [98, 112, 124]),
        Tema::Oscuro => p([18, 23, 27], [28, 35, 40], [230, 235, 238], [52, 63, 71]),
        Tema::Personalizado => return cfg.paleta.clone(),
    };
    // Sobre fondo oscuro el color del negocio se aclara para que se siga leyendo.
    if claridad(p.fondo) < 0.4 && claridad(p.acento) < 0.55 { let a = mezcla(c(p.acento), Color32::WHITE, 0.38); p.acento = [a.r(), a.g(), a.b()] }
    p
}
pub fn letras(ctx: &egui::Context, trazo: usize) {
    let mut f = FontDefinitions::default();
    f.font_data.insert("iconos".into(), FontData::from_static(TRAZOS[trazo.min(4)].1).tweak(egui::FontTweak { scale: 1.18, y_offset_factor: 0.12, ..Default::default() }).into());
    f.families.get_mut(&FontFamily::Proportional).unwrap().insert(1, "iconos".into());
    ctx.set_fonts(f);
}
pub fn aplicar(ctx: &egui::Context, cfg: &Config) {
    let p = paleta(cfg);
    let (fondo, panel, texto, acento, borde) = (c(p.fondo), c(p.panel), c(p.texto), c(p.acento), c(p.borde));
    let oscuro = claridad(p.fondo) < 0.5;
    let mut v = if oscuro { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = fondo; v.window_fill = panel; v.override_text_color = Some(texto);
    v.extreme_bg_color = if oscuro { mezcla(fondo, Color32::BLACK, 0.25) } else { mezcla(panel, Color32::WHITE, 0.7) };
    v.faint_bg_color = mezcla(panel, texto, 0.035);
    v.selection.bg_fill = mezcla(panel, acento, 0.38); v.selection.stroke = Stroke::new(1., texto);
    v.hyperlink_color = acento; v.window_stroke = Stroke::new(1., borde);
    v.window_corner_radius = CornerRadius::same(12); v.menu_corner_radius = CornerRadius::same(8);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1., borde);
    for (w, k) in [(&mut v.widgets.noninteractive, 0.), (&mut v.widgets.inactive, 0.07), (&mut v.widgets.hovered, 0.13), (&mut v.widgets.active, 0.2), (&mut v.widgets.open, 0.1)] {
        w.bg_fill = mezcla(panel, texto, k); w.weak_bg_fill = w.bg_fill; w.fg_stroke = Stroke::new(1.2, texto); w.corner_radius = CornerRadius::same(7);
    }
    v.widgets.inactive.bg_stroke = Stroke::new(1., mezcla(borde, panel, 0.35)); v.widgets.hovered.bg_stroke = Stroke::new(1., acento);
    let zoom = cfg.escala.clamp(0.7, 2.);
    ctx.set_theme(if oscuro { egui::Theme::Dark } else { egui::Theme::Light });
    ctx.all_styles_mut(|s| {
        s.visuals = v.clone();
        s.spacing.button_padding = vec2(10., 6.); s.spacing.item_spacing = vec2(8., 7.); s.spacing.interact_size.y = 31.; s.spacing.scroll.floating = false; s.spacing.scroll.bar_width = 9.;
        for (e, f) in s.text_styles.iter_mut() { f.size = match e { egui::TextStyle::Heading => 21., egui::TextStyle::Small => 11.5, _ => 14.5 } }
    });
    ctx.set_zoom_factor(zoom);
}
pub fn acento(ui: &Ui) -> Color32 { ui.visuals().hyperlink_color }
pub fn peligro(ui: &Ui) -> Color32 { if ui.visuals().dark_mode { Color32::from_rgb(242, 128, 116) } else { Color32::from_rgb(178, 38, 30) } }
pub fn bien(ui: &Ui) -> Color32 { if ui.visuals().dark_mode { Color32::from_rgb(120, 204, 146) } else { Color32::from_rgb(24, 122, 66) } }
pub fn suave(ui: &Ui) -> Color32 { mezcla(ui.visuals().text_color(), ui.visuals().panel_fill, 0.36) }

pub fn principal(ui: &Ui, icono: &str, t: &str) -> egui::Button<'static> { let a = acento(ui); egui::Button::new(RichText::new(format!("{icono}  {t}")).color(sobre(a)).strong()).fill(a) }
pub fn boton(icono: &str, t: &str) -> egui::Button<'static> { egui::Button::new(if t.is_empty() { icono.to_string() } else { format!("{icono}  {t}") }) }
pub fn tarjeta<R>(ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> R { egui::Frame::new().fill(ui.visuals().window_fill).stroke(ui.visuals().widgets.noninteractive.bg_stroke).corner_radius(10).inner_margin(12).show(ui, f).inner }
pub fn titulo(ui: &mut Ui, icono: &str, t: &str) { ui.label(RichText::new(format!("{icono}  {t}")).heading().strong()); }
pub fn nota(ui: &mut Ui, t: &str) { let c = suave(ui); ui.label(RichText::new(t).small().color(c)); }
pub fn campo(ui: &mut Ui, t: &str, v: &mut String) -> egui::Response { campo_ancho(ui, t, v, 220.) }
pub fn campo_ancho(ui: &mut Ui, t: &str, v: &mut String, w: f32) -> egui::Response {
    ui.vertical(|ui| { ui.spacing_mut().item_spacing.y = 3.; nota(ui, t); let w = w.min(ui.available_width().max(60.)); ui.add(egui::TextEdit::singleline(v).desired_width(w - 8.).margin(vec2(8., 6.))) }).inner
}
pub fn secreto(ui: &mut Ui, t: &str, v: &mut String) -> egui::Response { ui.vertical(|ui| { ui.spacing_mut().item_spacing.y = 3.; nota(ui, t); ui.add(egui::TextEdit::singleline(v).password(true).desired_width(212.).margin(vec2(8., 6.))) }).inner }
pub fn elegir<T: PartialEq + Clone>(ui: &mut Ui, id: &str, t: &str, v: &mut T, op: &[(T, String)]) -> bool {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 3.; if !t.is_empty() { nota(ui, t); }
        let a = v.clone();
        egui::ComboBox::from_id_salt(id).width(170.).height(320.).selected_text(op.iter().find(|x| x.0 == a).map_or("—", |x| &x.1)).show_ui(ui, |ui| for (k, n) in op { ui.selectable_value(v, k.clone(), n); });
        a != *v
    }).inner
}
/// Tabla con encabezado: (título, ancho —0 ocupa lo que sobra—, a la derecha). Devuelve la fila tocada.
pub fn tabla(ui: &mut Ui, id: &str, cs: &[(&str, f32, bool)], n: usize, marcada: Option<usize>, mut celda: impl FnMut(&mut Ui, usize, usize)) -> Option<usize> {
    use egui_extras::{Column, TableBuilder};
    let min: f32 = cs.iter().map(|c| if c.1 == 0. { 190. } else { c.1 + 8. }).sum::<f32>() + 14.;
    let mut r = None;
    egui::ScrollArea::horizontal().id_salt((id, "h")).show(ui, |ui| {
        ui.set_width(ui.available_width().max(min));
        let alto = ui.available_height().max(140.);
        let der = |d: bool| if d { egui::Layout::right_to_left(egui::Align::Center) } else { egui::Layout::left_to_right(egui::Align::Center) };
        let mut t = TableBuilder::new(ui).id_salt(id).striped(true).sense(egui::Sense::click()).max_scroll_height(alto).min_scrolled_height(100.).auto_shrink([false, true]);
        for c in cs { t = t.column(if c.1 == 0. { Column::remainder().at_least(150.).clip(true) } else { Column::exact(c.1).clip(true) }) }
        t.header(26., |mut h| for c in cs { h.col(|ui| { ui.with_layout(der(c.2), |ui| { let k = suave(ui); ui.label(RichText::new(c.0).small().strong().color(k)); }); }); })
            .body(|b| b.rows(32., n, |mut f| {
                let i = f.index(); f.set_selected(marcada == Some(i));
                for (k, c) in cs.iter().enumerate() { f.col(|ui| { ui.with_layout(der(c.2), |ui| { ui.style_mut().interaction.selectable_labels = false; ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate); celda(ui, i, k) }); }); }
                if f.response().clicked() { r = Some(i) }
            }));
    });
    r
}
pub fn grande(ui: &mut Ui, t: &str, tam: f32) { ui.label(RichText::new(t).size(tam).strong()); }
pub fn icono_grande(ui: &mut Ui, icono: &str, t: &str, tam: Vec2, activo: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(tam, egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, activo, t));
    let a = acento(ui);
    if activo { ui.painter().rect_filled(r.shrink(3.), 9., a); } else if resp.hovered() || resp.has_focus() { ui.painter().rect_filled(r.shrink(3.), 9., mezcla(ui.visuals().panel_fill, a, 0.18)); }
    let k = if activo { sobre(a) } else { ui.visuals().text_color() };
    ui.painter().text(r.center() - vec2(0., 8.), egui::Align2::CENTER_CENTER, icono, egui::FontId::proportional(23.), k);
    ui.painter().text(r.center() + vec2(0., 15.), egui::Align2::CENTER_CENTER, t, egui::FontId::proportional(11.), k);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}
