//! Punto de venta.
use super::{intro, modal};
use crate::{app::{App, Fin, Vista}, equipo, iconos as i, tema::*};
use eframe::egui::{self, Align, Color32, Key, Layout, RichText, Ui, vec2};
use std::time::{Duration, Instant};
use ventas_nucleo::{catalogo::{Filtro, Persona, Producto}, config::Clase, mp, util::{self, cant, leer_cant, leer_plata, pesos, plata}, ventas::{Item, Nuevo, Pago, Tipo}};

#[derive(Default)]
pub struct Vender {
    pub texto: String, categoria: String, favoritos: bool, res: Vec<Producto>, clave: (String, String, bool, u64),
    pub carrito: Vec<Item>, pub persona: Option<Persona>, descuento: String, nota: String, pub enfocar: bool, ver_carrito: bool, mayorista: bool,
    pub cobro: Option<Cobro>, editar: Option<Editar>, elegir: Option<(String, Destino)>, ver_pausadas: bool, ultima: Option<(i64, i64, i64)>,
}
struct Editar { k: usize, cantidad: String, precio: String, descuento: String, foco: bool }
#[derive(Clone, Copy, PartialEq)] enum Destino { Venta, Compra }
pub struct Cobro { base: i64, pagos: Vec<(usize, String)>, recibido: String, factura: bool, hoja: u8, copias: u8, espera: Option<Espera>, foco: bool }
struct Espera { pausada: i64, orden: Option<mp::Orden>, nuevo: Nuevo, ultimo: Instant, ocupado: bool, monto: i64 }

pub fn icono_medio(c: Clase) -> &'static str { match c { Clase::Efectivo => i::EFECTIVO, Clase::Tarjeta => i::TARJETA, Clase::Transferencia => i::BANCO, Clase::MercadoPago => i::QR, Clase::Cuenta => i::CUENTA, Clase::Otro => i::RECIBO } }

impl App {
    fn bruto(&self) -> i64 { self.vender.carrito.iter().map(Item::total).sum() }
    /// Descuento escrito como «10%» o como importe.
    fn desc(&self) -> i64 {
        let t = self.vender.descuento.trim(); let b = self.bruto();
        let d = match t.strip_suffix('%') { Some(p) => util::porc(b, util::numero(p, 100, true).unwrap_or(0)), None => leer_plata(t).unwrap_or(0) };
        d.clamp(0, b)
    }
    pub fn escanear(&mut self, c: &str) {
        // «3*código» carga tres.
        let (q, cod) = match c.split_once('*') { Some((q, r)) if leer_cant(q).is_some_and(|q| q > 0) => (leer_cant(q).unwrap(), r.trim()), _ => (1000, c.trim()) };
        let r = self.s().escanear(cod);
        match self.ver(r) { Some(Some((p, n))) => { self.agregar(&p, util::divr(n as i128 * q as i128, 1000)); self.vender.texto.clear() } Some(None) => self.error(format!("No hay ningún producto con el código «{cod}»")), None => {} }
    }
    fn agregar(&mut self, p: &Producto, q: i64) {
        let mut it = Item::de(p, q);
        if self.vender.mayorista && p.precio2 > 0 { it.precio = p.precio2 }
        let v = &mut self.vender;
        if let Some(x) = v.carrito.iter_mut().find(|x| x.producto_id == it.producto_id && x.precio == it.precio && x.descuento == 0) { x.cantidad += q } else { v.carrito.push(it) }
        v.ultima = None;
        if p.controla && p.stock < v.carrito.iter().filter(|x| x.producto_id == Some(p.id)).map(|x| x.cantidad).sum::<i64>() && !self.cfg.vender_sin_stock { self.error(format!("De «{}» quedan {} {}", p.nombre, cant(p.stock), p.unidad)) }
    }
    /// Tocar un producto: los que se venden por peso o medida piden la cantidad.
    fn tocar(&mut self, p: &Producto) {
        self.agregar(p, 1000);
        if matches!(p.unidad.as_str(), "kg" | "m" | "l") && let Some(k) = self.vender.carrito.iter().rposition(|x| x.producto_id == Some(p.id)) { self.abrir_editor(k) }
        self.vender.enfocar = true;
    }
    fn abrir_editor(&mut self, k: usize) { let x = &self.vender.carrito[k]; self.vender.editar = Some(Editar { k, cantidad: cant(x.cantidad), precio: plata(x.precio), descuento: if x.descuento > 0 { plata(x.descuento) } else { String::new() }, foco: true }) }
    fn nuevo(&self, tipo: Tipo) -> Nuevo { Nuevo { tipo, persona: self.vender.persona.clone(), items: self.vender.carrito.clone(), ajuste: -self.desc(), nota: self.vender.nota.clone(), mueve_stock: true, ..Default::default() } }
    fn vaciar(&mut self) { let v = &mut self.vender; v.carrito.clear(); v.persona = None; v.descuento.clear(); v.nota.clear(); v.cobro = None; v.ver_carrito = false; v.enfocar = true; self.cambio += 1 }

    pub fn ver_vender(&mut self, ui: &mut Ui, angosto: bool) {
        let sin_dialogo = self.vender.cobro.is_none() && self.vender.editar.is_none() && self.vender.elegir.is_none() && self.previa.is_none();
        if sin_dialogo {
            let k = |x| ui.input(|i| i.key_pressed(x));
            if k(Key::F2) { self.vender.enfocar = true }
            if k(Key::F4) { self.abrir_cobro() }
            if k(Key::F6) { self.pausar_venta() }
            if k(Key::F8) { self.vender.elegir = Some((String::new(), Destino::Venta)) }
            if k(Key::F9) { self.abrir_cajon() }
        }
        if self.s().sesion().ok().flatten().is_none() {
            egui::Frame::new().fill(mezcla(ui.visuals().panel_fill, Color32::from_rgb(214, 140, 20), 0.3)).corner_radius(8).inner_margin(8).show(ui, |ui| ui.horizontal_wrapped(|ui| { ui.label(format!("{}  La caja está cerrada: para cobrar hay que abrirla.", i::AVISO)); if self.puede("caja") && ui.button("Ir a Caja").clicked() { self.vista = Vista::Caja } }));
        }
        if angosto {
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 8.) / 2.;
                let n = self.vender.carrito.len();
                if ui.add_sized([w, 36.], boton(i::MOSAICO, "Productos").selected(!self.vender.ver_carrito)).clicked() { self.vender.ver_carrito = false }
                if ui.add_sized([w, 36.], boton(i::CARRITO, &format!("Venta ({n}) {}", pesos(self.bruto() - self.desc()))).selected(self.vender.ver_carrito)).clicked() { self.vender.ver_carrito = true }
            });
            if self.vender.ver_carrito { self.carrito(ui) } else { self.productos(ui) }
        } else {
            let w = (ui.available_width() * 0.4).clamp(330., 470.);
            egui::Panel::right("venta").resizable(false).exact_size(w).show_separator_line(false).frame(egui::Frame::new().inner_margin(egui::Margin { left: 12, ..Default::default() })).show(ui, |ui| self.carrito(ui));
            self.productos(ui);
        }
    }
    fn productos(&mut self, ui: &mut Ui) {
        let mut elegido = None;
        ui.horizontal(|ui| {
            let extra = if equipo::hay_camara() { 92. } else { 46. };
            let r = ui.add(egui::TextEdit::singleline(&mut self.vender.texto).hint_text(format!("{}  Buscar o leer código (F2)", i::BUSCAR)).desired_width((ui.available_width() - extra).max(90.)).margin(vec2(10., 9.)));
            if std::mem::take(&mut self.vender.enfocar) && !self.tactil { r.request_focus() }
            // El lector de códigos escribe como un teclado y termina con Enter.
            if intro(ui, &r) && !self.vender.texto.trim().is_empty() {
                let t = self.vender.texto.trim().to_string();
                let cod = t.split_once('*').map_or(t.as_str(), |x| x.1).trim();
                let es = self.s().escanear(cod).ok().flatten().is_some();
                let v = if es { vec![] } else { self.s().buscar(&Filtro { texto: t.clone(), limite: 2, ..Default::default() }).unwrap_or_default() };
                if es || v.is_empty() { self.escanear(&t); self.vender.texto.clear() } else if v.len() == 1 { elegido = Some(v[0].clone()); self.vender.texto.clear() }
                self.vender.enfocar = true; r.request_focus();
            }
            if equipo::hay_camara() && ui.add(boton(i::CAMARA, "")).on_hover_text("Leer con la cámara").clicked() { equipo::escanear(); }
            let m = self.cfg.mosaicos;
            if ui.add(boton(if m { i::LISTA } else { i::MOSAICO }, "")).on_hover_text("Lista o mosaicos").clicked() { self.cfg.mosaicos = !m }
        });
        let cats = self.s().distintos("categoria").unwrap_or_default();
        egui::ScrollArea::horizontal().id_salt("cats").show(ui, |ui| ui.horizontal(|ui| {
            let v = &mut self.vender;
            if ui.selectable_label(v.categoria.is_empty() && !v.favoritos, "Todo").clicked() { v.categoria.clear(); v.favoritos = false }
            if ui.selectable_label(v.favoritos, format!("{} Favoritos", i::FAVORITO)).clicked() { v.favoritos = !v.favoritos; v.categoria.clear() }
            for c in &cats { if ui.selectable_label(v.categoria == *c, c).clicked() { v.favoritos = false; v.categoria = c.clone() } }
        }));
        let clave = (self.vender.texto.clone(), self.vender.categoria.clone(), self.vender.favoritos, self.cambio);
        if clave != self.vender.clave {
            let r = self.s().buscar(&Filtro { texto: clave.0.clone(), categoria: clave.1.clone(), favoritos: clave.2, limite: 200, ..Default::default() });
            self.vender.res = self.ver(r).unwrap_or_default(); self.vender.clave = clave;
        }
        if self.vender.res.is_empty() { ui.add_space(30.); ui.vertical_centered(|ui| if self.vender.texto.is_empty() { ui.label("Todavía no hay productos acá."); if self.puede("productos") && ui.add(principal(ui, i::MAS, "Cargar productos")).clicked() { self.vista = Vista::Inventario } } else { ui.label("No se encontró nada con esa búsqueda."); }); }
        let may = self.vender.mayorista;
        let precio = |p: &Producto| if may && p.precio2 > 0 { p.precio2 } else { p.precio };
        if self.cfg.mosaicos {
            egui::ScrollArea::vertical().id_salt("mos").auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(8., 8.);
                let n = (ui.available_width() / 158.).floor().max(2.); let w = (ui.available_width() - 8. * (n - 1.) - 2.) / n;
                ui.horizontal_wrapped(|ui| for p in &self.vender.res {
                    let (r, resp) = ui.allocate_exact_size(vec2(w, 82.), egui::Sense::click());
                    if !ui.is_rect_visible(r) { continue }
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, p.titulo()));
                    let v = ui.visuals(); let k = if resp.hovered() || resp.has_focus() { acento(ui) } else { v.widgets.noninteractive.bg_stroke.color };
                    let g = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
                    g.rect(r.shrink(0.5), 9., v.window_fill, egui::Stroke::new(1., k), egui::StrokeKind::Inside);
                    let mut j = egui::text::LayoutJob::simple(p.titulo(), egui::FontId::proportional(13.5), v.text_color(), w - 20.); j.wrap.max_rows = 2;
                    let t = ui.painter().layout_job(j); g.galley(r.min + vec2(10., 8.), t, v.text_color());
                    g.text(r.left_bottom() + vec2(10., -9.), egui::Align2::LEFT_BOTTOM, pesos(precio(p)), egui::FontId::proportional(15.5), acento(ui));
                    if p.controla { let c = if p.stock <= p.minimo { peligro(ui) } else { suave(ui) }; g.text(r.right_bottom() + vec2(-9., -10.), egui::Align2::RIGHT_BOTTOM, format!("{} {}", cant(p.stock), p.unidad), egui::FontId::proportional(11.), c); }
                    if resp.clicked() { elegido = Some(p.clone()) }
                });
            });
        } else {
            let v = &self.vender.res;
            if let Some(k) = tabla(ui, "lista-v", &[("Producto", 0., false), ("Stock", 80., true), ("Precio", 110., true)], v.len(), None, |ui, f, c| { let p = &v[f]; match c { 0 => { ui.label(p.titulo()); } 1 => { ui.label(format!("{} {}", cant(p.stock), p.unidad)); } _ => { ui.strong(plata(precio(p))); } } }) { elegido = Some(v[k].clone()) }
        }
        if let Some(p) = elegido { self.tocar(&p) }
    }
    fn carrito(&mut self, ui: &mut Ui) {
        egui::Frame::new().fill(ui.visuals().window_fill).stroke(ui.visuals().widgets.noninteractive.bg_stroke).corner_radius(12).inner_margin(12).show(ui, |ui| {
            ui.set_min_height(ui.available_height());
            ui.horizontal(|ui| {
                let n = self.vender.persona.as_ref().map_or("Consumidor final".to_string(), |p| p.nombre.clone());
                if ui.add(boton(i::USUARIO, &n).truncate()).on_hover_text("Elegir cliente (F8)").clicked() { self.vender.elegir = Some((String::new(), Destino::Venta)) }
                if self.vender.persona.is_some() && ui.add(boton(i::CERRAR, "")).on_hover_text("Quitar cliente").clicked() { self.vender.persona = None }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.menu_button(i::LISTA, |ui| {
                        ui.set_min_width(200.);
                        if ui.add(boton(i::PAUSA, "Dejar en espera (F6)")).clicked() { self.pausar_venta(); ui.close() }
                        if ui.add(boton(i::SEGUIR, "Ventas en espera")).clicked() { self.vender.ver_pausadas = true; ui.close() }
                        if ui.add(boton(i::PRESUPUESTO, "Guardar presupuesto")).clicked() { self.documento(Tipo::Presupuesto); ui.close() }
                        if ui.add(boton(i::COMPRAS, "Emitir remito")).clicked() { self.documento(Tipo::Remito); ui.close() }
                        if ui.add(boton(i::EFECTIVO, "Abrir cajón (F9)")).clicked() { self.abrir_cajon(); ui.close() }
                        if self.cfg.campos.precio2 { let mut m = self.vender.mayorista; if ui.checkbox(&mut m, "Precios mayoristas").changed() { self.vender.mayorista = m } }
                        if ui.add(boton(i::BORRAR, "Vaciar venta")).clicked() { self.vaciar(); ui.close() }
                    });
                });
            });
            ui.separator();
            let alto = (ui.available_height() - 172.).max(80.);
            let mut acc: Option<(usize, i64)> = None; let mut abrir = None;
            egui::ScrollArea::vertical().id_salt("car").max_height(alto).min_scrolled_height(alto).auto_shrink(false).stick_to_bottom(true).show(ui, |ui| {
                if self.vender.carrito.is_empty() { ui.vertical_centered(|ui| {
                    ui.add_space(24.);
                    if let Some((id, total, vuelto)) = self.vender.ultima {
                        ui.label(RichText::new(i::SI).size(40.).color(bien(ui))); ui.label(format!("Última venta: {}", pesos(total)));
                        if vuelto > 0 { grande(ui, &format!("Vuelto {}", pesos(vuelto)), 27.); }
                        if ui.add(boton(i::VER, "Ver comprobante")).clicked() { let r = self.s().contenido_comprobante(id, false); self.previsualizar(r) }
                    } else { let c = suave(ui); ui.label(RichText::new(i::BARRAS).size(46.).color(c)); ui.label(RichText::new("Leé un código o tocá un producto").color(c)); }
                }); }
                for (k, x) in self.vender.carrito.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let w = ui.available_width();
                        let r = ui.allocate_ui_with_layout(vec2((w - 226.).max(70.), 38.), Layout::top_down(Align::Min), |ui| { ui.spacing_mut().item_spacing.y = 0.; let a = ui.add(egui::Label::new(&x.nombre).truncate().sense(egui::Sense::click())); nota(ui, &if x.descuento > 0 { format!("{} − {}", pesos(x.precio), plata(x.descuento)) } else { pesos(x.precio) }); a }).inner;
                        if r.on_hover_text("Editar").clicked() { abrir = Some(k) }
                        if ui.add_sized([28., 30.], egui::Button::new(i::MENOS)).clicked() { acc = Some((k, -1000)) }
                        if ui.add_sized([50., 30.], egui::Button::new(cant(x.cantidad)).frame(false)).on_hover_text("Cambiar cantidad").clicked() { abrir = Some(k) }
                        if ui.add_sized([28., 30.], egui::Button::new(i::MAS)).clicked() { acc = Some((k, 1000)) }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| { ui.strong(plata(x.total())); });
                    });
                }
            });
            if let Some(k) = abrir { self.abrir_editor(k) }
            if let Some((k, d)) = acc { let x = &mut self.vender.carrito[k]; x.cantidad += d; if x.cantidad <= 0 { self.vender.carrito.remove(k); } }
            ui.separator();
            ui.horizontal(|ui| {
                ui.label("Descuento");
                let p = self.puede("descuento"); if !p { self.vender.descuento.clear() }
                ui.add_enabled(p, egui::TextEdit::singleline(&mut self.vender.descuento).hint_text("10% o 500").desired_width(90.));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| { if self.desc() > 0 { ui.label(format!("− {}", plata(self.desc()))); } });
            });
            ui.horizontal(|ui| { ui.label("Nota"); ui.add(egui::TextEdit::singleline(&mut self.vender.nota).desired_width(ui.available_width() - 10.)); });
            ui.horizontal(|ui| { grande(ui, "Total", 18.); ui.with_layout(Layout::right_to_left(Align::Center), |ui| grande(ui, &pesos(self.bruto() - self.desc()), 27.)); });
            let b = principal(ui, i::EFECTIVO, "Cobrar  (F4)").min_size(vec2(ui.available_width(), 44.));
            if ui.add_enabled(!self.vender.carrito.is_empty(), b).clicked() { self.abrir_cobro() }
        });
    }
    fn abrir_cajon(&mut self) { let r = self.s().encolar("Apertura de cajón", &ventas_nucleo::impresion::Contenido::Cajon, 1, None).and_then(|_| self.s().auditar("Apertura de cajón", "Manual")); self.ver(r); }
    fn pausar_venta(&mut self) {
        if self.vender.carrito.is_empty() { self.vender.ver_pausadas = true; return }
        let n = self.vender.persona.as_ref().map_or_else(|| format!("{} productos · {}", self.vender.carrito.len(), pesos(self.bruto())), |p| p.nombre.clone());
        let r = self.s().pausar(&n, &self.nuevo(Tipo::Venta)); if self.ver(r).is_some() { self.vaciar(); self.avisar("Venta en espera") }
    }
    fn documento(&mut self, t: Tipo) {
        let r = self.s().emitir(&self.nuevo(t)).and_then(|id| self.s().contenido_comprobante(id, true));
        if let Some(c) = self.ver(r) { self.vaciar(); self.previsualizar(Ok(c)) }
    }
    fn abrir_cobro(&mut self) {
        if self.vender.carrito.is_empty() { return }
        if self.s().sesion().ok().flatten().is_none() { return self.error("La caja está cerrada: abrila para poder cobrar") }
        let base = self.bruto() - self.desc();
        let m = self.cfg.medios.iter().position(|m| m.activo).unwrap_or(0);
        self.vender.cobro = Some(Cobro { base, pagos: vec![(m, plata(base))], recibido: String::new(), factura: self.cfg.arca.activo && self.cfg.arca.siempre, hoja: self.cfg.ticket.automatico as u8, copias: self.cfg.ticket.copias.max(1), espera: None, foco: true });
    }
    fn registrar(&mut self, n: &Nuevo, pausada: Option<i64>, vuelto: i64, factura: bool, hoja: u8, copias: u8) {
        let r = match pausada { Some(p) => self.s().emitir_pausada(p, n), None => self.s().emitir(n) };
        let Some(id) = self.ver(r) else { return };
        let total = n.pagos.iter().map(|p| p.monto).sum();
        self.vaciar(); self.vender.ultima = Some((id, total, vuelto));
        if n.pagos.iter().any(|p| p.clase == Clase::Efectivo && p.monto > 0) && self.cfg.termica.cajon { let r = self.s().encolar("Cajón", &ventas_nucleo::impresion::Contenido::Cajon, 1, None); self.ver(r); }
        if factura { self.facturar(id, hoja, copias) } else if hoja > 0 { let r = self.s().imprimir_comprobante(id, hoja == 2, copias); self.ver(r); }
    }
    /// Pide el CAE en segundo plano y después imprime.
    pub fn facturar(&mut self, id: i64, hoja: u8, copias: u8) {
        self.avisar("Pidiendo la autorización de ARCA…");
        self.tarea("ARCA", move |s| {
            let r = s.facturar(id);
            Ok(Box::new(move |a: &mut App| { a.cambio += 1; match r {
                Ok(c) => { a.avisar(format!("{} autorizada", c.titulo())); if hoja > 0 { let r = a.s().imprimir_comprobante(id, hoja == 2, copias); a.ver(r); } }
                Err(e) => a.error(format!("La operación quedó registrada, pero sin factura. {e} Podés reintentar desde Comprobantes.")),
            } }) as Fin)
        });
    }
    pub fn elegir_proveedor(&mut self) { self.vender.elegir = Some((String::new(), Destino::Compra)) }
    fn retomar(&mut self, id: i64) {
        let r = self.s().retomar(id);
        let Some(n) = self.ver(r) else { return };
        // Un cobro con QR que quedó a medias: antes que nada, ver si se pagó.
        if let Some(p) = n.pagos.iter().find(|p| p.clase == Clase::MercadoPago && p.referencia.starts_with("ORD")) {
            let (o, t) = (p.referencia.clone(), self.cfg.mp.token.clone());
            let r = self.s().pausar("Cobro con QR sin confirmar", &n); let Some(nid) = self.ver(r) else { return };
            self.avisar("Consultando el cobro en Mercado Pago…");
            self.tarea("Mercado Pago", move |_| { let mut o = mp::consultar(&t, &o)?; if o.estado == "created" { o = mp::cancelar(&t, &o.id)? } Ok(Box::new(move |a: &mut App| {
                if o.estado == "processed" { a.registrar(&n, Some(nid), 0, false, 1, 1); a.avisar("Ese cobro estaba pagado: la venta quedó registrada") }
                else { let r = a.s().quitar_pausada(nid); a.ver(r); a.cargar(n); a.avisar("Ese cobro no se había pagado: la venta volvió a la pantalla") }
            }) as Fin) });
            return;
        }
        self.cargar(n);
    }
    pub fn cargar(&mut self, n: Nuevo) {
        let b: i64 = n.items.iter().map(Item::total).sum();
        let d = b - n.pagos.iter().map(|p| p.monto).sum::<i64>();
        self.vender.descuento = if n.pagos.is_empty() && n.ajuste < 0 { plata(-n.ajuste) } else if !n.pagos.is_empty() && d > 0 { plata(d) } else { String::new() };
        self.vender.carrito = n.items; self.vender.persona = n.persona; self.vender.nota = n.nota; self.vender.ver_pausadas = false; self.vista = Vista::Vender;
    }
    fn iniciar_qr(&mut self, n: Nuevo, monto: i64) {
        let r = self.s().pausar("Cobro con QR sin confirmar", &n).and_then(|id| Ok((id, mp::referencia()?)));
        let Some((id, rf)) = self.ver(r) else { return };
        if let Some(c) = &mut self.vender.cobro { c.espera = Some(Espera { pausada: id, orden: None, nuevo: n, ultimo: Instant::now(), ocupado: true, monto }) }
        let (t, k, d) = (self.cfg.mp.token.clone(), self.cfg.mp.caja.clone(), format!("Compra en {}", self.cfg.negocio.nombre));
        self.tarea("Mercado Pago", move |s| {
            let r = mp::crear(&t, &k, monto, &d, &rf);
            if r.is_err() { s.quitar_pausada(id)?; }
            Ok(Box::new(move |a: &mut App| match r {
                Err(e) => { if let Some(c) = &mut a.vender.cobro { c.espera = None } a.error(e) }
                Ok(o) => {
                    let mut g = None;
                    if let Some(e) = a.vender.cobro.as_mut().and_then(|c| c.espera.as_mut()).filter(|e| e.pausada == id) { for p in e.nuevo.pagos.iter_mut().filter(|p| p.clase == Clase::MercadoPago) { p.referencia = o.id.clone() } e.orden = Some(o); e.ocupado = false; g = Some(e.nuevo.clone()) }
                    if let Some(n) = g { let r = a.s().cambiar_pausada(id, &n); a.ver(r); }
                }
            }) as Fin)
        });
    }
    fn seguir_qr(&mut self, cancelar: bool) {
        let t = self.cfg.mp.token.clone();
        let Some(e) = self.vender.cobro.as_mut().and_then(|c| c.espera.as_mut()) else { return };
        let Some(o) = e.orden.clone() else { return };
        if e.ocupado || (!cancelar && e.ultimo.elapsed() < Duration::from_millis(2500)) { return }
        e.ocupado = true;
        self.tarea("Mercado Pago", move |_| {
            let r = if cancelar { mp::cancelar(&t, &o.id) } else { mp::consultar(&t, &o.id) };
            Ok(Box::new(move |a: &mut App| {
                let Some(c) = a.vender.cobro.as_mut() else { return };
                let (fa, ho, co) = (c.factura, c.hoja, c.copias);
                let Some(e) = c.espera.as_mut() else { return };
                e.ocupado = false; e.ultimo = Instant::now();
                match r {
                    Ok(o) if o.estado == "processed" => { let (n, p) = (e.nuevo.clone(), e.pausada); a.registrar(&n, Some(p), 0, fa, ho, co); a.avisar("Pago acreditado en Mercado Pago") }
                    Ok(o) if o.estado != "created" => { let p = e.pausada; c.espera = None; let r = a.s().quitar_pausada(p); a.ver(r); a.avisar(if o.estado == "expired" { "El QR venció sin pagarse" } else { "Cobro cancelado" }) }
                    Ok(_) => {}
                    Err(x) => if cancelar { a.error(x) },
                }
            }) as Fin)
        });
    }
    pub fn dialogos_vender(&mut self, ctx: &egui::Context) {
        self.dialogo_cobro(ctx);
        if let Some(mut e) = self.vender.editar.take() && e.k < self.vender.carrito.len() {
            let (p, mut ok, mut quitar) = (self.puede("descuento"), false, false);
            let x = self.vender.carrito[e.k].clone();
            let abierto = modal(ctx, "editar", 340., |ui| {
                ui.strong(&x.nombre);
                let r = campo(ui, &format!("Cantidad ({})", x.unidad), &mut e.cantidad);
                if std::mem::take(&mut e.foco) { r.request_focus(); if let Some(mut s) = egui::TextEdit::load_state(ui.ctx(), r.id) { s.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(e.cantidad.chars().count())))); s.store(ui.ctx(), r.id) } }
                ok |= intro(ui, &r);
                ui.add_enabled_ui(p, |ui| { let r = campo(ui, "Precio", &mut e.precio); ok |= intro(ui, &r); let r = campo(ui, "Descuento en este renglón", &mut e.descuento); ok |= intro(ui, &r); });
                ui.horizontal(|ui| { ok |= ui.add(principal(ui, i::SI, "Aceptar")).clicked(); quitar = ui.add(boton(i::BORRAR, "Quitar")).clicked() });
            });
            if quitar { self.vender.carrito.remove(e.k); self.vender.enfocar = true }
            else if ok {
                let d = if e.descuento.trim().is_empty() { Some(0) } else { leer_plata(&e.descuento) };
                match (leer_cant(&e.cantidad).filter(|q| *q > 0), leer_plata(&e.precio).filter(|q| *q >= 0), d.filter(|d| *d >= 0)) {
                    (Some(q), Some(pr), Some(d)) => { let mut n = x; n.cantidad = q; if p { n.precio = pr; n.descuento = d } if n.total() < 0 { self.error("El descuento supera al importe"); self.vender.editar = Some(e) } else { self.vender.carrito[e.k] = n; self.vender.enfocar = true } }
                    _ => { self.error("Revisá la cantidad, el precio y el descuento"); self.vender.editar = Some(e) }
                }
            } else if abierto { self.vender.editar = Some(e) }
        }
        if let Some((mut t, d)) = self.vender.elegir.take() {
            let mut el = None; let mut nueva = false;
            let tipo = if d == Destino::Compra { "proveedor" } else { "cliente" };
            let r = self.s().personas(tipo, &t); let v = self.ver(r).unwrap_or_default();
            let ab = modal(ctx, "persona", 460., |ui| {
                titulo(ui, i::PERSONAS, if d == Destino::Compra { "Elegir proveedor" } else { "Elegir cliente" });
                let r = ui.add(egui::TextEdit::singleline(&mut t).hint_text("Nombre, documento o teléfono").desired_width(ui.available_width() - 10.)); if ui.memory(|m| m.focused().is_none()) { r.request_focus() }
                egui::ScrollArea::vertical().max_height(300.).show(ui, |ui| for p in &v { if ui.add(egui::Button::new(format!("{}   {}{}", p.nombre, p.doc, if p.saldo != 0 { format!("   saldo {}", pesos(p.saldo)) } else { String::new() })).min_size(vec2(ui.available_width(), 34.)).truncate()).clicked() { el = Some(p.clone()) } });
                nueva = ui.add(boton(i::MAS, "Crear nuevo")).clicked();
            });
            if let Some(p) = el { if d == Destino::Compra { self.compras.persona = Some(p) } else { self.vender.persona = Some(p) } }
            else if nueva { self.pers.editar = Some((Persona { tipo: tipo.into(), nombre: t, ..Default::default() }, String::new(), true)) }
            else if ab { self.vender.elegir = Some((t, d)) }
        }
        if self.vender.ver_pausadas {
            let r = self.s().pausadas(); let v = self.ver(r).unwrap_or_default(); let mut el = None;
            if !modal(ctx, "pausadas", 420., |ui| { titulo(ui, i::PAUSA, "Ventas en espera"); if v.is_empty() { ui.label("No hay ninguna."); } for (id, f, n) in &v { if ui.add(egui::Button::new(format!("{}   {n}", util::fecha_ar(f))).min_size(vec2(ui.available_width(), 36.))).clicked() { el = Some(*id) } } }) { self.vender.ver_pausadas = false }
            if let Some(id) = el { if self.vender.carrito.is_empty() { self.vender.ver_pausadas = false; self.retomar(id) } else { self.error("Primero cobrá o dejá en espera la venta actual") } }
        }
    }
    fn dialogo_cobro(&mut self, ctx: &egui::Context) {
        let Some(mut c) = self.vender.cobro.take() else { return };
        let medios = self.cfg.medios.clone();
        if let Some(e) = &c.espera {
            let (qr, monto, ocup) = (e.orden.as_ref().map(|o| o.qr.clone()), e.monto, e.ocupado); let mut can = false;
            modal(ctx, "cobro-qr", 380., |ui| { ui.vertical_centered(|ui| {
                titulo(ui, i::QR, "Mercado Pago"); grande(ui, &pesos(monto), 30.);
                match &qr { None => { ui.add_space(40.); ui.spinner(); ui.label("Generando el código…"); ui.add_space(40.); } Some(q) => { dibujar_qr(ui, q, 280.); ui.label("Escaneá el código para pagar"); ui.horizontal(|ui| { ui.spinner(); ui.label("Esperando el pago…"); }); } }
                can = ui.add_enabled(qr.is_some() && !ocup, boton(i::CERRAR, "Cancelar cobro")).clicked();
            }); });
            self.vender.cobro = Some(c); self.seguir_qr(can); ctx.request_repaint_after(Duration::from_millis(600)); return;
        }
        let (mut ok, mut quitar) = (false, None);
        let puntos: Vec<i64> = c.pagos.iter().map(|p| leer_plata(&p.1).unwrap_or(0)).collect();
        let resto = c.base - puntos.iter().sum::<i64>();
        let fin: Vec<i64> = c.pagos.iter().zip(&puntos).map(|((m, _), b)| b + util::porc(*b, medios[*m].ajuste)).collect();
        let total: i64 = fin.iter().sum();
        let ef: i64 = c.pagos.iter().zip(&fin).filter(|(p, _)| medios[p.0].clase == Clase::Efectivo).map(|x| x.1).sum();
        let rec = leer_plata(&c.recibido).unwrap_or(0); let vuelto = if rec > 0 { rec - ef } else { 0 };
        let abierto = modal(ctx, "cobro", 560., |ui| {
            ui.horizontal(|ui| { titulo(ui, i::EFECTIVO, "Cobrar"); ui.with_layout(Layout::right_to_left(Align::Center), |ui| grande(ui, &pesos(if resto == 0 { total } else { c.base }), 28.)); });
            nota(ui, "Tocá un medio para pagar todo con él. Con «+» dividís el pago.");
            ui.horizontal_wrapped(|ui| for (k, m) in medios.iter().enumerate().filter(|m| m.1.activo) {
                let sel = c.pagos.iter().any(|p| p.0 == k);
                let t = if m.ajuste == 0 { m.nombre.clone() } else { format!("{} {}{} %", m.nombre, if m.ajuste > 0 { "+" } else { "" }, cant(m.ajuste * 10)) };
                if ui.add(boton(icono_medio(m.clase), &t).selected(sel).min_size(vec2(158., 42.))).clicked() { c.pagos = vec![(k, plata(c.base))]; c.foco = true }
            });
            ui.separator();
            let n = c.pagos.len();
            for (k, (m, v)) in c.pagos.iter_mut().enumerate() { ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt(("medio", k)).width(170.).selected_text(&medios[*m].nombre).show_ui(ui, |ui| for (q, x) in medios.iter().enumerate().filter(|m| m.1.activo) { ui.selectable_value(m, q, &x.nombre); });
                ui.add(egui::TextEdit::singleline(v).desired_width(110.));
                if fin[k] != puntos[k] { nota(ui, &format!("se cobra {}", pesos(fin[k]))); }
                if n > 1 && ui.add(boton(i::BORRAR, "")).clicked() { quitar = Some(k) }
            }); }
            ui.horizontal(|ui| {
                if ui.add(boton(i::MAS, "Otro medio")).clicked() { let k = (0..medios.len()).find(|k| medios[*k].activo && !c.pagos.iter().any(|p| p.0 == *k)).unwrap_or(0); c.pagos.push((k, plata(resto.max(0)))) }
                if resto != 0 { ui.colored_label(peligro(ui), if resto > 0 { format!("Faltan {}", pesos(resto)) } else { format!("Sobran {}", pesos(-resto)) }); }
            });
            if ef > 0 { ui.horizontal(|ui| {
                let r = campo_ancho(ui, "Paga con (efectivo)", &mut c.recibido, 150.); if std::mem::take(&mut c.foco) && !self.tactil { r.request_focus() }
                ok |= intro(ui, &r);
                for b in [1_000_00, 2_000_00, 10_000_00, 20_000_00] { if ui.button(plata(b).trim_end_matches(",00")).clicked() { c.recibido = plata(rec + b) } }
                if rec > 0 { let t = RichText::new(if vuelto >= 0 { format!("Vuelto {}", pesos(vuelto)) } else { format!("Faltan {}", pesos(-vuelto)) }).size(20.).strong(); ui.label(if vuelto < 0 { t.color(peligro(ui)) } else { t }); }
            }); }
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                if self.cfg.arca.activo { ui.checkbox(&mut c.factura, format!("{} Factura electrónica", i::FACTURA)); }
                for (k, t) in [(0, "Sin imprimir"), (1, "Ticket"), (2, "Hoja")] { ui.selectable_value(&mut c.hoja, k, t); }
                ui.add(egui::DragValue::new(&mut c.copias).range(1..=5).prefix("copias "));
            });
            if ui.memory(|m| m.focused().is_none()) && ui.input(|i| i.key_pressed(Key::Enter)) { ok = true }
            ok |= ui.add(principal(ui, i::SI, &format!("Confirmar {}", pesos(total))).min_size(vec2(ui.available_width(), 44.))).clicked();
        });
        if let Some(k) = quitar { c.pagos.remove(k); }
        if !ok { if abierto { self.vender.cobro = Some(c) } else { self.vender.enfocar = true } return }
        if resto != 0 { self.error("Los pagos no suman el total"); self.vender.cobro = Some(c); return }
        if rec > 0 && vuelto < 0 { self.error("El efectivo recibido no alcanza"); self.vender.cobro = Some(c); return }
        let mut n = self.nuevo(Tipo::Venta);
        n.pagos = c.pagos.iter().zip(&fin).filter(|x| *x.1 > 0).map(|((m, _), f)| Pago { medio: medios[*m].nombre.clone(), clase: medios[*m].clase, monto: *f, referencia: String::new() }).collect();
        n.ajuste += total - c.base;
        let q: i64 = n.pagos.iter().filter(|p| p.clase == Clase::MercadoPago).map(|p| p.monto).sum();
        let (fa, ho, co) = (c.factura, c.hoja, c.copias);
        self.vender.cobro = Some(c);
        if q > 0 && !self.cfg.mp.token.trim().is_empty() { self.iniciar_qr(n, q) } else { self.registrar(&n, None, vuelto.max(0), fa, ho, co) }
    }
}
pub fn dibujar_qr(ui: &mut Ui, s: &str, lado: f32) {
    let (r, p) = ui.allocate_painter(vec2(lado, lado), egui::Sense::hover());
    p.rect_filled(r.rect, 8., Color32::WHITE);
    let Ok(q) = qrcode::QrCode::new(s) else { return };
    let (n, c) = (q.width(), q.to_colors()); let m = (lado - 24.) / n as f32;
    for y in 0..n { for x in 0..n { if c[y * n + x] == qrcode::Color::Dark { p.rect_filled(egui::Rect::from_min_size(r.rect.min + vec2(12. + x as f32 * m, 12. + y as f32 * m), vec2(m + 0.4, m + 0.4)), 0., Color32::BLACK); } } }
}
