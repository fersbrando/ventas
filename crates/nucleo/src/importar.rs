//! Importador de listas: CSV, TXT, XLSX, XLS, XLSB y ODS.
use crate::{R, Sistema, catalogo::{Persona, Producto}, util::{self, normal}};
use calamine::{Data, Reader};
use rusqlite::params;
use std::{collections::HashMap, io::Cursor};

#[derive(Clone, PartialEq, Debug)]
pub enum Campo { Codigo, Codigos, Nombre, Marca, Categoria, Proveedor, Costo, Precio, Precio2, Iva, Unidad, Stock, Minimo, Ubicacion, Vence, Lote, Talle, Color, Extra(String) }
impl Campo {
    pub const FIJOS: [Campo; 18] = [Campo::Codigo, Campo::Codigos, Campo::Nombre, Campo::Marca, Campo::Categoria, Campo::Proveedor, Campo::Costo, Campo::Precio, Campo::Precio2, Campo::Iva, Campo::Unidad, Campo::Stock, Campo::Minimo, Campo::Ubicacion, Campo::Vence, Campo::Lote, Campo::Talle, Campo::Color];
    pub fn nombre(&self) -> &str { match self { Campo::Codigo => "Código", Campo::Codigos => "Otros códigos", Campo::Nombre => "Nombre", Campo::Marca => "Marca", Campo::Categoria => "Categoría", Campo::Proveedor => "Proveedor", Campo::Costo => "Costo", Campo::Precio => "Precio", Campo::Precio2 => "Precio mayorista", Campo::Iva => "IVA %", Campo::Unidad => "Unidad", Campo::Stock => "Stock", Campo::Minimo => "Stock mínimo", Campo::Ubicacion => "Ubicación", Campo::Vence => "Vencimiento", Campo::Lote => "Lote", Campo::Talle => "Talle", Campo::Color => "Color", Campo::Extra(s) => s } }
}
#[derive(Clone, Debug, Default)]
pub struct Planilla { pub hojas: Vec<String>, pub hoja: usize, pub filas: Vec<Vec<String>>, pub detalle: String }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ModoStock { Ignorar, Reemplazar, Sumar }
#[derive(Clone, Debug)]
pub struct Opciones { pub encabezado: bool, pub crear: bool, pub actualizar: bool, /** Sin código, buscar por nombre exacto. */ pub por_nombre: bool, pub stock: ModoStock, pub punto_decimal: bool, /** Margen para calcular el precio cuando la lista solo trae costo. */ pub margen: Option<i64>, pub categoria: String }
impl Default for Opciones { fn default() -> Self { Self { encabezado: true, crear: true, actualizar: true, por_nombre: false, stock: ModoStock::Reemplazar, punto_decimal: false, margen: None, categoria: String::new() } } }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Resultado { pub nuevos: usize, pub actualizados: usize, pub iguales: usize, pub salteados: usize, pub errores: Vec<(usize, String)> }

fn celda(d: &Data) -> String {
    match d {
        Data::Empty => String::new(),
        Data::Float(f) => if f.fract() == 0. && f.abs() < 1e15 { format!("{}", *f as i64) } else { let s = format!("{f:.6}"); s.trim_end_matches('0').trim_end_matches('.').replace('.', ",") },
        Data::DateTime(t) => t.as_datetime().map(|t| t.format("%Y-%m-%d").to_string()).unwrap_or_default(),
        Data::DateTimeIso(s) => s.get(..10).unwrap_or(s).into(),
        Data::Error(_) => String::new(),
        o => o.to_string().trim().into(),
    }
}
/// Lee el archivo reconociendo formato, codificación y separador. `sep` fuerza el separador.
pub fn leer(nombre: &str, b: &[u8], hoja: usize, sep: Option<u8>) -> R<Planilla> {
    if b.is_empty() { return Err("El archivo está vacío".into()) }
    if b.starts_with(b"PK") || b.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        let mut l = calamine::open_workbook_auto_from_rs(Cursor::new(b)).map_err(|e| format!("No se pudo leer la planilla: {e}"))?;
        let hojas = l.sheet_names();
        let h = hoja.min(hojas.len().saturating_sub(1));
        let r = l.worksheet_range(hojas.get(h).ok_or("La planilla no tiene hojas")?).map_err(|e| format!("No se pudo leer la hoja: {e}"))?;
        let filas = r.rows().map(|f| f.iter().map(celda).collect::<Vec<_>>()).filter(|f| f.iter().any(|c| !c.is_empty())).collect();
        return Ok(Planilla { hojas, hoja: h, filas, detalle: "Planilla de cálculo".into() });
    }
    let (t, cod) = match encoding_rs::Encoding::for_bom(b) {
        Some((e, _)) => (e.decode(b).0.into_owned(), e.name()),
        None => match std::str::from_utf8(b) { Ok(s) => (s.to_string(), "UTF-8"), Err(_) => (encoding_rs::WINDOWS_1252.decode(b).0.into_owned(), "Windows-1252") },
    };
    if t.contains('\0') { return Err(format!("«{nombre}» no es una lista de texto ni una planilla").into()) }
    let armar = |s: u8, n: usize| -> Vec<Vec<String>> { csv::ReaderBuilder::new().has_headers(false).flexible(true).delimiter(s).from_reader(t.as_bytes()).records().take(n).filter_map(Result::ok).map(|r| r.iter().map(|c| c.trim().to_string()).collect()).collect() };
    // Gana el separador que da más columnas con la misma cantidad en la mayoría de las filas.
    let sep = sep.unwrap_or_else(|| b";\t|,".iter().copied().map(|s| {
        let f = armar(s, 60);
        let mut c: HashMap<usize, usize> = HashMap::new();
        for x in &f { *c.entry(x.len()).or_default() += 1 }
        let (n, veces) = c.into_iter().max_by_key(|x| (x.1, x.0)).unwrap_or((1, 0));
        (if n > 1 { veces * 1000 / f.len().max(1) * 10 + n.min(9) } else { 0 }, s)
    }).fold((0, b';'), |a, x| if x.0 > a.0 { x } else { a }).1);
    let filas = armar(sep, usize::MAX).into_iter().filter(|f| f.iter().any(|c| !c.is_empty())).collect();
    Ok(Planilla { hojas: vec![], hoja: 0, filas, detalle: format!("Texto {cod}, separado por {}", match sep { b'\t' => "tabulación".into(), s => format!("«{}»", s as char) }) })
}
/// Reconoce las columnas por su encabezado.
pub fn sugerir(cab: &[String], extras: &[String]) -> Vec<Option<Campo>> {
    use Campo::*;
    let reglas: [(Campo, &[&str]); 18] = [
        (Codigo, &["codigo", "cod", "cod.", "codigo de barras", "codigo barras", "cod barras", "ean", "ean13", "barcode", "sku", "articulo nro", "id", "code"]), (Codigos, &["otros codigos", "codigos adicionales", "codigo alternativo"]),
        (Nombre, &["nombre", "descripcion", "producto", "articulo", "detalle", "description", "name", "denominacion"]), (Marca, &["marca", "brand", "laboratorio", "fabricante"]), (Categoria, &["categoria", "rubro", "familia", "departamento", "seccion", "category"]),
        (Proveedor, &["proveedor", "supplier", "distribuidor"]), (Costo, &["costo", "precio costo", "precio de costo", "p. costo", "p.costo", "compra", "precio compra", "costo neto", "cost"]),
        (Precio, &["precio", "precio venta", "precio de venta", "p. venta", "venta", "pvp", "precio publico", "precio final", "importe", "price", "precio lista", "precio unitario"]), (Precio2, &["precio mayorista", "mayorista", "precio 2", "precio2", "lista 2"]),
        (Iva, &["iva", "iva %", "alicuota", "tasa iva"]), (Unidad, &["unidad", "um", "u.m.", "medida", "unidad de medida"]), (Stock, &["stock", "cantidad", "existencia", "existencias", "stock actual", "cant", "qty"]), (Minimo, &["stock minimo", "minimo", "punto de pedido", "min"]),
        (Ubicacion, &["ubicacion", "estante", "deposito"]), (Vence, &["vencimiento", "vence", "fecha vencimiento", "fecha de vencimiento", "vto"]), (Lote, &["lote", "batch"]), (Talle, &["talle", "talla", "size"]), (Color, &["color"])];
    let mut v: Vec<Option<Campo>> = vec![];
    for c in cab {
        let n = normal(c).replace(['$', '_', '*'], " ").split_whitespace().collect::<Vec<_>>().join(" ");
        let f = reglas.iter().find(|r| r.1.contains(&n.as_str())).map(|r| r.0.clone()).or_else(|| extras.iter().find(|e| normal(e) == n).map(|e| Extra(e.clone())));
        v.push(f.filter(|f| !v.contains(&Some(f.clone()))));
    }
    v
}
impl Sistema {
    /// Importa en una sola operación: si algo grave falla no queda nada a medias. Con `simular` informa sin guardar.
    /// Las filas con errores se saltean y se detallan. `avance` recibe las filas procesadas.
    pub fn importar(&self, filas: &[Vec<String>], mapa: &[Option<Campo>], op: &Opciones, simular: bool, mut avance: impl FnMut(usize)) -> R<Resultado> {
        self.exigir("importar")?;
        if !mapa.iter().flatten().any(|c| matches!(c, Campo::Codigo | Campo::Nombre)) { return Err("Indicá al menos qué columna es el código o el nombre".into()) }
        let cfg = self.config()?;
        let tx = self.tx()?;
        let mut r = Resultado::default();
        let mut prov: HashMap<String, i64> = HashMap::new();
        for (i, f) in filas.iter().enumerate().skip(op.encabezado as usize) {
            avance(i);
            tx.execute_batch("SAVEPOINT f")?;
            match self.fila(f, mapa, op, &cfg, &mut prov) {
                Ok(x) => { tx.execute_batch("RELEASE f")?; match x { 'n' => r.nuevos += 1, 'a' => r.actualizados += 1, 'i' => r.iguales += 1, _ => r.salteados += 1 } }
                Err(e) => { tx.execute_batch("ROLLBACK TO f; RELEASE f")?; prov.clear(); r.errores.push((i + 1, e.to_string())) }
            }
        }
        if !simular { self.auditar("Importación", &format!("{} nuevos, {} actualizados, {} con error", r.nuevos, r.actualizados, r.errores.len()))?; tx.commit()? }
        Ok(r)
    }
    fn fila(&self, f: &[String], mapa: &[Option<Campo>], op: &Opciones, cfg: &crate::config::Config, prov: &mut HashMap<String, i64>) -> R<char> {
        let ver = |c: &Campo| mapa.iter().position(|m| m.as_ref() == Some(c)).and_then(|i| f.get(i)).map(|s| s.trim()).filter(|s| !s.is_empty());
        // Excel suele convertir códigos largos a 7,79E+12: así ya no sirven y es mejor avisar.
        let cod = ver(&Campo::Codigo).unwrap_or("");
        if cod.to_ascii_uppercase().contains("E+") { return Err(format!("El código «{cod}» perdió cifras en Excel: poné esa columna como texto").into()) }
        let nombre = ver(&Campo::Nombre).unwrap_or("");
        if cod.is_empty() && nombre.is_empty() { return Ok('s') }
        let mut previo = self.por_codigo(cod)?;
        if previo.is_none() && op.por_nombre && !nombre.is_empty() { let id: Result<i64, _> = self.db.prepare_cached("SELECT id FROM productos WHERE nombre=? COLLATE NOCASE LIMIT 1")?.query_row([nombre], |r| r.get(0)); if let Ok(id) = id { previo = Some(self.producto(id)?) } }
        let nuevo = previo.is_none();
        if nuevo && !op.crear || !nuevo && !op.actualizar { return Ok('s') }
        let antes = previo.unwrap_or_else(|| Producto { iva: cfg.iva_defecto, categoria: op.categoria.clone(), ..Default::default() });
        let mut p = antes.clone();
        if nuevo { p.codigo = cod.into() }
        let num = |c: Campo, e: i64| -> R<Option<i64>> { ver(&c).map(|s| util::numero(s, e, op.punto_decimal).ok_or_else(|| format!("{}: «{s}» no es un número", c.nombre()).into())).transpose() };
        for (c, d) in [(Campo::Nombre, &mut p.nombre), (Campo::Marca, &mut p.marca), (Campo::Categoria, &mut p.categoria), (Campo::Unidad, &mut p.unidad), (Campo::Ubicacion, &mut p.ubicacion), (Campo::Lote, &mut p.lote), (Campo::Talle, &mut p.talle), (Campo::Color, &mut p.color)] { if let Some(s) = ver(&c) { *d = s.into() } }
        if p.nombre.is_empty() { return Err("Producto nuevo sin nombre".into()) }
        if let Some(s) = ver(&Campo::Vence) { p.vence = util::leer_fecha(s).ok_or_else(|| format!("Vencimiento: «{s}» no es una fecha"))? }
        if let Some(x) = num(Campo::Costo, 100)? { p.costo = x }
        if let Some(x) = num(Campo::Precio2, 100)? { p.precio2 = x }
        if let Some(x) = num(Campo::Minimo, 1000)? { p.minimo = x }
        if let Some(x) = num(Campo::Iva, 100)? { p.iva = x }
        match (num(Campo::Precio, 100)?, op.margen) { (Some(x), _) => p.precio = x, (None, Some(m)) if ver(&Campo::Costo).is_some() => p.precio = cfg.precio_de(p.costo, m), _ => {} }
        for m in mapa.iter().flatten() { if let Campo::Extra(k) = m && let Some(s) = ver(m) { p.extra.insert(k.clone(), s.into()); } }
        if let Some(s) = ver(&Campo::Proveedor) {
            let k = normal(s);
            let id = match prov.get(&k) { Some(i) => *i, None => {
                let e = self.personas("proveedor", s)?.into_iter().find(|x| normal(&x.nombre) == k);
                let i = match e { Some(x) => x.id, None => self.guardar_persona(&Persona { tipo: "proveedor".into(), nombre: s.into(), ..Default::default() })? }; prov.insert(k, i); i } };
            p.proveedor_id = Some(id);
        }
        let st = if op.stock == ModoStock::Ignorar { None } else { num(Campo::Stock, 1000)? };
        let otros: Vec<&str> = ver(&Campo::Codigos).map(|s| s.split([',', ';', '|', ' ']).map(str::trim).filter(|c| !c.is_empty()).collect()).unwrap_or_default();
        if nuevo { p.stock = st.unwrap_or(0) }
        let delta = match st { Some(x) if !nuevo => if op.stock == ModoStock::Sumar { x } else { x - p.stock }, _ => 0 };
        let mut cambio = p != antes || delta != 0;
        let id = if p != antes { self.guardar_producto(&p)? } else { p.id };
        if delta != 0 { self.mover_stock(id, delta, "Importación", "Importador de listas")? }
        let mut mas = false;
        for c in otros { match self.por_codigo(c)? { None => { self.db.execute("INSERT INTO codigos VALUES(?,?)", params![c, id])?; mas = true } Some(o) if o.id != id => return Err(format!("El código {c} ya es de «{}»", o.nombre).into()), _ => {} } }
        if mas { self.reindexar(id)?; cambio = true }
        Ok(if nuevo { 'n' } else if cambio { 'a' } else { 'i' })
    }
}
