//! Sesiones de caja: apertura, movimientos, cierre parcial (X) y cierre (Z).
use crate::{R, Sistema, util};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug)]
pub struct Sesion { pub id: i64, pub abierta: String, pub usuario: String, pub inicial: i64, pub cerrada: Option<String>, pub contado: Option<i64>, pub esperado: Option<i64>, pub nota: String }
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Resumen { pub sesion: i64, pub abierta: String, pub usuario: String, pub hasta: String, pub cerrada: bool, pub inicial: i64, pub ventas: i64, pub ventas_total: i64, pub devoluciones: i64, pub anuladas: i64, pub medios: Vec<(String, i64)>, pub tipos: Vec<(String, i64)>, pub esperado: i64, pub contado: Option<i64>, pub nota: String }
#[derive(Clone, Debug)]
pub struct MovCaja { pub fecha: String, pub tipo: String, pub medio: String, pub monto: i64, pub nota: String, pub usuario: String }

fn leer(r: &rusqlite::Row) -> rusqlite::Result<Sesion> { Ok(Sesion { id: r.get(0)?, abierta: r.get(1)?, usuario: r.get(2)?, inicial: r.get(3)?, cerrada: r.get(4)?, contado: r.get(5)?, esperado: r.get(6)?, nota: r.get(7)? }) }
const COLS: &str = "s.id,s.abierta,coalesce(u.nombre,''),s.inicial,s.cerrada,s.contado,s.esperado,s.nota FROM sesiones s LEFT JOIN usuarios u ON u.id=s.usuario_id";

impl Sistema {
    pub fn sesion(&self) -> R<Option<Sesion>> { Ok(self.db.query_row(&format!("SELECT {COLS} WHERE s.cerrada IS NULL ORDER BY s.id DESC LIMIT 1"), [], leer).optional()?) }
    pub fn sesiones(&self) -> R<Vec<Sesion>> { let mut q = self.db.prepare(&format!("SELECT {COLS} ORDER BY s.id DESC LIMIT 200"))?; let v = q.query_map([], leer)?.collect::<Result<_, _>>()?; Ok(v) }
    pub fn abrir_caja(&self, inicial: i64) -> R<i64> {
        self.exigir("caja")?;
        if inicial < 0 { return Err("El importe inicial no puede ser negativo".into()) }
        let tx = self.tx()?;
        if self.sesion()?.is_some() { return Err("La caja ya está abierta".into()) }
        self.db.execute("INSERT INTO sesiones(abierta,usuario_id,inicial) VALUES(?,?,?)", params![util::ahora(), self.usuario, inicial])?;
        let id = self.db.last_insert_rowid();
        tx.commit()?; Ok(id)
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn mov_caja(&self, sesion: i64, tipo: &str, medio: &str, efectivo: bool, monto: i64, nota: &str, comp: Option<i64>) -> R<()> {
        self.db.execute("INSERT INTO mov_caja(sesion_id,fecha,tipo,medio,efectivo,monto,nota,usuario_id,comprobante_id) VALUES(?,?,?,?,?,?,?,?,?)", params![sesion, util::ahora(), tipo, medio, efectivo, monto, nota, self.usuario, comp])?; Ok(())
    }
    /// Entrada o salida de efectivo que no es una venta: retiro, cambio, gastos.
    pub fn ingreso_egreso(&self, ingreso: bool, monto: i64, nota: &str) -> R<()> {
        self.exigir("caja")?;
        if monto <= 0 { return Err("Indicá un importe mayor que cero".into()) }
        if nota.trim().is_empty() { return Err("Escribí el motivo".into()) }
        let tx = self.tx()?;
        let s = self.sesion()?.ok_or("La caja está cerrada")?;
        self.mov_caja(s.id, if ingreso { "Ingreso" } else { "Egreso" }, "Efectivo", true, if ingreso { monto } else { -monto }, nota.trim(), None)?;
        tx.commit()?; Ok(())
    }
    pub fn movimientos_caja(&self, sesion: i64) -> R<Vec<MovCaja>> {
        let mut q = self.db.prepare("SELECT m.fecha,m.tipo,m.medio,m.monto,m.nota,coalesce(u.nombre,'') FROM mov_caja m LEFT JOIN usuarios u ON u.id=m.usuario_id WHERE sesion_id=? ORDER BY m.id DESC LIMIT 1000")?;
        let v = q.query_map([sesion], |r| Ok(MovCaja { fecha: r.get(0)?, tipo: r.get(1)?, medio: r.get(2)?, monto: r.get(3)?, nota: r.get(4)?, usuario: r.get(5)? }))?.collect::<Result<_, _>>()?; Ok(v)
    }
    pub fn resumen_caja(&self, sesion: i64) -> R<Resumen> {
        if let Some(j) = self.db.query_row("SELECT resumen FROM sesiones WHERE id=?", [sesion], |r| r.get::<_, Option<String>>(0))? { return Ok(serde_json::from_str(&j)?) }
        let s = self.db.query_row(&format!("SELECT {COLS} WHERE s.id=?"), [sesion], leer)?;
        let grupo = |c: &str| -> R<Vec<(String, i64)>> { let mut q = self.db.prepare(&format!("SELECT {c},sum(monto) FROM mov_caja WHERE sesion_id=? GROUP BY 1 ORDER BY min(id)"))?; let v = q.query_map([sesion], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?; Ok(v) };
        let (ventas, ventas_total, devoluciones, anuladas) = self.db.query_row("SELECT count(CASE WHEN tipo='venta' AND anulado IS NULL THEN 1 END),coalesce(sum(CASE WHEN tipo='venta' AND anulado IS NULL THEN total END),0),coalesce(sum(CASE WHEN tipo='devolucion' AND anulado IS NULL THEN total END),0),count(anulado) FROM comprobantes WHERE sesion_id=?", [sesion], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
        let ef: i64 = self.db.query_row("SELECT coalesce(sum(monto),0) FROM mov_caja WHERE sesion_id=? AND efectivo=1", [sesion], |r| r.get(0))?;
        Ok(Resumen { sesion, abierta: s.abierta, usuario: s.usuario, hasta: util::ahora(), cerrada: false, inicial: s.inicial, ventas, ventas_total, devoluciones, anuladas, medios: grupo("medio")?, tipos: grupo("tipo")?, esperado: s.inicial + ef, contado: None, nota: String::new() })
    }
    /// Cierre parcial: foto de la caja sin cerrarla.
    pub fn cierre_parcial(&self) -> R<Resumen> {
        self.exigir("caja")?;
        let s = self.sesion()?.ok_or("La caja está cerrada")?;
        let r = self.resumen_caja(s.id)?;
        self.db.execute("INSERT INTO parciales(sesion_id,fecha,resumen) VALUES(?,?,?)", params![s.id, r.hasta, serde_json::to_string(&r)?])?;
        Ok(r)
    }
    pub fn cerrar_caja(&self, contado: i64, nota: &str) -> R<Resumen> {
        self.exigir("cerrar")?;
        let tx = self.tx()?;
        let s = self.sesion()?.ok_or("La caja ya está cerrada")?;
        let r = Resumen { contado: Some(contado), cerrada: true, nota: nota.into(), ..self.resumen_caja(s.id)? };
        self.db.execute("UPDATE sesiones SET cerrada=?,contado=?,esperado=?,resumen=?,nota=? WHERE id=?", params![r.hasta, contado, r.esperado, serde_json::to_string(&r)?, nota, s.id])?;
        self.auditar("Cierre de caja", &format!("Caja {}: esperado {}, contado {}", s.id, util::plata(r.esperado), util::plata(contado)))?;
        tx.commit()?; Ok(r)
    }
}
