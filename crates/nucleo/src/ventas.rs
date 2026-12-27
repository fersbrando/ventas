//! Comprobantes: venta, presupuesto, remito, recibo, devolución, compra y pago a proveedor.
use crate::{R, Sistema, catalogo::Persona, config::Clase, util};
use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum Tipo { #[default] Venta, Presupuesto, Remito, Recibo, Devolucion, Compra, Pago }
impl Tipo {
    pub const TODOS: [Tipo; 7] = [Tipo::Venta, Tipo::Presupuesto, Tipo::Remito, Tipo::Recibo, Tipo::Devolucion, Tipo::Compra, Tipo::Pago];
    pub fn txt(self) -> &'static str { match self { Tipo::Venta => "venta", Tipo::Presupuesto => "presupuesto", Tipo::Remito => "remito", Tipo::Recibo => "recibo", Tipo::Devolucion => "devolucion", Tipo::Compra => "compra", Tipo::Pago => "pago" } }
    pub fn nombre(self) -> &'static str { match self { Tipo::Venta => "Venta", Tipo::Presupuesto => "Presupuesto", Tipo::Remito => "Remito", Tipo::Recibo => "Recibo", Tipo::Devolucion => "Nota de crédito", Tipo::Compra => "Compra", Tipo::Pago => "Orden de pago" } }
    fn de(s: &str) -> Tipo { Self::TODOS.into_iter().find(|t| t.txt() == s).unwrap_or_default() }
    /// Hacia dónde mueve el stock y la caja.
    fn signos(self) -> (i64, i64) { match self { Tipo::Venta => (-1, 1), Tipo::Devolucion => (1, -1), Tipo::Compra => (1, -1), Tipo::Recibo => (0, 1), Tipo::Pago => (0, -1), Tipo::Remito => (-1, 0), Tipo::Presupuesto => (0, 0) } }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Item { pub producto_id: Option<i64>, pub codigo: String, pub nombre: String, pub cantidad: i64, pub unidad: String, pub precio: i64, pub costo: i64, pub iva: i64, pub descuento: i64 }
impl Item {
    pub fn de(p: &crate::catalogo::Producto, cantidad: i64) -> Self { Self { producto_id: Some(p.id), codigo: p.codigo.clone(), nombre: p.titulo(), cantidad, unidad: p.unidad.clone(), precio: p.precio, costo: p.costo, iva: p.iva, descuento: 0 } }
    pub fn total(&self) -> i64 { util::divr(self.precio as i128 * self.cantidad as i128, 1000) - self.descuento }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Pago { pub medio: String, pub clase: Clase, pub monto: i64, pub referencia: String }
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Nuevo { pub tipo: Tipo, pub persona: Option<Persona>, pub items: Vec<Item>, /** Descuento (−) o recargo (+) sobre el total. */ pub ajuste: i64, pub pagos: Vec<Pago>, pub nota: String, pub relacion: Option<i64>, /** Remito: si descuenta stock. */ pub mueve_stock: bool }
#[derive(Clone, Debug)]
pub struct Comprobante { pub id: i64, pub tipo: Tipo, pub numero: i64, pub fecha: String, pub persona: Option<Persona>, pub usuario: String, pub bruto: i64, pub ajuste: i64, pub total: i64, pub nota: String, pub anulado: Option<String>, pub relacion: Option<i64>, pub cbte_tipo: Option<i64>, pub pto_vta: Option<i64>, pub cbte_nro: Option<i64>, pub cae: Option<String>, pub cae_vence: Option<String>, pub arca_estado: String, pub arca_error: String, pub arca_fecha: Option<String>, pub items: Vec<Item>, pub pagos: Vec<Pago> }
impl Comprobante {
    pub fn titulo(&self) -> String {
        match (&self.cae, self.cbte_tipo) { (Some(_), Some(t)) => format!("{} {:05}-{:08}", crate::arca::nombre_cbte(t), self.pto_vta.unwrap_or(0), self.cbte_nro.unwrap_or(0)), _ => format!("{} {:08}", self.tipo.nombre(), self.numero) }
    }
}
const COLS: &str = "c.id,c.tipo,c.numero,c.fecha,c.persona,coalesce(u.nombre,''),c.bruto,c.ajuste,c.total,c.nota,c.anulado,c.relacion,c.cbte_tipo,c.pto_vta,c.cbte_nro,c.cae,c.cae_vence,c.arca_estado,c.arca_error,c.arca_fecha FROM comprobantes c LEFT JOIN usuarios u ON u.id=c.usuario_id";
fn leer(r: &Row) -> rusqlite::Result<Comprobante> {
    Ok(Comprobante { id: r.get(0)?, tipo: Tipo::de(&r.get::<_, String>(1)?), numero: r.get(2)?, fecha: r.get(3)?, persona: serde_json::from_str(&r.get::<_, String>(4)?).ok().filter(|p: &Persona| p.id > 0), usuario: r.get(5)?, bruto: r.get(6)?, ajuste: r.get(7)?, total: r.get(8)?, nota: r.get(9)?, anulado: r.get(10)?, relacion: r.get(11)?, cbte_tipo: r.get(12)?, pto_vta: r.get(13)?, cbte_nro: r.get(14)?, cae: r.get(15)?, cae_vence: r.get(16)?, arca_estado: r.get(17)?, arca_error: r.get(18)?, arca_fecha: r.get(19)?, items: vec![], pagos: vec![] })
}
fn clase(s: &str) -> Clase { [Clase::Efectivo, Clase::Tarjeta, Clase::Transferencia, Clase::MercadoPago, Clase::Cuenta].into_iter().find(|c| c.txt() == s).unwrap_or(Clase::Otro) }

#[derive(Clone, Default, PartialEq, Debug)]
pub struct FiltroC { pub tipo: Option<Tipo>, pub desde: String, pub hasta: String, pub texto: String, pub sin_cae: bool }

impl Sistema {
    pub fn emitir(&self, n: &Nuevo) -> R<i64> {
        let tx = self.tx()?;
        let id = self.emitir_en(n)?;
        tx.commit()?; Ok(id)
    }
    fn emitir_en(&self, n: &Nuevo) -> R<i64> {
        let cfg = self.config()?;
        let (s_stock, s_caja) = n.tipo.signos();
        let lleva_items = !matches!(n.tipo, Tipo::Recibo | Tipo::Pago);
        if lleva_items && n.items.is_empty() { return Err("No hay productos cargados".into()) }
        if n.items.iter().any(|i| i.cantidad <= 0 || i.precio < 0 || i.descuento < 0 || i.total() < 0) { return Err("Hay un renglón con cantidad, precio o descuento inválido".into()) }
        let suma_pagos: i64 = n.pagos.iter().map(|p| p.monto).sum();
        let bruto: i64 = if lleva_items { n.items.iter().map(Item::total).sum() } else { suma_pagos };
        let total = bruto + n.ajuste;
        if total < 0 { return Err("El descuento supera al total".into()) }
        if !lleva_items && total == 0 { return Err("Indicá el importe".into()) }
        if n.pagos.iter().any(|p| p.monto < 0) { return Err("Hay un pago con importe negativo".into()) }
        if s_caja != 0 && suma_pagos != total { return Err(format!("Los pagos suman {} y el total es {}", util::pesos(suma_pagos), util::pesos(total)).into()) }
        let sesion = self.sesion()?.map(|s| s.id);
        let cuenta: i64 = n.pagos.iter().filter(|p| p.clase == Clase::Cuenta).map(|p| p.monto).sum();
        if s_caja != 0 && suma_pagos > cuenta && sesion.is_none() { return Err("La caja está cerrada: abrila para poder cobrar o pagar".into()) }
        if !lleva_items && cuenta > 0 { return Err("Un recibo no se puede pagar con cuenta corriente".into()) }
        if (cuenta > 0 || !lleva_items) && n.persona.as_ref().is_none_or(|p| p.id == 0) { return Err("Elegí la persona para usar su cuenta corriente".into()) }
        if let Some(p) = &n.persona && n.tipo == Tipo::Venta && cuenta > 0 {
            let a = self.persona(p.id)?;
            if a.limite > 0 && a.saldo + cuenta > a.limite { return Err(format!("{} supera su límite de cuenta corriente ({})", a.nombre, util::pesos(a.limite)).into()) }
        }
        let num: i64 = self.db.query_row("SELECT coalesce(max(numero),0)+1 FROM comprobantes WHERE tipo=?", [n.tipo.txt()], |r| r.get(0))?;
        let f = util::ahora();
        self.db.execute("INSERT INTO comprobantes(tipo,numero,fecha,persona_id,persona,usuario_id,sesion_id,bruto,ajuste,total,nota,relacion) VALUES(?,?,?,?,?,?,?,?,?,?,?,?)",
            params![n.tipo.txt(), num, f, n.persona.as_ref().map(|p| p.id).filter(|i| *i > 0), serde_json::to_string(&n.persona.clone().unwrap_or_default())?, self.usuario, sesion, bruto, n.ajuste, total, n.nota, n.relacion])?;
        let id = self.db.last_insert_rowid();
        let det = format!("{} {num:08}", n.tipo.nombre());
        for i in &n.items {
            self.db.prepare_cached("INSERT INTO items(comprobante_id,producto_id,codigo,nombre,cantidad,unidad,precio,costo,iva,descuento,total) VALUES(?,?,?,?,?,?,?,?,?,?,?)")?
                .execute(params![id, i.producto_id, i.codigo, i.nombre, i.cantidad, i.unidad, i.precio, i.costo, i.iva, i.descuento, i.total()])?;
            let Some(p) = i.producto_id else { continue };
            if s_stock == 0 || (n.tipo == Tipo::Remito && !n.mueve_stock) { continue }
            let p = self.producto(p)?;
            if !p.controla { continue }
            if s_stock < 0 && !cfg.vender_sin_stock && p.stock < i.cantidad { return Err(format!("No alcanza el stock de «{}»: quedan {} {}", p.nombre, util::cant(p.stock), p.unidad).into()) }
            self.mover_stock(p.id, s_stock * i.cantidad, n.tipo.nombre(), &det)?;
        }
        for p in n.pagos.iter().filter(|p| p.monto > 0) {
            self.db.execute("INSERT INTO pagos(comprobante_id,medio,clase,monto,ref) VALUES(?,?,?,?,?)", params![id, p.medio, p.clase.txt(), p.monto, p.referencia])?;
            if s_caja != 0 && p.clase != Clase::Cuenta { self.mov_caja(sesion.unwrap_or(0), n.tipo.nombre(), &p.medio, p.clase == Clase::Efectivo, s_caja * p.monto, &det, Some(id))? }
        }
        if let Some(p) = n.persona.as_ref().filter(|p| p.id > 0) {
            // Venta y compra a cuenta suman deuda; devolución, recibo y pago la bajan.
            let m = match n.tipo { Tipo::Venta | Tipo::Compra => cuenta, Tipo::Devolucion => -cuenta, Tipo::Recibo | Tipo::Pago => -total, _ => 0 };
            if m != 0 { self.db.execute("INSERT INTO cuenta(persona_id,fecha,detalle,monto,comprobante_id) VALUES(?,?,?,?,?)", params![p.id, f, det, m, id])?; }
        }
        Ok(id)
    }
    /// Compra a proveedor: además de sumar stock, actualiza el costo y, si se pide, el precio con el margen que ya tenía.
    pub fn comprar(&self, n: &Nuevo, actualizar_precio: bool) -> R<i64> {
        self.exigir("compras")?;
        if n.tipo != Tipo::Compra { return Err("No es una compra".into()) }
        let cfg = self.config()?;
        let tx = self.tx()?;
        let id = self.emitir_en(n)?;
        for i in &n.items {
            let Some(p) = i.producto_id else { continue };
            let p = self.producto(p)?;
            if i.precio == 0 || i.precio == p.costo { continue }
            let precio = if actualizar_precio { cfg.precio_de(i.precio, if p.costo > 0 && p.precio > 0 { util::divr((p.precio - p.costo) as i128 * 10_000, p.costo as i128) } else { cfg.margen_defecto }) } else { p.precio };
            self.db.execute("UPDATE productos SET costo=?,precio=? WHERE id=?", params![i.precio, precio, p.id])?;
        }
        tx.commit()?; Ok(id)
    }
    pub fn comprobante(&self, id: i64) -> R<Comprobante> {
        let mut c = self.db.query_row(&format!("SELECT {COLS} WHERE c.id=?"), [id], leer)?;
        c.items = self.db.prepare_cached("SELECT producto_id,codigo,nombre,cantidad,unidad,precio,costo,iva,descuento FROM items WHERE comprobante_id=? ORDER BY id")?
            .query_map([id], |r| Ok(Item { producto_id: r.get(0)?, codigo: r.get(1)?, nombre: r.get(2)?, cantidad: r.get(3)?, unidad: r.get(4)?, precio: r.get(5)?, costo: r.get(6)?, iva: r.get(7)?, descuento: r.get(8)? }))?.collect::<Result<_, _>>()?;
        c.pagos = self.db.prepare_cached("SELECT medio,clase,monto,ref FROM pagos WHERE comprobante_id=? ORDER BY id")?
            .query_map([id], |r| Ok(Pago { medio: r.get(0)?, clase: clase(&r.get::<_, String>(1)?), monto: r.get(2)?, referencia: r.get(3)? }))?.collect::<Result<_, _>>()?;
        Ok(c)
    }
    /// Listado sin renglones ni pagos.
    pub fn comprobantes(&self, f: &FiltroC, limite: i64) -> R<Vec<Comprobante>> {
        let t = format!("%{}%", f.texto.trim());
        let mut q = self.db.prepare_cached(&format!("SELECT {COLS} WHERE (?1='' OR c.tipo=?1) AND c.fecha>=?2 AND (?3='' OR c.fecha<=?3||' 99') AND (?4='%%' OR printf('%08d',c.numero) LIKE ?4 OR printf('%08d',c.cbte_nro) LIKE ?4 OR json_extract(c.persona,'$.nombre') LIKE ?4 OR c.nota LIKE ?4 OR EXISTS(SELECT 1 FROM items i WHERE i.comprobante_id=c.id AND (i.nombre LIKE ?4 OR i.codigo LIKE ?4))) AND (?5=0 OR (c.arca_estado IN('pendiente','error') AND c.cae IS NULL)) ORDER BY c.id DESC LIMIT ?6"))?;
        let v = q.query_map(params![f.tipo.map_or("", Tipo::txt), f.desde, f.hasta, t, f.sin_cae, limite], leer)?.collect::<Result<_, _>>()?; Ok(v)
    }
    /// Cantidad que todavía se puede devolver de cada renglón de una venta.
    pub fn devolvible(&self, id: i64) -> R<Vec<i64>> {
        let c = self.comprobante(id)?;
        let mut dev: Vec<Item> = vec![];
        let ids: Vec<i64> = self.db.prepare("SELECT id FROM comprobantes WHERE tipo='devolucion' AND relacion=? AND anulado IS NULL")?.query_map([id], |r| r.get(0))?.collect::<Result<_, _>>()?;
        for i in ids { dev.extend(self.comprobante(i)?.items) }
        Ok(c.items.iter().map(|i| {
            let mut q = i.cantidad;
            for d in dev.iter_mut().filter(|d| d.producto_id == i.producto_id && d.nombre == i.nombre && d.precio == i.precio) { let x = d.cantidad.min(q); d.cantidad -= x; q -= x }
            q
        }).collect())
    }
    /// Devolución total o parcial. `cant` es lo que se devuelve de cada renglón. Sin `medio`, el dinero vuelve por donde entró.
    pub fn devolver(&self, id: i64, cant: &[i64], medio: Option<(String, Clase)>, motivo: &str) -> R<i64> {
        self.exigir("anular")?;
        let tx = self.tx()?;
        let c = self.comprobante(id)?;
        if c.tipo != Tipo::Venta || c.anulado.is_some() { return Err("Solo se pueden devolver ventas vigentes".into()) }
        self.sin_tramite(&c)?;
        let max = self.devolvible(id)?;
        if cant.len() != max.len() || cant.iter().zip(&max).any(|(a, b)| *a < 0 || a > b) { return Err("La cantidad supera lo que queda por devolver".into()) }
        let items: Vec<Item> = c.items.iter().zip(cant).filter(|x| *x.1 > 0).map(|(i, q)| Item { cantidad: *q, descuento: util::divr(i.descuento as i128 * *q as i128, i.cantidad as i128), ..i.clone() }).collect();
        let bruto: i64 = items.iter().map(Item::total).sum();
        let (dev, dev_n): (i64, i64) = self.db.query_row("SELECT coalesce(sum(total),0),count(*) FROM comprobantes WHERE tipo='devolucion' AND relacion=? AND anulado IS NULL", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let todo = cant == max.as_slice();
        // La última devolución lleva el resto exacto, así los redondeos no dejan centavos sueltos.
        let total = if todo { c.total - dev } else { bruto + if c.bruto > 0 { util::divr(c.ajuste as i128 * bruto as i128, c.bruto as i128) } else { 0 } };
        let pagos = match medio {
            Some((medio, clase)) => vec![Pago { medio, clase, monto: total, referencia: String::new() }],
            None if todo && dev_n == 0 => c.pagos.clone(),
            None => {
                let mut r = total;
                let s: i64 = c.pagos.iter().map(|p| p.monto).sum::<i64>().max(1);
                let n = c.pagos.len();
                c.pagos.iter().enumerate().map(|(k, p)| { let m = if k + 1 == n { r } else { util::divr(total as i128 * p.monto as i128, s as i128).min(r) }; r -= m; Pago { monto: m, ..p.clone() } }).collect()
            }
        };
        let n = self.emitir_en(&Nuevo { tipo: Tipo::Devolucion, persona: c.persona.clone(), items, ajuste: total - bruto, pagos, nota: motivo.into(), relacion: Some(id), mueve_stock: true })?;
        self.auditar("Devolución", &format!("{}: {motivo}", c.titulo()))?;
        tx.commit()?; Ok(n)
    }
    fn sin_tramite(&self, c: &Comprobante) -> R<()> {
        if c.cae.is_none() && c.cbte_nro.is_some() { return Err("ARCA todavía no confirmó esta factura. Reintentá la autorización antes de anularla.".into()) }
        Ok(())
    }
    /// Anula. Si tiene CAE no se puede borrar ante ARCA: emite la nota de crédito por lo que falta devolver y devuelve su id.
    pub fn anular(&self, id: i64, motivo: &str) -> R<Option<i64>> {
        self.exigir("anular")?;
        if motivo.trim().is_empty() { return Err("Escribí el motivo de la anulación".into()) }
        let c = self.comprobante(id)?;
        if c.anulado.is_some() { return Err("Ya estaba anulado".into()) }
        self.sin_tramite(&c)?;
        if c.cae.is_some() {
            if c.tipo != Tipo::Venta { return Err("Una nota de crédito autorizada por ARCA no se puede anular".into()) }
            let d = self.devolvible(id)?;
            if d.iter().all(|x| *x == 0) { return Err("Esta venta ya se devolvió por completo".into()) }
            return Ok(Some(self.devolver(id, &d, None, motivo)?));
        }
        let tx = self.tx()?;
        let dev: i64 = self.db.query_row("SELECT count(*) FROM comprobantes WHERE relacion=? AND anulado IS NULL AND tipo='devolucion'", [id], |r| r.get(0))?;
        if dev > 0 { return Err("Tiene devoluciones: anulalas primero".into()) }
        // Marca primero: si otra ventana la anuló recién, no se revierte dos veces.
        if self.db.execute("UPDATE comprobantes SET anulado=? WHERE id=? AND anulado IS NULL", params![format!("{} · {}", util::ahora(), motivo.trim()), id])? == 0 { return Err("Ya estaba anulado".into()) }
        let det = format!("Anulación {}", c.titulo());
        // Se revierte lo que realmente se movió, no lo que se movería hoy.
        let nota = format!("{} {:08}", c.tipo.nombre(), c.numero);
        let ms: Vec<(i64, i64)> = self.db.prepare("SELECT producto_id,sum(cantidad) FROM mov_stock WHERE nota=? AND tipo=? GROUP BY producto_id")?.query_map(params![nota, c.tipo.nombre()], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        for (p, q) in ms { self.mover_stock(p, -q, "Anulación", &det)? }
        let mc: Vec<(String, bool, i64)> = self.db.prepare("SELECT medio,efectivo,monto FROM mov_caja WHERE comprobante_id=?")?.query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
        if !mc.is_empty() {
            let s = self.sesion()?.ok_or("La caja está cerrada: abrila para devolver el dinero")?;
            for (m, e, x) in mc { self.mov_caja(s.id, "Anulación", &m, e, -x, &det, Some(id))? }
        }
        self.db.execute("INSERT INTO cuenta(persona_id,fecha,detalle,monto,comprobante_id) SELECT persona_id,?,?,-monto,comprobante_id FROM cuenta WHERE comprobante_id=?", params![util::ahora(), det, id])?;
        self.auditar("Anulación", &format!("{}: {motivo}", c.titulo()))?;
        tx.commit()?; Ok(None)
    }
    pub fn pausar(&self, nombre: &str, n: &Nuevo) -> R<i64> { self.db.execute("INSERT INTO pausadas(fecha,nombre,contenido) VALUES(?,?,?)", params![util::ahora(), nombre, serde_json::to_string(n)?])?; Ok(self.db.last_insert_rowid()) }
    /// Registra una venta que estaba en espera y la saca de la espera, todo junto: no puede cobrarse dos veces ni perderse.
    pub fn emitir_pausada(&self, id: i64, n: &Nuevo) -> R<i64> {
        let tx = self.tx()?;
        if tx.execute("DELETE FROM pausadas WHERE id=?", [id])? == 0 { return Err("Ese cobro ya se registró".into()) }
        let v = self.emitir_en(n)?;
        tx.commit()?; Ok(v)
    }
    pub fn cambiar_pausada(&self, id: i64, n: &Nuevo) -> R<()> { self.db.execute("UPDATE pausadas SET contenido=? WHERE id=?", params![serde_json::to_string(n)?, id])?; Ok(()) }
    pub fn quitar_pausada(&self, id: i64) -> R<()> { self.db.execute("DELETE FROM pausadas WHERE id=?", [id])?; Ok(()) }
    pub fn pausadas(&self) -> R<Vec<(i64, String, String)>> { let mut q = self.db.prepare("SELECT id,fecha,nombre FROM pausadas ORDER BY id")?; let v = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?; Ok(v) }
    pub fn retomar(&self, id: i64) -> R<Nuevo> {
        let s: Option<String> = self.db.query_row("DELETE FROM pausadas WHERE id=? RETURNING contenido", [id], |r| r.get(0)).optional()?;
        Ok(serde_json::from_str(&s.ok_or("Esa venta ya se retomó")?)?)
    }
}
