//! Primer uso, contraseña de la base e ingreso.
use super::intro;
use crate::{app::{App, Fase}, iconos as i, tema::*};
use eframe::egui::{self, Ui, vec2};
use ventas_nucleo::{R, config::{CondIva, Rubro}, usuarios::{Usuario, permisos_de}};

#[derive(Default)]
pub struct Asistente { negocio: String, rubro: Rubro, iva: CondIva, nombre: String, usuario: String, clave: String, repetir: String, base: String, ancho80: bool }

impl App {
    pub fn inicio(&mut self, ui: &mut Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.08).max(12.));
            ui.set_max_width(480.);
            match &self.logo { Some(l) => { ui.add(egui::Image::new(l).max_size(vec2(220., 110.))); } None => { let c = acento(ui); ui.label(egui::RichText::new(i::NEGOCIO).size(58.).color(c)); } }
            grande(ui, if self.cfg.negocio.nombre.is_empty() { "Ventas" } else { &self.cfg.negocio.nombre }, 27.);
            ui.add_space(10.);
            match std::mem::replace(&mut self.fase, Fase::Dentro) {
                Fase::Asistente(a) => self.asistente(ui, a),
                Fase::Clave(mut c, mut e) => {
                    let mut ir = false;
                    tarjeta(ui, |ui| {
                        ui.label("La base de datos está protegida. Escribí su contraseña para abrirla.");
                        let r = secreto(ui, "Contraseña de la base", &mut c); ir |= intro(ui, &r);
                        if !e.is_empty() { ui.colored_label(peligro(ui), &e); }
                        ir |= ui.add(principal(ui, i::LLAVE, "Abrir")).clicked();
                    });
                    self.fase = if ir { match self.abrir(Some(&c)) { Ok(f) => f, Err(x) => { e = x.to_string(); Fase::Clave(String::new(), e) } } } else { Fase::Clave(c, e) };
                }
                Fase::Ingreso(mut n, mut c, mut e) => {
                    let mut ir = false;
                    tarjeta(ui, |ui| {
                        let a = campo(ui, "Usuario", &mut n);
                        if n.is_empty() && !self.tactil && ui.memory(|m| m.focused().is_none()) { a.request_focus() }
                        let r = secreto(ui, "Contraseña", &mut c); if intro(ui, &a) { r.request_focus() }
                        ir |= intro(ui, &r);
                        if !e.is_empty() { ui.colored_label(peligro(ui), &e); }
                        ir |= ui.add(principal(ui, i::USUARIO, "Ingresar").min_size(vec2(212., 38.))).clicked();
                    });
                    if ir { match self.sis.as_mut().unwrap().entrar(&n, &c) { Ok(u) => return self.entrar(u), Err(x) => { e = x.to_string(); c.clear() } } }
                    self.fase = Fase::Ingreso(n, c, e);
                }
                Fase::Dentro => {}
            }
        }));
    }
    fn asistente(&mut self, ui: &mut Ui, mut a: Asistente) {
        let mut listo = false;
        tarjeta(ui, |ui| {
            ui.label("Unos datos para empezar. Todo se puede cambiar después en Ajustes.");
            ui.horizontal_wrapped(|ui| { campo(ui, "Nombre del negocio", &mut a.negocio); elegir(ui, "rub", "Rubro", &mut a.rubro, &Rubro::TODOS.map(|x| (x.0, x.1.into()))); });
            elegir(ui, "iva", "Tu condición frente al IVA", &mut a.iva, &CondIva::TODOS.map(|x| (x.0, x.1.into())));
            ui.separator();
            ui.strong("Administrador");
            ui.horizontal_wrapped(|ui| { campo(ui, "Tu nombre", &mut a.nombre); campo(ui, "Usuario para ingresar", &mut a.usuario); });
            ui.horizontal_wrapped(|ui| { secreto(ui, "Contraseña", &mut a.clave); secreto(ui, "Repetir contraseña", &mut a.repetir); });
            ui.separator();
            ui.checkbox(&mut a.ancho80, "Uso impresora térmica de 80 mm (sin marcar: 55/58 mm)");
            if self.sis.is_none() { secreto(ui, "Contraseña de la base (opcional)", &mut a.base); nota(ui, "La base siempre está cifrada. Con esta contraseña, además, hay que escribirla al abrir el programa. Si la olvidás no hay forma de recuperar los datos."); }
            listo = ui.add(principal(ui, i::SI, "Empezar")).clicked();
        });
        if listo { match self.crear(&a) { Ok(()) => return, Err(e) => self.error(e) } }
        self.fase = Fase::Asistente(a);
    }
    fn crear(&mut self, a: &Asistente) -> R<()> {
        if a.negocio.trim().is_empty() { return Err("Escribí el nombre del negocio".into()) }
        if a.nombre.trim().is_empty() || a.usuario.trim().is_empty() { return Err("Completá tu nombre y usuario".into()) }
        if a.clave != a.repetir { return Err("Las contraseñas no coinciden".into()) }
        if a.clave.chars().count() < 4 { return Err("La contraseña necesita al menos 4 caracteres".into()) }
        if self.sis.is_none() { self.abrir(Some(&a.base))?; }
        let s = self.s();
        let mut c = s.config()?;
        c.negocio.nombre = a.negocio.trim().into(); c.negocio.iva = a.iva; c.aplicar_rubro(a.rubro); c.termica.medida(if a.ancho80 { 80. } else { 58. });
        s.guardar_config(&c)?;
        s.guardar_usuario(&Usuario { id: 0, usuario: a.usuario.clone(), nombre: a.nombre.clone(), rol: "Administrador".into(), permisos: permisos_de("Administrador"), activo: true }, &a.clave)?;
        self.releer();
        self.abrir(Some(&a.base))?;
        let u = self.sis.as_mut().unwrap().entrar(&a.usuario, &a.clave)?;
        self.entrar(u); Ok(())
    }
}

#[cfg(test)]
mod t {
    use super::*;
    use crate::app::Vista;
    use ventas_nucleo::{catalogo::{Persona, Producto}, config::{Clase, Tema}, ventas::{Item, Nuevo, Pago}};
    fn cuadros(a: &mut App, w: f32, h: f32, eventos: Vec<egui::Event>) {
        let ctx = a.ctx.clone(); let mut ev = Some(eventos);
        for _ in 0..3 { let i = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(w, h))), events: ev.take().unwrap_or_default(), ..Default::default() }; let mut o = ctx.run_ui(i, |ui| a.cuadro(ui)); o.textures_delta.clear(); }
        assert!(!a.avisos.iter().any(|x| x.error), "{:?}", a.avisos.iter().map(|x| &x.texto).collect::<Vec<_>>());
    }
    fn tecla(key: egui::Key) -> Vec<egui::Event> { vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }] }
    #[test] fn recorre_todas_las_pantallas() {
        let d = std::env::temp_dir().join(format!("ventas-app-{}", std::process::id())); let _ = std::fs::remove_dir_all(&d);
        let mut a = App::nueva(&egui::Context::default(), d.clone(), false);
        cuadros(&mut a, 1280., 780., vec![]);
        a.crear(&Asistente { negocio: "Prueba".into(), rubro: Rubro::Farmacia, nombre: "Ana".into(), usuario: "ana".into(), clave: "1234".into(), repetir: "1234".into(), ..Default::default() }).unwrap();
        for k in 0..30 { a.s().guardar_producto(&Producto { codigo: format!("{k}"), nombre: format!("Producto número {k}"), precio: 1000 * k, stock: 5000, categoria: "Venta libre".into(), vence: "2026-01-01".into(), ..Default::default() }).unwrap(); }
        a.s().guardar_persona(&Persona { nombre: "Cliente".into(), ..Default::default() }).unwrap();
        a.s().abrir_caja(1000).unwrap(); a.cambio += 1;
        // Una venta completa con el teclado: leer el código y cobrar.
        a.escanear("2*7"); assert_eq!(a.vender.carrito[0].cantidad, 2000);
        cuadros(&mut a, 1280., 780., tecla(egui::Key::F4)); assert!(a.vender.cobro.is_some());
        cuadros(&mut a, 1280., 780., tecla(egui::Key::Enter)); assert!(a.vender.cobro.is_none() && a.vender.carrito.is_empty(), "la venta no se registró");
        assert_eq!(a.s().comprobante(1).unwrap().total, 14_000);
        let p = a.s().producto(3).unwrap(); a.s().emitir(&Nuevo { items: vec![Item::de(&p, 1000)], pagos: vec![Pago { medio: "Débito".into(), clase: Clase::Tarjeta, monto: p.precio, referencia: String::new() }], ..Default::default() }).unwrap();
        for (t, _) in Tema::TODOS { a.cfg.tema = t; crate::tema::aplicar(&a.ctx, &a.cfg);
            for (w, h) in [(1280., 780.), (412., 860.), (860., 412.)] { for v in [Vista::Vender, Vista::Inventario, Vista::Comprobantes, Vista::Caja, Vista::Personas, Vista::Compras, Vista::Informes, Vista::Importar, Vista::Cola, Vista::Config] { a.vista = v; a.cambio += 1; cuadros(&mut a, w, h, vec![]) } } }
        for hoja in [false, true] { let r = a.s().contenido_comprobante(1, hoja); a.previsualizar(r); cuadros(&mut a, 1280., 780., vec![]); assert!(a.previa.take().is_some()); }
        a.importar_abierto("x.csv".into(), b"codigo;nombre;precio\n900;Nuevo;10,50\n".to_vec());
        for _ in 0..40 { std::thread::sleep(std::time::Duration::from_millis(50)); cuadros(&mut a, 1280., 780., vec![]); if a.tareas == 0 { break } }
        assert_eq!(a.tareas, 0); a.salir(); cuadros(&mut a, 412., 860., vec![]);
        let _ = std::fs::remove_dir_all(d);
    }
}
