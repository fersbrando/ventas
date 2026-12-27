//! Exporta cualquier tabla a CSV, Excel o PDF.
use crate::{R, Sistema, catalogo::Filtro, config::Config, formatos::{Tabla, col, informe}, util::{self, cant, plata}};

pub fn csv(t: &Tabla) -> R<Vec<u8>> {
    // Con BOM y punto y coma, que es lo que abre directo el Excel en castellano.
    let mut w = csv::WriterBuilder::new().delimiter(b';').from_writer(vec![0xEF, 0xBB, 0xBF]);
    // Una celda que empieza con = + @ se ejecutaría como fórmula al abrirla.
    let seg = |s: &String| if s.starts_with(['=', '+', '@', '\t']) || s.starts_with('-') && util::numero(s, 100, false).is_none() { format!("'{s}") } else { s.clone() };
    w.write_record(t.columnas.iter().map(|c| seg(&c.titulo)))?;
    for f in &t.filas { w.write_record(f.iter().map(seg))? }
    Ok(w.into_inner().map_err(|e| e.to_string())?)
}
pub fn xlsx(t: &Tabla) -> R<Vec<u8>> {
    use rust_xlsxwriter::{Color, Format, Workbook};
    let mut l = Workbook::new();
    let h = l.add_worksheet();
    let n: String = t.titulo.chars().filter(|c| !"[]:*?/\\'".contains(*c)).take(31).collect();
    h.set_name(if n.trim().is_empty() { "Datos" } else { &n })?;
    let cab = Format::new().set_bold().set_background_color(Color::RGB(0xDDE6EC));
    let num = Format::new().set_num_format("#,##0.00##");
    for (i, c) in t.columnas.iter().enumerate() { h.write_with_format(0, i as u16, &c.titulo, &cab)?; h.set_column_width(i as u16, (c.peso * 9.) as f64 + 4.)?; }
    for (y, f) in t.filas.iter().enumerate() { for (x, s) in f.iter().enumerate() {
        let (y, c) = (y as u32 + 1, x as u16);
        match t.columnas[x].derecha.then(|| util::numero(s, 10_000, false)).flatten() { Some(v) => h.write_with_format(y, c, v as f64 / 10_000., &num)?, None => h.write(y, c, s)? };
    } }
    h.set_freeze_panes(1, 0)?; h.autofilter(0, 0, t.filas.len() as u32, t.columnas.len().max(1) as u16 - 1)?;
    Ok(l.save_to_buffer()?)
}
pub fn guardar(t: &Tabla, ext: &str, cfg: &Config, logo: &[u8]) -> R<Vec<u8>> { match ext { "csv" | "txt" => csv(t), "xlsx" => xlsx(t), "pdf" => Ok(informe(t, cfg, logo).pdf(&t.titulo)), _ => Err("Formato desconocido: usá csv, xlsx o pdf".into()) } }
impl Sistema {
    /// Inventario completo del filtro, con los mismos títulos que reconoce el importador.
    pub fn tabla_productos(&self, f: &Filtro, completa: bool) -> R<Tabla> {
        let cfg = self.config()?;
        let k = cfg.campos;
        let ps = self.buscar(&Filtro { limite: 0, salto: 0, ..f.clone() })?;
        let prov: std::collections::HashMap<i64, String> = { let mut q = self.db.prepare("SELECT id,nombre FROM personas WHERE tipo='proveedor'")?; q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()? };
        let mut t = Tabla { titulo: "Inventario".into(), detalle: format!("{} productos", ps.len()), ..Default::default() };
        t.columnas = vec![col("Código", 1.7, false), col("Nombre", 3.8, false), col("Categoría", 1.5, false)];
        if k.marca { t.columnas.push(col("Marca", 1.3, false)) }
        if k.talle { t.columnas.push(col("Talle", 0.7, false)) }
        if k.color { t.columnas.push(col("Color", 1., false)) }
        if completa {
            t.columnas.extend([col("Otros códigos", 1.5, false), col("Proveedor", 1.5, false), col("Unidad", 0.7, false), col("IVA %", 0.7, true), col("Costo", 1.2, true)]);
            if k.precio2 { t.columnas.push(col("Precio mayorista", 1.3, true)) }
            for (v, n) in [(k.ubicacion, "Ubicación"), (k.vence, "Vencimiento"), (k.lote, "Lote")] { if v { t.columnas.push(col(n, 1.1, false)) } }
            t.columnas.extend(cfg.extras.iter().map(|e| col(e, 1.1, false))); t.columnas.push(col("Stock mínimo", 1., true));
        }
        t.columnas.extend([col("Stock", 1., true), col("Precio", 1.4, true)]);
        for p in ps {
            let mut v = vec![p.codigo.clone(), p.nombre.clone(), p.categoria.clone()];
            if k.marca { v.push(p.marca.clone()) } if k.talle { v.push(p.talle.clone()) } if k.color { v.push(p.color.clone()) }
            if completa {
                v.extend([self.codigos(p.id)?.join(" "), p.proveedor_id.and_then(|i| prov.get(&i).cloned()).unwrap_or_default(), p.unidad.clone(), plata(p.iva), plata(p.costo)]);
                if k.precio2 { v.push(plata(p.precio2)) } if k.ubicacion { v.push(p.ubicacion.clone()) } if k.vence { v.push(util::fecha_ar(&p.vence)) } if k.lote { v.push(p.lote.clone()) }
                v.extend(cfg.extras.iter().map(|e| p.extra.get(e).cloned().unwrap_or_default())); v.push(cant(p.minimo));
            }
            v.extend([cant(p.stock), plata(p.precio)]);
            t.filas.push(v);
        }
        Ok(t)
    }
}
