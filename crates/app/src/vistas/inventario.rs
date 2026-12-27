//! Inventario: buscador avanzado, ficha de producto, stock, precios y etiquetas.
use super::modal;
use crate::{app::App, equipo, iconos as i, tema::*};
use eframe::egui::{self, Ui, vec2};
use std::collections::BTreeMap;
use ventas_nucleo::{catalogo::{FStock, Filtro, MovStock, Orden, Persona, Producto}, formatos, impresion::Contenido, util::{self, cant, leer_cant, leer_plata, plata}};

#[derive(Default)]
pub struct Inventario { f: Filtro, desde: String, hasta: String, vence: String, avanzado: bool, res: Vec<Producto>, tot: (i64, i64, i64), clave: Option<(Filtro, u64)>, sel: BTreeMap<i64, ()>, ficha: Option<Ficha>, precios: Option<(String, bool, String)>, etiquetas: Option<Etiquetas>, listas: (u64, Vec<String>, Vec<String>, Vec<Persona>) }
struct Ficha { p: Producto, costo: String, precio: String, precio2: String, margen: String, iva: String, stock: String, minimo: String, vence: String, codigos: String, solapa: u8, movs: Vec<MovStock>, ajuste: String, motivo: String }
struct Etiquetas { copias: usize, columnas: usize, filas: usize, qr: bool, termica: bool }
const PAGINA: i64 = 500;

impl Inventario { pub fn codigo_leido(&mut self, c: String) { match &mut self.ficha { Some(f) => f.p.codigo = c, None => self.f.texto = c } } }
fn margen(costo: i64, precio: i64) -> String { if costo > 0 { cant(util::divr((precio - costo) as i128 * 100_000, costo as i128)) } else { String::new() } }
impl App {
    fn ficha(&mut self, p: Producto) {
        let movs = if p.id > 0 { self.s().movimientos_stock(p.id).unwrap_or_default() } else { vec![] };
        let codigos = if p.id > 0 { self.s().codigos(p.id).unwrap_or_default().join(" ") } else { String::new() };
        let v = |x: i64| if p.id == 0 && x == 0 { String::new() } else { plata(x) };
        self.inv.ficha = Some(Ficha { costo: v(p.costo), precio: v(p.precio), precio2: v(p.precio2), margen: if p.id == 0 { cant(self.cfg.margen_defecto * 10) } else { margen(p.costo, p.precio) }, iva: if p.iva < 0 { "Exento".into() } else { cant(p.iva * 10) }, stock: cant(p.stock), minimo: cant(p.minimo), vence: util::fecha_ar(&p.vence), codigos, solapa: 0, movs, ajuste: String::new(), motivo: String::new(), p });
    }
    pub fn ver_inventario(&mut self, ui: &mut Ui) {
        let (edita, costos) = (self.puede("productos"), self.puede("reportes"));
        if self.inv.listas.0 != self.cambio { self.inv.listas = (self.cambio, self.s().distintos("categoria").unwrap_or_default(), self.s().distintos("marca").unwrap_or_default(), self.s().personas("proveedor", "").unwrap_or_default()) }
        ui.horizontal_wrapped(|ui| {
            titulo(ui, i::INVENTARIO, "Inventario");
            if edita && ui.add(principal(ui, i::MAS, "Producto")).clicked() { let p = Producto { iva: self.cfg.iva_defecto, categoria: self.inv.f.categoria.clone(), unidad: self.cfg.unidades.first().cloned().unwrap_or_else(|| "u".into()), ..Default::default() }; self.ficha(p) }
            if edita && ui.add(boton(i::DESCUENTO, "Cambiar precios")).clicked() { self.inv.precios = Some((String::new(), false, "0".into())) }
            if ui.add(boton(i::BARRAS, "Etiquetas")).clicked() { self.inv.etiquetas = Some(Etiquetas { copias: 1, columnas: 3, filas: 8, qr: false, termica: false }) }
            if self.puede("importar") { ui.menu_button(format!("{}  Exportar", i::EXPORTAR), |ui| for (ic, e, n) in [(i::XLS, "xlsx", "Excel"), (i::CSV, "csv", "CSV"), (i::PDF, "pdf", "PDF")] { if ui.add(boton(ic, n)).clicked() { let r = self.s().tabla_productos(&self.inv.f, e != "pdf"); if let Some(t) = self.ver(r) { self.exportar(t, e) } ui.close() } }); }
        });
        ui.horizontal(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut self.inv.f.texto).hint_text(format!("{}  Nombre, código, marca, proveedor…  Con «-palabra» se excluye", i::BUSCAR)).desired_width((ui.available_width() - 150.).max(120.)).margin(vec2(10., 8.)));
            if ui.memory(|m| m.focused().is_none()) && ui.input(|i| i.key_pressed(egui::Key::F2)) { r.request_focus() }
            if equipo::hay_camara() && ui.add(boton(i::CAMARA, "")).clicked() { equipo::escanear(); }
            if ui.add(boton(i::FILTRO, "Filtros").selected(self.inv.avanzado)).clicked() { self.inv.avanzado = !self.inv.avanzado }
        });
        if self.inv.avanzado { tarjeta(ui, |ui| ui.horizontal_wrapped(|ui| {
            let v = &mut self.inv; let con = |t: &str, l: &Vec<String>| -> Vec<(String, String)> { std::iter::once((String::new(), t.to_string())).chain(l.iter().map(|x| (x.clone(), x.clone()))).collect() };
            elegir(ui, "fc", "Categoría", &mut v.f.categoria, &con("Todas", &v.listas.1));
            elegir(ui, "fm", "Marca", &mut v.f.marca, &con("Todas", &v.listas.2));
            elegir(ui, "fp", "Proveedor", &mut v.f.proveedor, &std::iter::once((None, "Todos".into())).chain(v.listas.3.iter().map(|p| (Some(p.id), p.nombre.clone()))).collect::<Vec<_>>());
            elegir(ui, "fs", "Stock", &mut v.f.stock, &[(FStock::Todos, "Todos"), (FStock::Con, "Con stock"), (FStock::Sin, "Sin stock"), (FStock::Bajo, "Bajo el mínimo"), (FStock::Negativo, "Negativo")].map(|x| (x.0, x.1.into())));
            campo_ancho(ui, "Precio desde", &mut v.desde, 110.); campo_ancho(ui, "Precio hasta", &mut v.hasta, 110.);
            if self.cfg.campos.vence { campo_ancho(ui, "Vence en (días)", &mut v.vence, 110.); }
            elegir(ui, "fo", "Ordenar por", &mut v.f.orden, &[(Orden::Nombre, "Nombre"), (Orden::Codigo, "Código"), (Orden::Categoria, "Categoría"), (Orden::PrecioAsc, "Menor precio"), (Orden::PrecioDesc, "Mayor precio"), (Orden::StockAsc, "Menor stock"), (Orden::StockDesc, "Mayor stock"), (Orden::Vence, "Vencimiento")].map(|x| (x.0, x.1.into())));
            ui.vertical(|ui| { ui.checkbox(&mut v.f.favoritos, "Solo favoritos"); ui.checkbox(&mut v.f.inactivos, "Incluir dados de baja"); });
            if ui.add(boton(i::CERRAR, "Limpiar")).clicked() { v.f = Filtro { texto: v.f.texto.clone(), ..Default::default() }; v.desde.clear(); v.hasta.clear(); v.vence.clear() }
        })); }
        let v = &mut self.inv;
        v.f.desde = leer_plata(&v.desde); v.f.hasta = leer_plata(&v.hasta); v.f.vence_dias = v.vence.trim().parse().ok(); v.f.limite = PAGINA;
        let mut sin = v.f.clone(); sin.salto = 0;
        if self.inv.clave.as_ref().is_none_or(|c| Filtro { salto: 0, ..c.0.clone() } != sin) { self.inv.f.salto = 0 }
        let k = (self.inv.f.clone(), self.cambio);
        if self.inv.clave.as_ref() != Some(&k) { let r = self.s().buscar(&k.0).and_then(|v| Ok((v, self.s().contar(&k.0)?))); if let Some((v, t)) = self.ver(r) { self.inv.res = v; self.inv.tot = t } self.inv.clave = Some(k) }
        let t = self.inv.tot;
        ui.horizontal_wrapped(|ui| {
            nota(ui, &format!("{} productos{}", t.0, if costos { format!(" · costo $ {} · venta $ {}", plata(t.1), plata(t.2)) } else { String::new() }));
            if t.0 > PAGINA { let s = self.inv.f.salto; if ui.add_enabled(s > 0, egui::Button::new("‹")).clicked() { self.inv.f.salto -= PAGINA } nota(ui, &format!("{} a {}", s + 1, (s + PAGINA).min(t.0))); if ui.add_enabled(s + PAGINA < t.0, egui::Button::new("›")).clicked() { self.inv.f.salto += PAGINA } }
            if !self.inv.sel.is_empty() { nota(ui, &format!("{} marcados para etiquetas", self.inv.sel.len())); if ui.small_button("Desmarcar").clicked() { self.inv.sel.clear() } }
        });
        let c = self.cfg.campos;
        let mut cs: Vec<(&str, f32, bool)> = vec![("", 28., false), ("Código", 120., false), ("Nombre", 0., false), ("Categoría", 120., false)];
        if c.marca { cs.push(("Marca", 100., false)) } if c.ubicacion { cs.push(("Ubicación", 90., false)) } if c.vence { cs.push(("Vence", 90., false)) }
        if costos { cs.push(("Costo", 95., true)) } cs.push(("Stock", 85., true)); cs.push(("Precio", 105., true));
        let mut marcar = None;
        let (res, sel) = (&self.inv.res, &self.inv.sel);
        let r = tabla(ui, "inv", &cs, res.len(), None, |ui, f, k| { let p = &res[f]; match cs[k].0 {
            "" => { let mut m = sel.contains_key(&p.id); if ui.checkbox(&mut m, "").changed() { marcar = Some(p.id) } }
            "Código" => { ui.label(&p.codigo); } "Nombre" => { if p.favorito { let a = acento(ui); ui.colored_label(a, i::FAVORITO); } let t = p.titulo(); if p.activo { ui.label(t) } else { ui.weak(format!("{t} (baja)")) }; }
            "Categoría" => { ui.label(&p.categoria); } "Marca" => { ui.label(&p.marca); } "Ubicación" => { ui.label(&p.ubicacion); }
            "Vence" => { let v = !p.vence.is_empty() && p.vence <= util::hoy(); let t = util::fecha_ar(&p.vence); if v { let c = peligro(ui); ui.colored_label(c, t) } else { ui.label(t) }; }
            "Costo" => { ui.label(plata(p.costo)); }
            "Stock" => { let t = if p.controla { format!("{} {}", cant(p.stock), p.unidad) } else { "—".into() }; if p.controla && p.stock <= p.minimo { let c = peligro(ui); ui.colored_label(c, t) } else { ui.label(t) }; }
            _ => { ui.strong(plata(p.precio)); } } });
        if let Some(id) = marcar { if self.inv.sel.remove(&id).is_none() { self.inv.sel.insert(id, ()); } }
        else if let Some(k) = r { let p = self.inv.res[k].clone(); if edita { self.ficha(p) } else { self.avisar(format!("{} · {}", p.titulo(), util::pesos(p.precio))) } }
    }
    pub fn dialogos_inventario(&mut self, ctx: &egui::Context) {
        self.dialogo_ficha(ctx);
        if let Some(mut p) = self.inv.precios.take() {
            let mut ok = false; let n = self.inv.tot.0;
            let ab = modal(ctx, "precios", 420., |ui| {
                titulo(ui, i::DESCUENTO, "Cambiar precios"); ui.label(format!("Se aplica a los {n} productos que muestra el filtro actual."));
                campo(ui, "Porcentaje (use «-» para bajar)", &mut p.0); ui.checkbox(&mut p.1, "Cambiar también el costo");
                elegir(ui, "red", "Redondear a", &mut p.2, &[("0", "Sin redondeo"), ("1000", "$ 10"), ("5000", "$ 50"), ("10000", "$ 100")].map(|x| (x.0.to_string(), x.1.into())));
                ok = ui.add(principal(ui, i::SI, &format!("Cambiar {n} productos"))).clicked();
            });
            if ok { match util::numero(&p.0, 100, true).filter(|b| *b != 0) { Some(b) => { let r = self.s().actualizar_precios(&self.inv.f, b, p.1, p.2.parse().unwrap_or(0)); match self.ver(r) { Some(n) => { self.cambio += 1; self.avisar(format!("{n} precios actualizados")) } None => self.inv.precios = Some(p) } } None => { self.error("Escribí un porcentaje"); self.inv.precios = Some(p) } } }
            else if ab { self.inv.precios = Some(p) }
        }
        if let Some(mut e) = self.inv.etiquetas.take() {
            let mut ok = false; let marcados = self.inv.sel.len(); let n = if marcados > 0 { marcados } else { self.inv.res.len() };
            let ab = modal(ctx, "etiquetas", 420., |ui| {
                titulo(ui, i::BARRAS, "Etiquetas"); ui.label(if marcados > 0 { format!("{n} productos marcados") } else { format!("{n} productos en pantalla. Para elegir algunos, marcalos en la lista.") });
                ui.horizontal(|ui| { ui.selectable_value(&mut e.qr, false, format!("{}  Código de barras", i::BARRAS)); ui.selectable_value(&mut e.qr, true, format!("{}  QR", i::QR)); });
                ui.horizontal(|ui| { ui.selectable_value(&mut e.termica, false, "Hoja"); ui.selectable_value(&mut e.termica, true, "Impresora térmica"); });
                ui.horizontal(|ui| { ui.label("Copias"); ui.add(egui::DragValue::new(&mut e.copias).range(1..=200)); });
                if !e.termica { ui.horizontal(|ui| { ui.label("Columnas"); ui.add(egui::DragValue::new(&mut e.columnas).range(1..=8)); ui.label("Filas"); ui.add(egui::DragValue::new(&mut e.filas).range(1..=20)); }); }
                ok = ui.add(principal(ui, i::VER, "Ver etiquetas")).clicked();
            });
            if ok {
                let r = (|| { let mut v = vec![]; if marcados > 0 { for id in self.inv.sel.keys() { v.push((self.s().producto(*id)?, e.copias)) } } else { v = self.inv.res.iter().map(|p| (p.clone(), e.copias)).collect() }
                    Ok(("Etiquetas".to_string(), if e.termica { let mut l = vec![]; for (p, n) in &v { for _ in 0..*n { l.extend(formatos::etiqueta_termica(p, e.qr)?); l.push(formatos::Lt::Sep) } } Contenido::Ticket(l) } else { Contenido::Hoja(formatos::etiquetas(&v, &self.cfg, e.columnas, e.filas, e.qr)?) })) })();
                if r.is_err() { self.inv.etiquetas = Some(e) } self.previsualizar(r)
            } else if ab { self.inv.etiquetas = Some(e) }
        }
    }
    fn dialogo_ficha(&mut self, ctx: &egui::Context) {
        let Some(mut f) = self.inv.ficha.take() else { return };
        let (c, cfg, costos) = (self.cfg.campos, self.cfg.clone(), self.puede("reportes")); let nuevo = f.p.id == 0;
        let (mut ok, mut otro, mut cancelar, mut generar, mut ajustar, mut camara) = (false, false, false, false, false, false);
        let ab = modal(ctx, "ficha", 700., |ui| {
            ui.horizontal(|ui| { titulo(ui, i::INVENTARIO, if nuevo { "Producto nuevo" } else { "Producto" }); if !nuevo { ui.selectable_value(&mut f.solapa, 0, "Datos"); ui.selectable_value(&mut f.solapa, 1, "Stock"); } });
            if f.solapa == 1 {
                grande(ui, &format!("{} {}", cant(f.p.stock), f.p.unidad), 26.);
                ui.horizontal_wrapped(|ui| { campo_ancho(ui, "Stock contado", &mut f.ajuste, 120.); campo(ui, "Motivo", &mut f.motivo); ajustar = ui.add(principal(ui, i::SI, "Ajustar")).clicked(); });
                let m = &f.movs; ui.set_min_height(300.);
                tabla(ui, "movs", &[("Fecha", 120., false), ("Tipo", 100., false), ("Cantidad", 80., true), ("Queda", 80., true), ("Detalle", 0., false), ("Usuario", 90., false)], m.len(), None, |ui, r, k| { let x = &m[r]; ui.label(match k { 0 => util::fecha_ar(&x.fecha), 1 => x.tipo.clone(), 2 => cant(x.cantidad), 3 => cant(x.queda), 4 => x.nota.clone(), _ => x.usuario.clone() }); });
                return;
            }
            ui.horizontal_wrapped(|ui| {
                campo_ancho(ui, "Nombre", &mut f.p.nombre, 420.);
                elegir(ui, "cat", "Categoría", &mut f.p.categoria, &cfg.categorias.iter().chain(self.inv.listas.1.iter().filter(|x| !cfg.categorias.contains(x))).map(|x| (x.clone(), x.clone())).collect::<Vec<_>>());
                campo(ui, "Código", &mut f.p.codigo);
                generar = ui.add(boton(i::BARRAS, "Generar")).on_hover_text("Crear un código de barras propio").clicked();
                if equipo::hay_camara() { camara = ui.add(boton(i::CAMARA, "")).clicked() }
                campo(ui, "Otros códigos (separados por espacio)", &mut f.codigos);
            });
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                if costos {
                    let a = campo_ancho(ui, "Costo", &mut f.costo, 120.).changed(); let b = campo_ancho(ui, "Ganancia %", &mut f.margen, 90.).changed();
                    if (a || b) && let (Some(k), Some(m)) = (leer_plata(&f.costo), util::numero(&f.margen, 100, true)) { f.precio = plata(cfg.precio_de(k, m)) }
                }
                if campo_ancho(ui, "Precio de venta", &mut f.precio, 130.).changed() && let (Some(k), Some(p)) = (leer_plata(&f.costo), leer_plata(&f.precio)) { f.margen = margen(k, p) }
                if c.precio2 { campo_ancho(ui, "Precio mayorista", &mut f.precio2, 130.); }
                elegir(ui, "iva", "IVA %", &mut f.iva, &["21", "10,5", "27", "5", "2,5", "0", "Exento"].map(|x| (x.to_string(), x.to_string())));
            });
            ui.horizontal_wrapped(|ui| {
                elegir(ui, "uni", "Unidad", &mut f.p.unidad, &cfg.unidades.iter().map(|x| (x.clone(), x.clone())).collect::<Vec<_>>());
                if nuevo { campo_ancho(ui, "Stock inicial", &mut f.stock, 110.); }
                campo_ancho(ui, "Stock mínimo", &mut f.minimo, 110.);
                ui.vertical(|ui| { ui.checkbox(&mut f.p.controla, "Controlar stock"); ui.checkbox(&mut f.p.favorito, "Favorito"); if !nuevo { ui.checkbox(&mut f.p.activo, "Activo"); } });
            });
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                if c.marca { campo_ancho(ui, "Marca", &mut f.p.marca, 160.); } if c.talle { campo_ancho(ui, "Talle", &mut f.p.talle, 90.); } if c.color { campo_ancho(ui, "Color", &mut f.p.color, 120.); }
                if c.vence { campo_ancho(ui, "Vencimiento (dd/mm/aaaa)", &mut f.vence, 170.); } if c.lote { campo_ancho(ui, "Lote", &mut f.p.lote, 120.); } if c.ubicacion { campo_ancho(ui, "Ubicación", &mut f.p.ubicacion, 130.); }
                if c.proveedor { elegir(ui, "prov", "Proveedor", &mut f.p.proveedor_id, &std::iter::once((None, "Ninguno".into())).chain(self.inv.listas.3.iter().map(|p| (Some(p.id), p.nombre.clone()))).collect::<Vec<_>>()); }
                for e in &cfg.extras { campo_ancho(ui, e, f.p.extra.entry(e.clone()).or_default(), 150.); }
            });
            ui.separator();
            ui.horizontal_wrapped(|ui| { ok = ui.add(principal(ui, i::GUARDAR, "Guardar")).clicked(); if nuevo { otro = ui.add(boton(i::MAS, "Guardar y cargar otro")).clicked() } cancelar = ui.add(boton(i::CERRAR, "Cancelar")).clicked() });
        });
        if camara { equipo::escanear(); }
        if generar { let r = self.s().codigo_nuevo(); if let Some(c) = self.ver(r) { f.p.codigo = c } }
        if ajustar {
            let r = match leer_cant(&f.ajuste) { Some(n) if !f.motivo.trim().is_empty() => self.s().ajustar_stock(f.p.id, n, f.motivo.trim()), Some(_) => Err("Escribí el motivo del ajuste".into()), None => Err("Escribí la cantidad contada".into()) };
            if self.ver(r).is_some() { self.cambio += 1; let id = f.p.id; if let Ok(p) = self.s().producto(id) { self.ficha(p); if let Some(f) = &mut self.inv.ficha { f.solapa = 1 } } return }
        }
        if ok || otro {
            let vacio = |s: &str, f: fn(&str) -> Option<i64>, n: &str| -> ventas_nucleo::R<i64> { if s.trim().is_empty() { Ok(0) } else { f(s).ok_or_else(|| format!("{n}: «{s}» no es un número").into()) } };
            let r = (|| {
                let p = &mut f.p;
                p.costo = vacio(&f.costo, leer_plata, "Costo")?; p.precio = vacio(&f.precio, leer_plata, "Precio")?; p.precio2 = vacio(&f.precio2, leer_plata, "Precio mayorista")?; p.minimo = vacio(&f.minimo, leer_cant, "Stock mínimo")?;
                if nuevo { p.stock = vacio(&f.stock, leer_cant, "Stock")? }
                p.iva = if f.iva == "Exento" { -1 } else { util::numero(&f.iva, 100, true).unwrap_or(2100) };
                p.vence = if f.vence.trim().is_empty() { String::new() } else { util::leer_fecha(&f.vence).ok_or("El vencimiento tiene que ser día/mes/año")? };
                p.extra.retain(|_, v| !v.trim().is_empty());
                let id = self.s().guardar_producto(p)?; p.id = id;
                self.s().poner_codigos(id, &f.codigos.split_whitespace().map(String::from).collect::<Vec<_>>())
            })();
            if self.ver(r).is_some() { self.cambio += 1; self.avisar(format!("«{}» guardado", f.p.nombre)); if otro { let p = Producto { iva: f.p.iva, categoria: f.p.categoria, unidad: f.p.unidad, proveedor_id: f.p.proveedor_id, marca: f.p.marca, ..Default::default() }; self.ficha(p) } return }
            self.cambio += 1;
        }
        if ab && !cancelar && self.inv.ficha.is_none() { self.inv.ficha = Some(f) }
    }
}
