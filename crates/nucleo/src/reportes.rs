//! Informes de ventas, stock y ganancias.
use crate::{R, Sistema, catalogo::{FStock, Filtro, Orden}, formatos::{Tabla, col}, util::{self, cant, plata}};
use rusqlite::params;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Informe { Dia, Hora, Producto, Categoria, Medio, Vendedor, Cliente, Iva, Bajo, Vencer, Deudores, Auditoria }
impl Informe { pub const TODOS: [(Informe, &'static str); 12] = [(Informe::Dia, "Ventas por día"), (Informe::Hora, "Ventas por hora"), (Informe::Producto, "Productos más vendidos"), (Informe::Categoria, "Ventas por categoría"), (Informe::Medio, "Medios de pago"), (Informe::Vendedor, "Ventas por vendedor"), (Informe::Cliente, "Ventas por cliente"), (Informe::Iva, "Facturas electrónicas"), (Informe::Bajo, "Stock bajo"), (Informe::Vencer, "Próximos a vencer"), (Informe::Deudores, "Cuentas a cobrar"), (Informe::Auditoria, "Registro de actividad")]; }
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Totales { pub ventas: i64, pub total: i64, pub ganancia: i64, pub promedio: i64 }

const VIG: &str = "c.anulado IS NULL AND c.tipo IN('venta','devolucion') AND c.fecha>=?1 AND c.fecha<=?2||' 99'";
const S: &str = "(CASE c.tipo WHEN 'venta' THEN 1 ELSE -1 END)";
impl Sistema {
    pub fn totales(&self, desde: &str, hasta: &str) -> R<Totales> {
        let (n, t): (i64, i64) = self.db.query_row(&format!("SELECT count(CASE WHEN tipo='venta' THEN 1 END),coalesce(sum({S}*total),0) FROM comprobantes c WHERE {VIG}"), params![desde, hasta], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let costo: i64 = self.db.query_row(&format!("SELECT coalesce(sum({S}*i.cantidad*i.costo/1000),0) FROM items i JOIN comprobantes c ON c.id=i.comprobante_id WHERE {VIG}"), params![desde, hasta], |r| r.get(0))?;
        Ok(Totales { ventas: n, total: t, ganancia: t - costo, promedio: if n > 0 { t / n } else { 0 } })
    }
    /// Tabla del informe y, si corresponde, los valores para el gráfico.
    pub fn informe(&self, k: Informe, desde: &str, hasta: &str) -> R<(Tabla, Vec<(String, i64)>)> {
        self.exigir("reportes")?;
        let mut t = Tabla { titulo: Informe::TODOS.iter().find(|x| x.0 == k).unwrap().1.into(), detalle: format!("Del {} al {}", util::fecha_ar(desde), util::fecha_ar(hasta)), ..Default::default() };
        let mut g = vec![];
        let por = |e: &str, orden: &str| -> R<Vec<(String, i64, i64)>> { let mut q = self.db.prepare(&format!("SELECT {e},count(CASE WHEN c.tipo='venta' THEN 1 END),sum({S}*c.total) FROM comprobantes c LEFT JOIN usuarios u ON u.id=c.usuario_id WHERE {VIG} GROUP BY 1 ORDER BY {orden}"))?; let v = q.query_map(params![desde, hasta], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?; Ok(v) };
        match k {
            Informe::Dia | Informe::Hora | Informe::Vendedor | Informe::Cliente => {
                let (e, o, n) = match k { Informe::Dia => ("substr(c.fecha,1,10)", "1", "Día"), Informe::Hora => ("substr(c.fecha,12,2)||' h'", "1", "Hora"), Informe::Vendedor => ("coalesce(u.nombre,'')", "3 DESC", "Vendedor"), _ => ("coalesce(nullif(json_extract(c.persona,'$.nombre'),''),'Consumidor final')", "3 DESC", "Cliente") };
                t.columnas = vec![col(n, 3., false), col("Ventas", 1., true), col("Total", 1.5, true), col("Promedio", 1.5, true)];
                for (a, n, s) in por(e, o)? { let a = util::fecha_ar(&a); g.push((a.clone(), s)); t.filas.push(vec![a, n.to_string(), plata(s), plata(if n > 0 { s / n } else { 0 })]) }
            }
            Informe::Producto | Informe::Categoria => {
                let e = if k == Informe::Producto { "i.nombre" } else { "coalesce(nullif(p.categoria,''),'Sin categoría')" };
                t.columnas = vec![col(if k == Informe::Producto { "Producto" } else { "Categoría" }, 4., false), col("Cantidad", 1.2, true), col("Total", 1.5, true), col("Ganancia", 1.5, true)];
                let mut q = self.db.prepare(&format!("SELECT {e},sum({S}*i.cantidad),sum({S}*CASE WHEN c.bruto>0 THEN i.total*c.total/c.bruto ELSE 0 END),sum({S}*i.cantidad*i.costo/1000) FROM items i JOIN comprobantes c ON c.id=i.comprobante_id LEFT JOIN productos p ON p.id=i.producto_id WHERE {VIG} GROUP BY 1 ORDER BY 3 DESC LIMIT 1000"))?;
                for r in q.query_map(params![desde, hasta], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?)))? { let (n, c, s, x) = r?; g.push((n.clone(), s)); t.filas.push(vec![n, cant(c), plata(s), plata(s - x)]) }
            }
            Informe::Medio => {
                t.columnas = vec![col("Medio", 3., false), col("Cobros", 1., true), col("Total", 1.5, true)];
                let mut q = self.db.prepare(&format!("SELECT p.medio,count(*),sum({S}*p.monto) FROM pagos p JOIN comprobantes c ON c.id=p.comprobante_id WHERE {VIG} GROUP BY 1 ORDER BY 3 DESC"))?;
                for r in q.query_map(params![desde, hasta], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)))? { let (n, c, s) = r?; g.push((n.clone(), s)); t.filas.push(vec![n, c.to_string(), plata(s)]) }
            }
            Informe::Iva => {
                t.columnas = vec![col("Fecha", 1.2, false), col("Comprobante", 2.4, false), col("Cliente", 2.2, false), col("Documento", 1.3, false), col("Neto", 1.3, true), col("IVA", 1.2, true), col("Total", 1.4, true), col("CAE", 1.6, false)];
                let ids: Vec<i64> = self.db.prepare("SELECT id FROM comprobantes WHERE cae IS NOT NULL AND arca_fecha>=? AND arca_fecha<=? ORDER BY cbte_tipo,cbte_nro")?.query_map(params![desde, hasta], |r| r.get(0))?.collect::<Result<_, _>>()?;
                let iva = self.config()?.negocio.iva;
                let (mut a, mut b, mut d) = (0, 0, 0);
                for i in ids { let c = self.comprobante(i)?; let m = crate::arca::montos(&c, iva)?; let s = if c.tipo == crate::ventas::Tipo::Devolucion { -1 } else { 1 }; a += s * m.neto; b += s * m.total_iva(); d += s * c.total;
                    t.filas.push(vec![util::fecha_ar(c.arca_fecha.as_deref().unwrap_or("")), c.titulo(), c.persona.as_ref().map_or("Consumidor final".into(), |p| p.nombre.clone()), c.persona.map(|p| p.doc).unwrap_or_default(), plata(s * m.neto), plata(s * m.total_iva()), plata(s * c.total), c.cae.unwrap_or_default()]) }
                t.pie = vec![("Neto".into(), plata(a)), ("IVA".into(), plata(b)), ("Total".into(), plata(d))];
            }
            Informe::Bajo | Informe::Vencer => {
                let f = if k == Informe::Bajo { Filtro { stock: FStock::Bajo, orden: Orden::StockAsc, ..Default::default() } } else { Filtro { vence_dias: Some(self.config()?.avisar_vence), orden: Orden::Vence, ..Default::default() } };
                t.detalle = util::fecha_ar(&util::hoy());
                t.columnas = vec![col("Código", 1.5, false), col("Producto", 3.5, false), col("Stock", 1., true), col("Mínimo", 1., true), col("Vence", 1.2, false)];
                t.filas = self.buscar(&f)?.into_iter().map(|p| vec![p.codigo.clone(), p.titulo(), cant(p.stock), cant(p.minimo), util::fecha_ar(&p.vence)]).collect();
            }
            Informe::Deudores => {
                t.detalle = util::fecha_ar(&util::hoy());
                t.columnas = vec![col("Cliente", 3., false), col("Teléfono", 1.5, false), col("Límite", 1.3, true), col("Debe", 1.5, true)];
                let mut q = self.db.prepare("SELECT p.nombre,p.telefono,p.limite,sum(k.monto) s FROM personas p JOIN cuenta k ON k.persona_id=p.id WHERE p.tipo='cliente' GROUP BY p.id HAVING s<>0 ORDER BY s DESC")?;
                let mut z = 0;
                for r in q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?)))? { let (n, f, l, s) = r?; z += s; g.push((n.clone(), s)); t.filas.push(vec![n, f, plata(l), plata(s)]) }
                t.pie = vec![("Total a cobrar".into(), plata(z))];
            }
            Informe::Auditoria => {
                self.exigir("config")?;
                t.columnas = vec![col("Fecha", 1.3, false), col("Usuario", 1.3, false), col("Acción", 1.5, false), col("Detalle", 4., false)];
                let mut q = self.db.prepare("SELECT a.fecha,coalesce(u.nombre,''),a.accion,a.detalle FROM auditoria a LEFT JOIN usuarios u ON u.id=a.usuario_id WHERE a.fecha>=? AND a.fecha<=?||' 99' ORDER BY a.id DESC LIMIT 2000")?;
                for r in q.query_map(params![desde, hasta], |r| Ok(vec![util::fecha_ar(&r.get::<_, String>(0)?), r.get(1)?, r.get(2)?, r.get(3)?]))? { t.filas.push(r?) }
            }
        }
        if t.pie.is_empty() && !g.is_empty() { t.pie = vec![("Total".into(), plata(g.iter().map(|x| x.1).sum()))] }
        Ok((t, g))
    }
}
