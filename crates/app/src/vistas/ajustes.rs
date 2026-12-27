//! Todo lo personalizable.
use super::modal;
use crate::{app::{App, Fin}, equipo::{self, Para}, iconos as i, tema::{self, *}};
use eframe::egui::{self, Ui, vec2};
use ventas_nucleo::{R, arca, config::*, formatos, impresion::{self, Contenido}, mp, usuarios::{PERMISOS, ROLES, Usuario, permisos_de}, util};
#[derive(Default)]
pub struct Ajustes { c: Option<Config>, solapa: usize, impresoras: Option<Vec<String>>, bt: Vec<(String, String)>, cajas: Vec<mp::CajaMp>, estado: String, usuario: Option<(Usuario, String)>, clave1: String, clave2: String, restaurar: Option<(Vec<u8>, String, bool)>, base1: String, base2: String, listas: (String, String, String) }
const SOLAPAS: [(&str, &str); 9] = [(i::NEGOCIO, "Negocio"), (i::PALETA, "Aspecto"), (i::IMPRIMIR, "Impresoras"), (i::COMPROBANTES, "Ticket"), (i::TARJETA, "Pagos"), (i::FACTURA, "ARCA"), (i::AJUSTE, "Ventas y stock"), (i::PERSONAS, "Usuarios"), (i::BASE, "Copias")];
fn lineas(s: &str) -> Vec<String> { let mut v: Vec<String> = vec![]; for l in s.lines().map(str::trim).filter(|l| !l.is_empty()) { if !v.iter().any(|x| x == l) { v.push(l.into()) } } v }

impl App {
    fn guardar_ajustes(&mut self) {
        let Some(mut c) = self.aj.c.clone() else { return };
        let l = &self.aj.listas; c.categorias = lineas(&l.0); c.unidades = lineas(&l.1); c.extras = lineas(&l.2);
        if c.unidades.is_empty() { c.unidades = vec!["u".into()] }
        let r = (|| -> R<()> { self.s().exigir("config")?; let d = util::solo_digitos(&c.negocio.cuit); if !d.is_empty() && !util::cuit_valido(&d) { return Err("El CUIT del negocio no es válido".into()) } if c.medios.iter().all(|m| !m.activo) { return Err("Dejá al menos un medio de pago activo".into()) } self.s().guardar_config(&c)?; self.s().auditar("Configuración", "Guardada") })();
        if self.ver(r).is_some() { self.aj.c = None; self.releer(); self.avisar("Ajustes guardados") }
    }
    pub fn ajustes_abierto(&mut self, p: Para, n: String, b: Vec<u8>) {
        match p {
            Para::Logo => { let r = image::load_from_memory(&b).map_err(|_| "Esa imagen no se puede leer: usá PNG o JPG".into()).and_then(|i| -> R<()> { let i = i.thumbnail(1200.min(i.width()), 1200.min(i.height())); let mut o = std::io::Cursor::new(vec![]); i.write_to(&mut o, image::ImageFormat::Png)?; self.s().poner_dato("logo", o.get_ref()) }); if self.ver(r).is_some() { let c = self.aj.c.take(); self.releer(); self.aj.c = c; self.avisar("Logo cambiado") } }
            Para::Certificado | Para::Llave => { let Some(c) = &mut self.aj.c else { return }; let Ok(t) = String::from_utf8(b) else { return self.error("El archivo tiene que estar en formato PEM (texto)") }; if p == Para::Llave { c.arca.llave = t } else { c.arca.certificado = t } let r = arca::revisar_certificado(&c.arca); match r { Ok(v) => self.avisar(format!("Certificado correcto. Vence: {v}")), Err(e) if !self.aj.c.as_ref().unwrap().arca.llave.is_empty() && !self.aj.c.as_ref().unwrap().arca.certificado.is_empty() => self.error(e), _ => self.avisar(format!("«{n}» cargado")) } }
            Para::Respaldo => self.aj.restaurar = Some((b, String::new(), false)),
            Para::Importar => {}
        }
    }
    pub fn ver_ajustes(&mut self, ui: &mut Ui) {
        let admin = self.puede("config"); if !admin { self.aj.solapa = 8 }
        if self.aj.c.is_none() { self.aj.c = Some(self.cfg.clone()); self.aj.listas = (self.cfg.categorias.join("\n"), self.cfg.unidades.join("\n"), self.cfg.extras.join("\n")); tema::aplicar(ui.ctx(), &self.cfg) }
        let mut c = self.aj.c.take().unwrap(); let antes = c.clone();
        let cambiado = c != self.cfg || self.aj.listas != (self.cfg.categorias.join("\n"), self.cfg.unidades.join("\n"), self.cfg.extras.join("\n"));
        let (mut guardar, mut descartar) = (false, false);
        ui.horizontal_wrapped(|ui| { titulo(ui, i::CONFIG, "Ajustes"); if admin { guardar = ui.add_enabled(cambiado, principal(ui, i::GUARDAR, "Guardar cambios")).clicked(); if cambiado { descartar = ui.add(boton(i::CERRAR, "Descartar")).clicked() } } });
        ui.horizontal_wrapped(|ui| for (k, (ic, n)) in SOLAPAS.iter().enumerate() { if (admin && (k != 8 || self.puede("respaldo")) || k == 8) && ui.add(boton(ic, n).selected(self.aj.solapa == k)).clicked() { self.aj.solapa = k } });
        ui.separator();
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| match self.aj.solapa { 0 => self.a_negocio(ui, &mut c), 1 => self.a_aspecto(ui, &mut c), 2 => self.a_impresoras(ui, &mut c), 3 => self.a_ticket(ui, &mut c), 4 => self.a_pagos(ui, &mut c), 5 => self.a_arca(ui, &mut c), 6 => self.a_ventas(ui, &mut c), 7 => self.a_usuarios(ui), _ => self.a_copias(ui, &mut c, admin) });
        // Los colores se ven al instante, antes de guardar.
        if (c.tema, &c.paleta, c.acento, c.rubro) != (antes.tema, &antes.paleta, antes.acento, antes.rubro) { tema::aplicar(ui.ctx(), &c) }
        if c.iconos != antes.iconos { tema::letras(ui.ctx(), c.iconos) }
        if descartar { tema::letras(ui.ctx(), self.cfg.iconos); return }
        self.aj.c = Some(c);
        if guardar { self.guardar_ajustes() }
    }
    fn a_negocio(&mut self, ui: &mut Ui, c: &mut Config) {
        ui.horizontal_wrapped(|ui| { let n = &mut c.negocio;
            campo(ui, "Nombre del negocio", &mut n.nombre); campo(ui, "Razón social", &mut n.razon); campo(ui, "CUIT", &mut n.cuit); elegir(ui, "niva", "Condición frente al IVA", &mut n.iva, &CondIva::TODOS.map(|x| (x.0, x.1.into())));
            campo(ui, "Ingresos Brutos", &mut n.iibb); campo(ui, "Inicio de actividades", &mut n.inicio); campo(ui, "Dirección", &mut n.direccion); campo(ui, "Teléfono", &mut n.telefono); campo(ui, "Correo", &mut n.email); campo(ui, "Página web", &mut n.web); });
        ui.separator(); ui.strong("Logo");
        ui.horizontal(|ui| { if let Some(l) = &self.logo { ui.add(egui::Image::new(l).max_size(vec2(180., 90.))); } if ui.add(boton(i::IMAGEN, "Elegir imagen")).clicked() { self.pedir_archivo(Para::Logo) } if self.logo.is_some() && ui.add(boton(i::BORRAR, "Quitar")).clicked() { let r = self.s().quitar_dato("logo"); self.ver(r); self.logo = None } });
        ui.separator(); ui.strong("Rubro"); nota(ui, "Al cambiarlo se proponen las categorías y los campos de ese rubro. No modifica los productos cargados.");
        ui.horizontal_wrapped(|ui| for (r, n) in Rubro::TODOS { if ui.selectable_label(c.rubro == r, n).clicked() && c.rubro != r { c.aplicar_rubro(r); self.aj.listas.0 = c.categorias.join("\n") } });
    }
    fn a_aspecto(&mut self, ui: &mut Ui, c: &mut Config) {
        ui.strong("Tema"); ui.horizontal_wrapped(|ui| for (t, n) in Tema::TODOS { if ui.add(egui::Button::new(n).selected(c.tema == t).min_size(vec2(120., 38.))).clicked() { c.tema = t } });
        if c.tema == Tema::Personalizado { let p = &mut c.paleta; ui.horizontal_wrapped(|ui| for (n, v) in [("Fondo", &mut p.fondo), ("Paneles", &mut p.panel), ("Texto", &mut p.texto), ("Destacado", &mut p.acento), ("Bordes", &mut p.borde)] { ui.color_edit_button_srgb(v); ui.label(n); ui.add_space(10.); }); }
        else { ui.horizontal(|ui| { let mut a = formatos::acento(c); if ui.color_edit_button_srgb(&mut a).changed() { c.acento = Some(a) } ui.label("Color del negocio"); if c.acento.is_some() && ui.button("Usar el del rubro").clicked() { c.acento = None } }); }
        ui.separator(); ui.strong("Íconos"); ui.horizontal_wrapped(|ui| for (k, (n, _)) in tema::TRAZOS.iter().enumerate() { if ui.add(egui::Button::new(*n).selected(c.iconos == k).min_size(vec2(100., 38.))).clicked() { c.iconos = k } });
        ui.horizontal(|ui| for x in [i::VENDER, i::CARRITO, i::INVENTARIO, i::CAJA, i::BARRAS, i::IMPRIMIR] { let a = acento(ui); ui.label(egui::RichText::new(x).size(32.).color(a)); });
        ui.separator(); ui.add(egui::Slider::new(&mut c.escala, 0.7..=1.8).step_by(0.05).text("Tamaño de letra e íconos (se aplica al guardar)")); ui.checkbox(&mut c.pantalla_completa, "Abrir en pantalla completa (F11 cambia en cualquier momento)"); ui.checkbox(&mut c.mosaicos, "Mostrar los productos en mosaicos");
    }
    fn conexion(&mut self, ui: &mut Ui, id: &str, v: &mut Conexion, termica: bool) {
        let imp = self.aj.impresoras.get_or_insert_with(impresion::impresoras).clone();
        let mut k = match v { Conexion::Archivo => 0, Conexion::Sistema(_) => 1, Conexion::Red(_) => 2, Conexion::Puerto(_) => 3, Conexion::Bluetooth(_) => 4 };
        let movil = cfg!(target_os = "android");
        let ops: Vec<(i32, String)> = [(0, "Guardar en PDF", true), (1, "Impresora del sistema", !movil || !termica), (2, "Red (IP)", termica), (3, "Puerto directo", termica && !movil), (4, "Bluetooth", termica && movil)].into_iter().filter(|x| x.2).map(|x| (x.0, x.1.into())).collect();
        if elegir(ui, id, "Conexión", &mut k, &ops) { *v = match k { 1 => Conexion::Sistema(imp.first().cloned().unwrap_or_default()), 2 => Conexion::Red("192.168.0.100:9100".into()), 3 => Conexion::Puerto(if cfg!(windows) { "COM3" } else { "/dev/usb/lp0" }.into()), 4 => { self.aj.bt = equipo::bluetooth(); Conexion::Bluetooth(String::new()) } _ => Conexion::Archivo } }
        match v { Conexion::Sistema(n) => { elegir(ui, &format!("{id}s"), "Impresora", n, &imp.iter().map(|x| (x.clone(), x.clone())).collect::<Vec<_>>()); if ui.add(boton(i::REPETIR, "")).on_hover_text("Buscar otra vez").clicked() { self.aj.impresoras = None } } Conexion::Red(n) => { campo(ui, "Dirección y puerto", n); } Conexion::Puerto(n) => { campo(ui, "Puerto", n); }
            Conexion::Bluetooth(n) => { elegir(ui, &format!("{id}b"), "Impresora emparejada", n, &self.aj.bt.clone()); if ui.add(boton(i::REPETIR, "Buscar")).clicked() { self.aj.bt = equipo::bluetooth() } } Conexion::Archivo => {} }
    }
    fn a_impresoras(&mut self, ui: &mut Ui, c: &mut Config) {
        ui.strong("Impresora térmica (tickets)"); let mut t = c.termica.clone();
        ui.horizontal_wrapped(|ui| self.conexion(ui, "ct", &mut t.conexion, true));
        ui.horizontal_wrapped(|ui| { for m in [55., 58., 80.] { if ui.selectable_label(t.ancho_mm == m, format!("{m} mm")).clicked() { t.medida(m) } } ui.label("o a medida:"); ui.add(egui::DragValue::new(&mut t.ancho_mm).range(30.0..=210.0).suffix(" mm")); ui.add(egui::DragValue::new(&mut t.columnas).range(16..=96).suffix(" letras por renglón")); ui.add(egui::DragValue::new(&mut t.puntos).range(200..=1600).suffix(" puntos")); });
        ui.horizontal_wrapped(|ui| { if elegir(ui, "let", "Letras con acento", &mut t.letras, &[(Letras::Pc858, "PC858"), (Letras::Pc850, "PC850"), (Letras::Windows1252, "Windows-1252"), (Letras::SinAcentos, "Sin acentos")].map(|x| (x.0, x.1.into()))) { t.tabla = match t.letras { Letras::Pc850 => 2, Letras::Pc858 => 19, Letras::Windows1252 => 16, Letras::SinAcentos => 0 } } ui.label("Tabla"); ui.add(egui::DragValue::new(&mut t.tabla)); ui.label("Avance final"); ui.add(egui::DragValue::new(&mut t.avance).range(0..=15)); });
        ui.checkbox(&mut t.corte, "Cortar el papel al terminar"); ui.checkbox(&mut t.cajon, "Abrir el cajón al cobrar en efectivo"); ui.checkbox(&mut t.qr_imagen, "Enviar el QR como imagen (si no lo imprime)"); ui.checkbox(&mut t.grafica, "No es una impresora ESC/POS: usar su controlador");
        c.termica = t;
        ui.separator(); ui.strong("Impresora de hojas"); let mut h = c.hojas.clone();
        ui.horizontal_wrapped(|ui| self.conexion(ui, "ch", &mut h.conexion, false));
        ui.horizontal_wrapped(|ui| { for p in Papel::TODOS { ui.selectable_value(&mut h.papel, p, format!("{p:?}")); } ui.checkbox(&mut h.apaisado, "Apaisado"); }); c.hojas = h;
        ui.separator(); ui.add_enabled_ui(*c == self.cfg, |ui| ui.horizontal_wrapped(|ui| {
            if ui.add(boton(i::IMPRIMIR, "Probar ticket")).clicked() { let r = self.s().encolar("Prueba de ticket", &Contenido::Ticket(formatos::ticket_prueba(&self.cfg)), 1, None); self.ver(r); }
            if ui.add(boton(i::VER, "Ver prueba")).clicked() { self.previsualizar(Ok(("Prueba de ticket".into(), Contenido::Ticket(formatos::ticket_prueba(&self.cfg))))) } })); if *c != self.cfg { nota(ui, "Guardá los cambios para probar."); }
    }
    fn a_ticket(&mut self, ui: &mut Ui, c: &mut Config) {
        let t = &mut c.ticket;
        ui.checkbox(&mut t.automatico, "Imprimir al cobrar"); ui.horizontal(|ui| { ui.label("Copias"); ui.add(egui::DragValue::new(&mut t.copias).range(1..=5)); }); ui.checkbox(&mut t.logo, "Mostrar el logo"); ui.checkbox(&mut t.codigos, "Mostrar el código de cada producto"); ui.checkbox(&mut t.vendedor, "Mostrar quién atendió");
        nota(ui, "Texto debajo del nombre"); ui.add(egui::TextEdit::multiline(&mut t.encabezado).desired_rows(2).desired_width(420.)); nota(ui, "Texto final"); ui.add(egui::TextEdit::multiline(&mut t.pie).desired_rows(3).desired_width(420.)); campo_ancho(ui, "QR propio (dirección web, Instagram, WhatsApp…)", &mut t.qr_propio, 420.);
        ui.separator(); let l = formatos::ticket_prueba(c); if let Ok(d) = self.s().logo().and_then(|g| formatos::ticket_doc(&l, &c.termica, &g)) { ui.allocate_ui(vec2(320., 10.), |ui| self.dibujar_doc(ui, &d, 0)); }
    }
    fn a_pagos(&mut self, ui: &mut Ui, c: &mut Config) {
        ui.strong("Medios de pago"); nota(ui, "El ajuste es un recargo (+) o un descuento (−) que se aplica solo al elegir ese medio."); let mut q = None;
        for (k, m) in c.medios.iter_mut().enumerate() { ui.horizontal_wrapped(|ui| { ui.checkbox(&mut m.activo, ""); ui.add(egui::TextEdit::singleline(&mut m.nombre).desired_width(160.)); elegir(ui, &format!("cl{k}"), "", &mut m.clase, &[(Clase::Efectivo, "Efectivo"), (Clase::Tarjeta, "Tarjeta"), (Clase::Transferencia, "Transferencia"), (Clase::MercadoPago, "Mercado Pago"), (Clase::Cuenta, "Cuenta corriente"), (Clase::Otro, "Otro")].map(|x| (x.0, x.1.into()))); let mut a = m.ajuste as f64 / 100.; if ui.add(egui::DragValue::new(&mut a).range(-90.0..=200.0).speed(0.5).suffix(" %")).changed() { m.ajuste = (a * 100.).round() as i64 } if ui.add(boton(i::BORRAR, "")).clicked() { q = Some(k) } }); }
        if let Some(k) = q { c.medios.remove(k); } if ui.add(boton(i::MAS, "Medio de pago")).clicked() { c.medios.push(Medio { nombre: "Nuevo".into(), clase: Clase::Otro, ajuste: 0, activo: true }) }
        ui.separator(); ui.strong("Mercado Pago"); nota(ui, "Con el Access Token de producción, al cobrar se muestra un QR por el importe exacto y la venta se registra cuando se acredita. Se obtiene en mercadopago.com.ar/developers → Tus integraciones. Sin token, el medio se registra a mano.");
        secreto(ui, "Access Token", &mut c.mp.token);
        ui.horizontal_wrapped(|ui| {
            campo(ui, "Identificador externo de la caja", &mut c.mp.caja);
            if ui.add(boton(i::BUSCAR, "Probar y buscar cajas")).clicked() { let t = c.mp.token.clone(); self.tarea("Mercado Pago", move |_| { let (n, v) = (mp::cuenta(&t)?, mp::cajas(&t)?); Ok(Box::new(move |a: &mut App| { a.avisar(if v.is_empty() { format!("Conectado con {n}, pero no hay cajas. Creá una en la página de Mercado Pago: Tu negocio → Sucursales y cajas.") } else { format!("Conectado con {n}") }); a.aj.cajas = v }) as Fin) }) }
        });
        for k in self.aj.cajas.clone() { if ui.add(boton(i::VENDER, &format!("Usar «{}»", k.nombre))).clicked() { let t = c.mp.token.clone(); self.tarea("Mercado Pago", move |_| { let e = mp::identificar(&t, &k)?; Ok(Box::new(move |a: &mut App| { if let Some(c) = &mut a.aj.c { c.mp.caja = e } a.avisar("Caja elegida: guardá los cambios") }) as Fin) }) } }
    }
    fn a_arca(&mut self, ui: &mut Ui, c: &mut Config) {
        ui.checkbox(&mut c.arca.activo, "Usar factura electrónica");
        ui.horizontal(|ui| { ui.selectable_value(&mut c.arca.produccion, false, "Homologación (pruebas, sin validez)"); ui.selectable_value(&mut c.arca.produccion, true, "Producción"); });
        ui.horizontal(|ui| { ui.label("Punto de venta (tipo Web Services)"); ui.add(egui::DragValue::new(&mut c.arca.punto).range(1..=99_998)); }); ui.checkbox(&mut c.arca.siempre, "Facturar todas las ventas por defecto");
        ui.separator(); ui.strong("Certificado");
        nota(ui, "1. Generá el pedido y guardá el archivo .csr. 2. Subilo en ARCA: Administración de Certificados Digitales (o WSASS para pruebas). 3. Asociá el certificado al servicio «Facturación Electrónica». 4. Cargá acá el .crt que te da ARCA. La clave privada queda guardada en la base cifrada.");
        ui.horizontal_wrapped(|ui| {
            if ui.add(boton(i::LLAVE, "Generar pedido (.csr)")).clicked() { if !c.arca.llave.is_empty() && !c.arca.certificado.is_empty() { self.error("Ya hay un certificado cargado. Quitalo antes de generar otro pedido.") } else { let r = arca::pedido_certificado(&c.negocio.cuit, if c.negocio.razon.is_empty() { &c.negocio.nombre } else { &c.negocio.razon }); if let Some((k, p)) = self.ver(r) { c.arca.llave = k; self.guardar_como("ventas-arca.csr", p.into_bytes()); self.avisar("Guardá los cambios: la clave privada tiene que quedar en el programa") } } }
            if ui.add(boton(i::IMPORTAR, "Cargar certificado (.crt)")).clicked() { self.pedir_archivo(Para::Certificado) } if ui.add(boton(i::IMPORTAR, "Cargar clave (.key)")).clicked() { self.pedir_archivo(Para::Llave) }
            if (!c.arca.certificado.is_empty() || !c.arca.llave.is_empty()) && ui.add(boton(i::BORRAR, "Quitar")).clicked() { c.arca.certificado.clear(); c.arca.llave.clear() }
        });
        ui.label(match (c.arca.llave.is_empty(), c.arca.certificado.is_empty()) { (true, _) => "Sin clave privada".into(), (_, true) => "Hay clave privada; falta el certificado".into(), _ => match arca::revisar_certificado(&c.arca) { Ok(v) => format!("Certificado correcto, vence {v}"), Err(e) => e.to_string() } });
        ui.separator(); if ui.add_enabled(*c == self.cfg, boton(i::SI, "Probar conexión")).on_disabled_hover_text("Guardá los cambios primero").clicked() { self.aj.estado = "Consultando…".into(); self.tarea("ARCA", |s| { let r = s.probar_arca(); Ok(Box::new(move |a: &mut App| a.aj.estado = match r { Ok(t) => t, Err(e) => e.to_string() }) as Fin) }) } ui.label(&self.aj.estado);
    }
    fn a_ventas(&mut self, ui: &mut Ui, c: &mut Config) {
        ui.strong("Campos de los productos"); let k = &mut c.campos;
        ui.horizontal_wrapped(|ui| for (n, v) in [("Marca", &mut k.marca), ("Proveedor", &mut k.proveedor), ("Ubicación", &mut k.ubicacion), ("Vencimiento", &mut k.vence), ("Lote", &mut k.lote), ("Talle", &mut k.talle), ("Color", &mut k.color), ("Precio mayorista", &mut k.precio2)] { ui.checkbox(v, n); });
        ui.horizontal_wrapped(|ui| for (n, v) in [("Categorías (una por renglón)", &mut self.aj.listas.0), ("Unidades", &mut self.aj.listas.1), ("Campos propios", &mut self.aj.listas.2)] { ui.vertical(|ui| { ui.set_width(230.); nota(ui, n); ui.add(egui::TextEdit::multiline(v).desired_rows(7).desired_width(210.)); }); });
        ui.separator(); ui.checkbox(&mut c.vender_sin_stock, "Permitir vender sin stock");
        let mut m = c.margen_defecto as f64 / 100.; if ui.add(egui::DragValue::new(&mut m).range(0.0..=1000.0).prefix("Ganancia por defecto: ").suffix(" %")).changed() { c.margen_defecto = (m * 100.).round() as i64 }
        ui.horizontal_wrapped(|ui| { elegir(ui, "ivad", "IVA por defecto", &mut c.iva_defecto, &[(2100, "21 %"), (1050, "10,5 %"), (0, "0 %"), (-1, "Exento")].map(|x| (x.0, x.1.into()))); elegir(ui, "redo", "Redondear precios calculados a", &mut c.redondeo, &[(0, "Sin redondeo"), (1000, "$ 10"), (5000, "$ 50"), (10000, "$ 100")].map(|x| (x.0, x.1.into()))); });
        ui.add(egui::DragValue::new(&mut c.avisar_vence).range(1..=365).prefix("Avisar vencimientos con ").suffix(" días"));
        ui.separator(); ui.strong("Etiquetas de balanza"); ui.checkbox(&mut c.balanza.activa, "Leer códigos de balanza (EAN-13 con peso o importe)");
        if c.balanza.activa { ui.horizontal_wrapped(|ui| { campo_ancho(ui, "Prefijo", &mut c.balanza.prefijo, 80.); ui.add(egui::DragValue::new(&mut c.balanza.digitos).range(3..=7).suffix(" cifras del producto")); ui.selectable_value(&mut c.balanza.importe, false, "Trae peso (gramos)"); ui.selectable_value(&mut c.balanza.importe, true, "Trae importe (pesos)"); }); }
    }
    fn a_usuarios(&mut self, ui: &mut Ui) {
        if ui.add(principal(ui, i::MAS, "Usuario")).clicked() { self.aj.usuario = Some((Usuario { rol: "Cajero".into(), permisos: permisos_de("Cajero"), activo: true, ..Default::default() }, String::new())) }
        let r = self.s().usuarios(); let v = self.ver(r).unwrap_or_default();
        if let Some(k) = tabla(ui, "usu", &[("Nombre", 0., false), ("Usuario", 140., false), ("Rol", 130., false), ("Estado", 90., false)], v.len(), None, |ui, f, k| { let u = &v[f]; ui.label(match k { 0 => u.nombre.as_str(), 1 => &u.usuario, 2 => &u.rol, _ => if u.activo { "Activo" } else { "Inactivo" } }); }) { self.aj.usuario = Some((v[k].clone(), String::new())) }
    }
    fn a_copias(&mut self, ui: &mut Ui, c: &mut Config, admin: bool) {
        if !self.puede("respaldo") { ui.label("Tu usuario no tiene permiso para las copias de seguridad."); return }
        tarjeta(ui, |ui| { ui.set_min_width(ui.available_width() - 4.); ui.strong("Extraer una copia"); nota(ui, "Un solo archivo cifrado con todo: productos, ventas, clientes, ajustes y usuarios. Guardalo fuera de este equipo. Sin la contraseña no se puede abrir."); ui.horizontal_wrapped(|ui| { secreto(ui, "Contraseña de la copia", &mut self.aj.clave1); secreto(ui, "Repetir", &mut self.aj.clave2); if ui.add(principal(ui, i::EXPORTAR, "Extraer copia")).clicked() { let r = if self.aj.clave1 != self.aj.clave2 { Err("Las contraseñas no coinciden".into()) } else { self.s().respaldar(&self.aj.clave1) }; if let Some(b) = self.ver(r) { self.guardar_como(&format!("copia-{}.ventas", util::hoy()), b); self.aj.clave1.clear(); self.aj.clave2.clear() } } }); });
        tarjeta(ui, |ui| { ui.set_min_width(ui.available_width() - 4.); ui.strong("Importar una copia"); nota(ui, "Reemplaza todos los datos actuales. Antes se guarda una copia de lo que hay ahora."); if ui.add(boton(i::IMPORTAR, "Elegir copia")).clicked() { self.pedir_archivo(Para::Respaldo) } });
        tarjeta(ui, |ui| { ui.set_min_width(ui.available_width() - 4.); ui.strong("Copia automática diaria"); ui.add_enabled(admin, egui::DragValue::new(&mut c.copias_diarias).range(0..=365).prefix("Conservar las últimas ")); nota(ui, &format!("Se guardan en {}. Solo se abren en este equipo.", self.dir.join("copias").display())); #[cfg(not(target_os = "android"))] if ui.button("Abrir la carpeta de datos").clicked() { let r = equipo::abrir_archivo(&self.dir); self.ver(r); } });
        if admin { tarjeta(ui, |ui| { ui.set_min_width(ui.available_width() - 4.); ui.strong("Contraseña de la base"); nota(ui, "Si la ponés, hay que escribirla cada vez que se abre el programa. Dejala vacía para quitarla. Si la olvidás no hay forma de recuperar los datos."); ui.horizontal_wrapped(|ui| { secreto(ui, "Contraseña nueva", &mut self.aj.base1); secreto(ui, "Repetir", &mut self.aj.base2); if ui.add(boton(i::LLAVE, "Cambiar")).clicked() { let r = if self.aj.base1 != self.aj.base2 { Err("Las contraseñas no coinciden".into()) } else { self.s().cambiar_clave_base(Some(&self.aj.base1)) }; if self.ver(r).is_some() { self.avisar(if self.aj.base1.is_empty() { "La base ya no pide contraseña" } else { "Contraseña de la base cambiada" }); self.aj.base1.clear(); self.aj.base2.clear() } } }); }); }
    }
    pub fn dialogos_ajustes(&mut self, ctx: &egui::Context) {
        if let Some((mut u, mut k)) = self.aj.usuario.take() {
            let mut ok = false;
            let ab = modal(ctx, "usuario", 460., |ui| {
                titulo(ui, i::USUARIO, if u.id == 0 { "Usuario nuevo" } else { "Usuario" }); ui.horizontal_wrapped(|ui| { campo_ancho(ui, "Nombre", &mut u.nombre, 200.); campo_ancho(ui, "Usuario", &mut u.usuario, 200.); }); secreto(ui, if u.id == 0 { "Contraseña" } else { "Contraseña nueva (vacía: no cambia)" }, &mut k);
                if elegir(ui, "rol", "Rol", &mut u.rol, &ROLES.map(|r| (r.to_string(), r.to_string()))) { u.permisos = permisos_de(&u.rol) }
                for (p, n) in PERMISOS { let mut t = u.puede(p); if ui.checkbox(&mut t, n).changed() { if t { u.permisos.push(p.into()) } else { u.permisos.retain(|x| x != p) } } }
                ui.checkbox(&mut u.activo, "Activo"); ok = ui.add(principal(ui, i::GUARDAR, "Guardar")).clicked();
            });
            if ok { let r = self.s().exigir("config").and_then(|_| self.s().guardar_usuario(&u, &k)); if self.ver(r).is_some() { if u.id == self.u.id { self.u = u } self.avisar("Usuario guardado"); return } }
            if ab { self.aj.usuario = Some((u, k)) }
        }
        if let Some((b, mut k, mut seguro)) = self.aj.restaurar.take() {
            let mut ok = false;
            let ab = modal(ctx, "restaurar", 420., |ui| { titulo(ui, i::AVISO, "Importar copia"); ui.label("Todos los datos actuales se reemplazan por los de la copia."); secreto(ui, "Contraseña de la copia", &mut k); ui.checkbox(&mut seguro, "Entiendo que se reemplazan los datos actuales"); ok = ui.add_enabled(seguro, principal(ui, i::IMPORTAR, "Reemplazar datos")).clicked() });
            if ok { if self.tareas > 0 { self.error("Hay una tarea en curso. Esperá a que termine."); } else { let r = self.sis.as_mut().unwrap().restaurar(&b, &k); if self.ver(r).is_some() { self.aj.c = None; self.vender = Default::default(); self.releer(); self.salir(); self.avisar("Copia importada. Ingresá con un usuario de esa copia."); return } } }
            if ab { self.aj.restaurar = Some((b, k, seguro)) }
        }
    }
}
