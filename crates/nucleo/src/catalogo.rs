//! Productos, clientes, proveedores y stock.
use crate::{R, Sistema, util::{self, normal}};
use rusqlite::{OptionalExtension, Row, params, types::Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Producto { pub id: i64, pub codigo: String, pub nombre: String, pub marca: String, pub categoria: String, pub proveedor_id: Option<i64>, pub costo: i64, pub precio: i64, pub precio2: i64, pub iva: i64, pub unidad: String, pub stock: i64, pub minimo: i64, pub controla: bool, pub ubicacion: String, pub vence: String, pub lote: String, pub talle: String, pub color: String, pub extra: BTreeMap<String, String>, pub favorito: bool, pub activo: bool }
impl Default for Producto { fn default() -> Self { Self { id: 0, codigo: String::new(), nombre: String::new(), marca: String::new(), categoria: String::new(), proveedor_id: None, costo: 0, precio: 0, precio2: 0, iva: 2100, unidad: "u".into(), stock: 0, minimo: 0, controla: true, ubicacion: String::new(), vence: String::new(), lote: String::new(), talle: String::new(), color: String::new(), extra: BTreeMap::new(), favorito: false, activo: true } } }
impl Producto {
    /// Nombre con talle y color, como sale en el ticket.
    pub fn titulo(&self) -> String { [&self.nombre, &self.talle, &self.color].into_iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" ") }
}
const COLS: &str = "p.id,coalesce(p.codigo,''),p.nombre,p.marca,p.categoria,p.proveedor_id,p.costo,p.precio,p.precio2,p.iva,p.unidad,p.stock,p.minimo,p.controla,p.ubicacion,p.vence,p.lote,p.talle,p.color,p.extra,p.favorito,p.activo";
fn leer(r: &Row) -> rusqlite::Result<Producto> {
    Ok(Producto { id: r.get(0)?, codigo: r.get(1)?, nombre: r.get(2)?, marca: r.get(3)?, categoria: r.get(4)?, proveedor_id: r.get(5)?, costo: r.get(6)?, precio: r.get(7)?, precio2: r.get(8)?, iva: r.get(9)?, unidad: r.get(10)?, stock: r.get(11)?, minimo: r.get(12)?, controla: r.get(13)?, ubicacion: r.get(14)?, vence: r.get(15)?, lote: r.get(16)?, talle: r.get(17)?, color: r.get(18)?, extra: serde_json::from_str(&r.get::<_, String>(19)?).unwrap_or_default(), favorito: r.get(20)?, activo: r.get(21)? })
}
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum FStock { #[default] Todos, Con, Sin, Bajo, Negativo }
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Orden { #[default] Nombre, Codigo, Categoria, PrecioAsc, PrecioDesc, StockAsc, StockDesc, Vence }
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Filtro { pub texto: String, pub categoria: String, pub marca: String, pub proveedor: Option<i64>, pub stock: FStock, pub desde: Option<i64>, pub hasta: Option<i64>, /** Vence en esta cantidad de días o ya venció. */ pub vence_dias: Option<i64>, pub inactivos: bool, pub favoritos: bool, pub orden: Orden, pub limite: i64, pub salto: i64 }

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Persona { pub id: i64, pub tipo: String, pub nombre: String, pub doc: String, pub iva: i64, pub telefono: String, pub email: String, pub direccion: String, pub notas: String, pub limite: i64, pub activo: bool, pub saldo: i64 }
impl Default for Persona { fn default() -> Self { Self { id: 0, tipo: "cliente".into(), nombre: String::new(), doc: String::new(), iva: 5, telefono: String::new(), email: String::new(), direccion: String::new(), notas: String::new(), limite: 0, activo: true, saldo: 0 } } }

#[derive(Clone, Debug)]
pub struct MovStock { pub fecha: String, pub tipo: String, pub cantidad: i64, pub queda: i64, pub nota: String, pub usuario: String }

impl Sistema {
    fn donde(&self, f: &Filtro) -> (String, Vec<Value>) {
        let (mut w, mut a) = (vec![if f.inactivos { "1=1" } else { "p.activo=1" }.to_string()], vec![]);
        for t in normal(&f.texto).split_whitespace() {
            // Una palabra con «-» delante excluye.
            let (no, t) = match t.strip_prefix('-') { Some(x) if !x.is_empty() => ("NOT ", x), _ => ("", t) };
            w.push(format!("p.busca {no}LIKE ? ESCAPE '\\'"));
            a.push(Value::Text(format!("%{}%", t.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"))));
        }
        let mut y = |c: &str, v: Value| { w.push(c.into()); a.push(v) };
        if !f.categoria.is_empty() { y("p.categoria=?", Value::Text(f.categoria.clone())) }
        if !f.marca.is_empty() { y("p.marca=?", Value::Text(f.marca.clone())) }
        if let Some(x) = f.proveedor { y("p.proveedor_id=?", Value::Integer(x)) }
        if let Some(x) = f.desde { y("p.precio>=?", Value::Integer(x)) }
        if let Some(x) = f.hasta { y("p.precio<=?", Value::Integer(x)) }
        if let Some(d) = f.vence_dias { y("p.vence<>'' AND p.vence<=?", Value::Text((chrono::Local::now().date_naive() + chrono::Duration::days(d)).to_string())) }
        match f.stock { FStock::Todos => {} FStock::Con => w.push("p.stock>0".into()), FStock::Sin => w.push("p.controla=1 AND p.stock<=0".into()), FStock::Bajo => w.push("p.controla=1 AND p.stock<=p.minimo".into()), FStock::Negativo => w.push("p.stock<0".into()) }
        if f.favoritos { w.push("p.favorito=1".into()) }
        (w.join(" AND "), a)
    }
    pub fn buscar(&self, f: &Filtro) -> R<Vec<Producto>> {
        let (w, mut a) = self.donde(f);
        let o = match f.orden { Orden::Nombre => "p.nombre COLLATE NOCASE", Orden::Codigo => "p.codigo", Orden::Categoria => "p.categoria,p.nombre COLLATE NOCASE", Orden::PrecioAsc => "p.precio", Orden::PrecioDesc => "p.precio DESC", Orden::StockAsc => "p.stock", Orden::StockDesc => "p.stock DESC", Orden::Vence => "p.vence='',p.vence" };
        a.push(Value::Integer(if f.limite > 0 { f.limite } else { -1 })); a.push(Value::Integer(f.salto));
        let mut q = self.db.prepare_cached(&format!("SELECT {COLS} FROM productos p WHERE {w} ORDER BY {o},p.id LIMIT ? OFFSET ?"))?;
        let v = q.query_map(rusqlite::params_from_iter(a), leer)?.collect::<Result<_, _>>()?;
        Ok(v)
    }
    /// Cuántos productos cumplen el filtro y cuánto valen al costo y a la venta.
    pub fn contar(&self, f: &Filtro) -> R<(i64, i64, i64)> {
        let (w, a) = self.donde(f);
        Ok(self.db.query_row(&format!("SELECT count(*),coalesce(sum(CASE WHEN p.stock>0 THEN p.stock*p.costo/1000 ELSE 0 END),0),coalesce(sum(CASE WHEN p.stock>0 THEN p.stock*p.precio/1000 ELSE 0 END),0) FROM productos p WHERE {w}"), rusqlite::params_from_iter(a), |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?)
    }
    pub fn producto(&self, id: i64) -> R<Producto> { Ok(self.db.query_row(&format!("SELECT {COLS} FROM productos p WHERE id=?"), [id], leer)?) }
    pub fn por_codigo(&self, c: &str) -> R<Option<Producto>> {
        let c = c.trim();
        if c.is_empty() { return Ok(None) }
        Ok(self.db.query_row(&format!("SELECT {COLS} FROM productos p WHERE p.id=coalesce((SELECT id FROM productos WHERE codigo=?1),(SELECT producto_id FROM codigos WHERE codigo=?1))"), [c], leer).optional()?)
    }
    /// Lo que se lee con el escáner: código del producto, código adicional o etiqueta de balanza. Devuelve también la cantidad.
    pub fn escanear(&self, c: &str) -> R<Option<(Producto, i64)>> {
        let c = c.trim();
        if let Some(p) = self.por_codigo(c)? { return Ok(p.activo.then_some((p, 1000))) }
        let b = self.config()?.balanza;
        if b.activa && c.len() == 13 && c.bytes().all(|x| x.is_ascii_digit()) && !b.prefijo.is_empty() && c.starts_with(&b.prefijo) && b.prefijo.len() + b.digitos < 12 && util::ean_control(&c[..12]).to_string() == c[12..] {
            let i = b.prefijo.len();
            let cod = &c[i..i + b.digitos];
            let v: i64 = c[i + b.digitos..12].parse()?;
            let p = match self.por_codigo(cod)? { Some(p) => Some(p), None => self.por_codigo(cod.trim_start_matches('0'))? };
            if let Some(p) = p.filter(|p| p.activo) {
                // Con importe impreso, el valor viene en pesos enteros.
                let q = if b.importe { if p.precio == 0 { return Err("El producto pesado no tiene precio".into()) } util::divr(v as i128 * 100 * 1000, p.precio as i128) } else { v };
                return Ok(Some((p, q)));
            }
        }
        Ok(None)
    }
    pub fn codigos(&self, id: i64) -> R<Vec<String>> { let mut q = self.db.prepare("SELECT codigo FROM codigos WHERE producto_id=? ORDER BY rowid")?; let v = q.query_map([id], |r| r.get(0))?.collect::<Result<_, _>>()?; Ok(v) }
    pub fn poner_codigos(&self, id: i64, v: &[String]) -> R<()> {
        let tx = self.tx()?;
        tx.execute("DELETE FROM codigos WHERE producto_id=?", [id])?;
        for c in v.iter().map(|c| c.trim()).filter(|c| !c.is_empty()) {
            if self.por_codigo(c)?.is_some() { return Err(format!("El código {c} ya está en uso").into()) }
            tx.execute("INSERT INTO codigos VALUES(?,?)", params![c, id])?;
        }
        tx.commit()?;
        self.reindexar(id)
    }
    pub(crate) fn reindexar(&self, id: i64) -> R<()> {
        let p = self.producto(id)?;
        let prov: String = match p.proveedor_id { Some(i) => self.db.query_row("SELECT nombre FROM personas WHERE id=?", [i], |r| r.get(0)).optional()?.unwrap_or_default(), None => String::new() };
        let mut t = [&p.codigo, &p.nombre, &p.marca, &p.categoria, &prov, &p.ubicacion, &p.lote, &p.talle, &p.color].map(|s| s.as_str()).join(" ");
        for x in p.extra.values().cloned().chain(self.codigos(id)?) { t += " "; t += &x }
        self.db.prepare_cached("UPDATE productos SET busca=? WHERE id=?")?.execute(params![normal(&t), id])?;
        Ok(())
    }
    /// Guarda el producto. El stock solo se toma al crearlo: después cambia con movimientos, para que quede el registro.
    pub fn guardar_producto(&self, p: &Producto) -> R<i64> {
        if p.nombre.trim().is_empty() { return Err("Falta el nombre del producto".into()) }
        if p.precio < 0 || p.costo < 0 || p.precio2 < 0 { return Err("Los precios no pueden ser negativos".into()) }
        let cod = Some(p.codigo.trim()).filter(|c| !c.is_empty());
        if let Some(c) = cod && let Some(o) = self.por_codigo(c)? && o.id != p.id { return Err(format!("El código {c} ya es de «{}»", o.nombre).into()) }
        let v = params![cod, p.nombre.trim(), p.marca.trim(), p.categoria.trim(), p.proveedor_id, p.costo, p.precio, p.precio2, p.iva, p.unidad, p.minimo, p.controla, p.ubicacion.trim(), p.vence, p.lote.trim(), p.talle.trim(), p.color.trim(), serde_json::to_string(&p.extra)?, p.favorito, p.activo, p.id];
        let id = if p.id == 0 {
            self.db.prepare_cached("INSERT INTO productos(codigo,nombre,marca,categoria,proveedor_id,costo,precio,precio2,iva,unidad,minimo,controla,ubicacion,vence,lote,talle,color,extra,favorito,activo) SELECT ?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20 WHERE ?21=0")?.execute(v)?;
            let id = self.db.last_insert_rowid();
            if p.stock != 0 { self.mover_stock(id, p.stock, "Inicial", "Alta del producto")? }
            id
        } else {
            self.db.prepare_cached("UPDATE productos SET codigo=?1,nombre=?2,marca=?3,categoria=?4,proveedor_id=?5,costo=?6,precio=?7,precio2=?8,iva=?9,unidad=?10,minimo=?11,controla=?12,ubicacion=?13,vence=?14,lote=?15,talle=?16,color=?17,extra=?18,favorito=?19,activo=?20 WHERE id=?21")?.execute(v)?;
            p.id
        };
        self.reindexar(id)?;
        Ok(id)
    }
    /// Suma (o resta) stock y deja el movimiento registrado.
    pub fn mover_stock(&self, id: i64, cantidad: i64, tipo: &str, nota: &str) -> R<()> {
        let q: i64 = self.db.prepare_cached("UPDATE productos SET stock=stock+? WHERE id=? RETURNING stock")?.query_row(params![cantidad, id], |r| r.get(0))?;
        self.db.prepare_cached("INSERT INTO mov_stock(producto_id,fecha,tipo,cantidad,queda,nota,usuario_id) VALUES(?,?,?,?,?,?,?)")?.execute(params![id, util::ahora(), tipo, cantidad, q, nota, self.usuario])?;
        Ok(())
    }
    pub fn ajustar_stock(&self, id: i64, nuevo: i64, nota: &str) -> R<()> {
        let tx = self.tx()?;
        let a = self.producto(id)?.stock;
        if a != nuevo { self.mover_stock(id, nuevo - a, "Ajuste", nota)? }
        tx.commit()?; Ok(())
    }
    pub fn movimientos_stock(&self, id: i64) -> R<Vec<MovStock>> {
        let mut q = self.db.prepare("SELECT m.fecha,m.tipo,m.cantidad,m.queda,m.nota,coalesce(u.nombre,'') FROM mov_stock m LEFT JOIN usuarios u ON u.id=m.usuario_id WHERE producto_id=? ORDER BY m.id DESC LIMIT 200")?;
        let v = q.query_map([id], |r| Ok(MovStock { fecha: r.get(0)?, tipo: r.get(1)?, cantidad: r.get(2)?, queda: r.get(3)?, nota: r.get(4)?, usuario: r.get(5)? }))?.collect::<Result<_, _>>()?; Ok(v)
    }
    /// Cambia precios de todo lo filtrado en un porcentaje (centésimas). Devuelve cuántos tocó.
    pub fn actualizar_precios(&self, f: &Filtro, bp: i64, costo: bool, redondeo: i64) -> R<usize> {
        if bp <= -10_000 { return Err("Ese porcentaje dejaría los precios en cero".into()) }
        let tx = self.tx()?;
        let v = self.buscar(&Filtro { limite: 0, salto: 0, ..f.clone() })?;
        let r = |x: i64| { let n = x + util::porc(x, bp); if redondeo > 1 { util::divr(n as i128, redondeo as i128) * redondeo } else { n } };
        for p in &v { self.db.prepare_cached("UPDATE productos SET precio=?,precio2=?,costo=? WHERE id=?")?.execute(params![r(p.precio), r(p.precio2), if costo { p.costo + util::porc(p.costo, bp) } else { p.costo }, p.id])?; }
        self.auditar("Cambio masivo de precios", &format!("{} productos, {} %", v.len(), util::plata(bp)))?;
        tx.commit()?; Ok(v.len())
    }
    /// Valores distintos de una columna de texto, para los desplegables.
    pub fn distintos(&self, col: &str) -> R<Vec<String>> {
        let col = match col { "marca" => "marca", _ => "categoria" };
        let mut q = self.db.prepare(&format!("SELECT DISTINCT {col} FROM productos WHERE {col}<>'' AND activo=1 ORDER BY 1 LIMIT 500"))?; let v = q.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?; Ok(v)
    }
    /// Código interno EAN-13 libre, con prefijo 29 (uso interno del comercio).
    pub fn codigo_nuevo(&self) -> R<String> {
        let mut n: i64 = self.db.query_row("SELECT coalesce(max(id),0)+1 FROM productos", [], |r| r.get(0))?;
        loop { let b = format!("29{n:010}"); let c = format!("{b}{}", util::ean_control(&b)); if self.por_codigo(&c)?.is_none() { return Ok(c) } n += 1 }
    }

    pub fn personas(&self, tipo: &str, texto: &str) -> R<Vec<Persona>> {
        let mut q = self.db.prepare_cached("SELECT id,tipo,nombre,doc,iva,telefono,email,direccion,notas,limite,activo,(SELECT coalesce(sum(monto),0) FROM cuenta WHERE persona_id=p.id) FROM personas p WHERE tipo=? AND activo=1 AND busca LIKE '%'||?||'%' ORDER BY nombre COLLATE NOCASE LIMIT 1000")?;
        let v = q.query_map(params![tipo, normal(texto)], persona)?.collect::<Result<_, _>>()?; Ok(v)
    }
    pub fn persona(&self, id: i64) -> R<Persona> { Ok(self.db.query_row("SELECT id,tipo,nombre,doc,iva,telefono,email,direccion,notas,limite,activo,(SELECT coalesce(sum(monto),0) FROM cuenta WHERE persona_id=p.id) FROM personas p WHERE id=?", [id], persona)?) }
    pub fn guardar_persona(&self, p: &Persona) -> R<i64> {
        if p.nombre.trim().is_empty() { return Err("Falta el nombre".into()) }
        let d = util::solo_digitos(&p.doc);
        if d.len() == 11 && !util::cuit_valido(&d) { return Err("El CUIT no es válido: revisá los números".into()) }
        if !d.is_empty() && d.len() != 11 && !(6..=8).contains(&d.len()) { return Err("El documento tiene que ser un DNI o un CUIT/CUIL de 11 números".into()) }
        if matches!(p.iva, 1 | 6 | 13) && d.len() != 11 { return Err("Un inscripto o monotributista necesita CUIT".into()) }
        let b = normal(&format!("{} {d} {} {}", p.nombre, p.telefono, p.email));
        if p.id == 0 {
            self.db.execute("INSERT INTO personas(tipo,nombre,doc,iva,telefono,email,direccion,notas,limite,activo,busca) VALUES(?,?,?,?,?,?,?,?,?,?,?)", params![p.tipo, p.nombre.trim(), d, p.iva, p.telefono, p.email, p.direccion, p.notas, p.limite, p.activo, b])?;
            Ok(self.db.last_insert_rowid())
        } else {
            self.db.execute("UPDATE personas SET nombre=?,doc=?,iva=?,telefono=?,email=?,direccion=?,notas=?,limite=?,activo=?,busca=? WHERE id=?", params![p.nombre.trim(), d, p.iva, p.telefono, p.email, p.direccion, p.notas, p.limite, p.activo, b, p.id])?;
            Ok(p.id)
        }
    }
    /// Movimientos de la cuenta corriente: fecha, detalle, monto. Positivo es deuda.
    pub fn cuenta(&self, id: i64) -> R<Vec<(String, String, i64)>> { let mut q = self.db.prepare("SELECT fecha,detalle,monto FROM cuenta WHERE persona_id=? ORDER BY id DESC LIMIT 500")?; let v = q.query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?; Ok(v) }
}
fn persona(r: &Row) -> rusqlite::Result<Persona> { Ok(Persona { id: r.get(0)?, tipo: r.get(1)?, nombre: r.get(2)?, doc: r.get(3)?, iva: r.get(4)?, telefono: r.get(5)?, email: r.get(6)?, direccion: r.get(7)?, notas: r.get(8)?, limite: r.get(9)?, activo: r.get(10)?, saldo: r.get(11)? }) }
