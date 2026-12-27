//! Base SQLCipher (AES-256) y su llave.
use crate::{R, config::Config, util};
use rusqlite::{Connection, OptionalExtension, params};
use std::path::{Path, PathBuf};

pub struct Sistema {
    pub db: Connection,
    pub dir: PathBuf,
    pub(crate) llave: String,
    /// Usuario con la sesión iniciada (0 = nadie).
    pub usuario: i64,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Llavero { protegida: bool, #[serde(default)] sal: String, #[serde(default)] nonce: String, #[serde(default)] tag: String, llave: String }

pub(crate) fn azar(n: usize) -> R<Vec<u8>> { let mut v = vec![0; n]; openssl::rand::rand_bytes(&mut v)?; Ok(v) }
pub(crate) fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }
fn deshex(s: &str) -> R<Vec<u8>> {
    if !s.is_ascii() || s.len() % 2 != 0 { return Err("Archivo de llave dañado".into()) }
    (0..s.len()).step_by(2).map(|i| Ok(u8::from_str_radix(&s[i..i + 2], 16)?)).collect()
}
fn derivar(clave: &str, sal: &[u8]) -> R<[u8; 32]> {
    let mut k = [0; 32];
    argon2::Argon2::default().hash_password_into(clave.as_bytes(), sal, &mut k).map_err(|e| e.to_string())?;
    Ok(k)
}
/// Escribe el archivo de una sola vez, para no dejarlo a medias si se corta la luz.
pub(crate) fn escribir_seguro(p: &Path, b: &[u8]) -> R<()> {
    use std::io::Write;
    let t = p.with_extension("nuevo");
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)] { use std::os::unix::fs::OpenOptionsExt; o.mode(0o600); }
    let mut f = o.open(&t)?;
    f.write_all(b)?; f.sync_all()?; drop(f);
    std::fs::rename(&t, p)?;
    Ok(())
}
fn guardar_llave(dir: &Path, llave: &str, clave: Option<&str>) -> R<()> {
    let l = match clave.filter(|c| !c.is_empty()) {
        None => Llavero { protegida: false, sal: String::new(), nonce: String::new(), tag: String::new(), llave: llave.into() },
        Some(c) => {
            let (sal, nonce, mut tag) = (azar(16)?, azar(12)?, [0u8; 16]);
            let x = openssl::symm::encrypt_aead(openssl::symm::Cipher::aes_256_gcm(), &derivar(c, &sal)?, Some(&nonce), b"ventas", llave.as_bytes(), &mut tag)?;
            Llavero { protegida: true, sal: hex(&sal), nonce: hex(&nonce), tag: hex(&tag), llave: hex(&x) }
        }
    };
    escribir_seguro(&dir.join("llave.json"), &serde_json::to_vec(&l)?)
}
pub(crate) fn conectar(p: &Path, llave: &str) -> R<Connection> {
    let db = Connection::open(p)?;
    db.pragma_update(None, "key", format!("x'{llave}'"))?;
    db.query_row("SELECT count(*) FROM sqlite_master", [], |_| Ok(())).map_err(|_| "La llave no abre esta base de datos")?;
    db.busy_timeout(std::time::Duration::from_secs(10))?;
    db.pragma_update(None, "journal_mode", "WAL")?;
    db.pragma_update(None, "synchronous", "FULL")?;
    db.pragma_update(None, "foreign_keys", true)?;
    Ok(db)
}

impl Sistema {
    pub fn existe(dir: &Path) -> bool { dir.join("ventas.db").exists() }
    /// La base pide contraseña para abrirse.
    pub fn pide_clave(dir: &Path) -> bool {
        std::fs::read(dir.join("llave.json")).ok().and_then(|b| serde_json::from_slice::<Llavero>(&b).ok()).is_some_and(|l| l.protegida)
    }
    pub fn abrir(dir: &Path, clave: Option<&str>) -> R<Self> {
        std::fs::create_dir_all(dir)?;
        let (pl, pb) = (dir.join("llave.json"), dir.join("ventas.db"));
        if !pl.exists() {
            if pb.exists() { return Err("Falta el archivo llave.json: sin él la base no se puede leer. Restaurá una copia de seguridad.".into()) }
            guardar_llave(dir, &hex(&azar(32)?), clave)?;
        }
        let l: Llavero = serde_json::from_slice(&std::fs::read(&pl)?).map_err(|_| "Archivo de llave dañado")?;
        let llave = if l.protegida {
            let k = derivar(clave.unwrap_or(""), &deshex(&l.sal)?)?;
            let b = openssl::symm::decrypt_aead(openssl::symm::Cipher::aes_256_gcm(), &k, Some(&deshex(&l.nonce)?), b"ventas", &deshex(&l.llave)?, &deshex(&l.tag)?)
                .map_err(|_| "Contraseña de la base incorrecta")?;
            String::from_utf8(b)?
        } else { l.llave };
        let s = Self { db: conectar(&pb, &llave)?, dir: dir.into(), llave, usuario: 0 };
        s.migrar()?;
        Ok(s)
    }
    /// Otra conexión a la misma base, para trabajar desde otro hilo.
    pub fn otra(&self) -> R<Self> { Ok(Self { db: conectar(&self.dir.join("ventas.db"), &self.llave)?, dir: self.dir.clone(), llave: self.llave.clone(), usuario: self.usuario }) }
    /// Pone, cambia o quita (None) la contraseña que protege la llave.
    pub fn cambiar_clave_base(&self, clave: Option<&str>) -> R<()> { guardar_llave(&self.dir, &self.llave, clave) }

    fn migrar(&self) -> R<()> {
        let v: i64 = self.db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if v > 1 { return Err("Esta base es de una versión más nueva del programa. Actualizá el programa.".into()) }
        if v < 1 { self.db.execute_batch(&format!("BEGIN; {ESQUEMA} PRAGMA user_version=1; COMMIT;"))?; }
        Ok(())
    }
    /// Transacción que toma el turno de escritura al empezar, para no chocar con la cola de impresión.
    pub(crate) fn tx(&self) -> rusqlite::Result<rusqlite::Transaction<'_>> { rusqlite::Transaction::new_unchecked(&self.db, rusqlite::TransactionBehavior::Immediate) }
    /// Corta si el usuario de la sesión no tiene el permiso.
    pub fn exigir(&self, permiso: &str) -> R<()> {
        let p: Option<String> = self.db.query_row("SELECT permisos FROM usuarios WHERE id=? AND activo=1", [self.usuario], |r| r.get(0)).optional()?;
        if p.and_then(|p| serde_json::from_str::<Vec<String>>(&p).ok()).is_some_and(|v| v.iter().any(|x| x == permiso)) { Ok(()) } else { Err("Tu usuario no tiene permiso para hacer esto".into()) }
    }
    pub fn dato(&self, k: &str) -> R<Option<Vec<u8>>> { Ok(self.db.query_row("SELECT valor FROM config WHERE clave=?", [k], |r| r.get(0)).optional()?) }
    pub fn poner_dato(&self, k: &str, v: &[u8]) -> R<()> { self.db.execute("INSERT INTO config VALUES(?,?) ON CONFLICT DO UPDATE SET valor=excluded.valor", params![k, v])?; Ok(()) }
    pub fn quitar_dato(&self, k: &str) -> R<()> { self.db.execute("DELETE FROM config WHERE clave=?", [k])?; Ok(()) }
    pub fn config(&self) -> R<Config> { Ok(match self.dato("config")? { Some(b) => serde_json::from_slice(&b)?, None => Config::default() }) }
    pub fn guardar_config(&self, c: &Config) -> R<()> { self.poner_dato("config", &serde_json::to_vec(c)?) }
    pub fn auditar(&self, que: &str, detalle: &str) -> R<()> {
        self.db.execute("INSERT INTO auditoria(fecha,usuario_id,accion,detalle) VALUES(?,?,?,?)", params![util::ahora(), self.usuario, que, detalle])?; Ok(())
    }
}

const ESQUEMA: &str = "
CREATE TABLE config(clave TEXT PRIMARY KEY, valor BLOB NOT NULL);
CREATE TABLE usuarios(id INTEGER PRIMARY KEY, usuario TEXT NOT NULL UNIQUE COLLATE NOCASE, nombre TEXT NOT NULL, clave TEXT NOT NULL, rol TEXT NOT NULL, permisos TEXT NOT NULL, activo INTEGER NOT NULL DEFAULT 1);
CREATE TABLE auditoria(id INTEGER PRIMARY KEY, fecha TEXT NOT NULL, usuario_id INTEGER NOT NULL, accion TEXT NOT NULL, detalle TEXT NOT NULL);
CREATE TABLE personas(id INTEGER PRIMARY KEY, tipo TEXT NOT NULL, nombre TEXT NOT NULL, doc TEXT NOT NULL DEFAULT '', iva INTEGER NOT NULL DEFAULT 5, telefono TEXT NOT NULL DEFAULT '', email TEXT NOT NULL DEFAULT '', direccion TEXT NOT NULL DEFAULT '', notas TEXT NOT NULL DEFAULT '', limite INTEGER NOT NULL DEFAULT 0, activo INTEGER NOT NULL DEFAULT 1, busca TEXT NOT NULL DEFAULT '');
CREATE INDEX i_personas ON personas(tipo,nombre);
CREATE TABLE cuenta(id INTEGER PRIMARY KEY, persona_id INTEGER NOT NULL REFERENCES personas(id), fecha TEXT NOT NULL, detalle TEXT NOT NULL, monto INTEGER NOT NULL, comprobante_id INTEGER);
CREATE INDEX i_cuenta ON cuenta(persona_id);
CREATE TABLE productos(id INTEGER PRIMARY KEY, codigo TEXT UNIQUE, nombre TEXT NOT NULL, marca TEXT NOT NULL DEFAULT '', categoria TEXT NOT NULL DEFAULT '', proveedor_id INTEGER REFERENCES personas(id), costo INTEGER NOT NULL DEFAULT 0, precio INTEGER NOT NULL DEFAULT 0, precio2 INTEGER NOT NULL DEFAULT 0, iva INTEGER NOT NULL DEFAULT 2100, unidad TEXT NOT NULL DEFAULT 'u', stock INTEGER NOT NULL DEFAULT 0, minimo INTEGER NOT NULL DEFAULT 0, controla INTEGER NOT NULL DEFAULT 1, ubicacion TEXT NOT NULL DEFAULT '', vence TEXT NOT NULL DEFAULT '', lote TEXT NOT NULL DEFAULT '', talle TEXT NOT NULL DEFAULT '', color TEXT NOT NULL DEFAULT '', extra TEXT NOT NULL DEFAULT '{}', favorito INTEGER NOT NULL DEFAULT 0, activo INTEGER NOT NULL DEFAULT 1, busca TEXT NOT NULL DEFAULT '');
CREATE INDEX i_prod_nombre ON productos(nombre); CREATE INDEX i_prod_cat ON productos(categoria);
CREATE TABLE codigos(codigo TEXT PRIMARY KEY, producto_id INTEGER NOT NULL REFERENCES productos(id) ON DELETE CASCADE);
CREATE INDEX i_codigos ON codigos(producto_id);
CREATE TABLE mov_stock(id INTEGER PRIMARY KEY, producto_id INTEGER NOT NULL REFERENCES productos(id), fecha TEXT NOT NULL, tipo TEXT NOT NULL, cantidad INTEGER NOT NULL, queda INTEGER NOT NULL, nota TEXT NOT NULL, usuario_id INTEGER NOT NULL);
CREATE INDEX i_mov ON mov_stock(producto_id);
CREATE TABLE sesiones(id INTEGER PRIMARY KEY, abierta TEXT NOT NULL, usuario_id INTEGER NOT NULL, inicial INTEGER NOT NULL, cerrada TEXT, contado INTEGER, esperado INTEGER, resumen TEXT, nota TEXT NOT NULL DEFAULT '');
CREATE TABLE mov_caja(id INTEGER PRIMARY KEY, sesion_id INTEGER NOT NULL REFERENCES sesiones(id), fecha TEXT NOT NULL, tipo TEXT NOT NULL, medio TEXT NOT NULL, efectivo INTEGER NOT NULL, monto INTEGER NOT NULL, nota TEXT NOT NULL, usuario_id INTEGER NOT NULL, comprobante_id INTEGER);
CREATE INDEX i_mcaja ON mov_caja(sesion_id);
CREATE TABLE parciales(id INTEGER PRIMARY KEY, sesion_id INTEGER NOT NULL REFERENCES sesiones(id), fecha TEXT NOT NULL, resumen TEXT NOT NULL);
CREATE TABLE comprobantes(id INTEGER PRIMARY KEY, tipo TEXT NOT NULL, numero INTEGER NOT NULL, fecha TEXT NOT NULL, persona_id INTEGER REFERENCES personas(id), persona TEXT NOT NULL DEFAULT '{}', usuario_id INTEGER NOT NULL, sesion_id INTEGER, bruto INTEGER NOT NULL, ajuste INTEGER NOT NULL DEFAULT 0, total INTEGER NOT NULL, nota TEXT NOT NULL DEFAULT '', anulado TEXT, relacion INTEGER, cbte_tipo INTEGER, pto_vta INTEGER, cbte_nro INTEGER, cae TEXT, cae_vence TEXT, arca_estado TEXT NOT NULL DEFAULT '', arca_error TEXT NOT NULL DEFAULT '', arca_fecha TEXT, UNIQUE(tipo,numero));
CREATE INDEX i_comp_fecha ON comprobantes(fecha);
CREATE TABLE items(id INTEGER PRIMARY KEY, comprobante_id INTEGER NOT NULL REFERENCES comprobantes(id) ON DELETE CASCADE, producto_id INTEGER REFERENCES productos(id), codigo TEXT NOT NULL, nombre TEXT NOT NULL, cantidad INTEGER NOT NULL, unidad TEXT NOT NULL, precio INTEGER NOT NULL, costo INTEGER NOT NULL, iva INTEGER NOT NULL, descuento INTEGER NOT NULL DEFAULT 0, total INTEGER NOT NULL);
CREATE INDEX i_items ON items(comprobante_id); CREATE INDEX i_items_p ON items(producto_id);
CREATE TABLE pagos(id INTEGER PRIMARY KEY, comprobante_id INTEGER NOT NULL REFERENCES comprobantes(id) ON DELETE CASCADE, medio TEXT NOT NULL, clase TEXT NOT NULL, monto INTEGER NOT NULL, ref TEXT NOT NULL DEFAULT '');
CREATE INDEX i_pagos ON pagos(comprobante_id);
CREATE TABLE cola(id INTEGER PRIMARY KEY, fecha TEXT NOT NULL, titulo TEXT NOT NULL, clase TEXT NOT NULL, impresora TEXT NOT NULL, contenido BLOB NOT NULL, copias INTEGER NOT NULL, estado TEXT NOT NULL DEFAULT 'pendiente', error TEXT NOT NULL DEFAULT '', intentos INTEGER NOT NULL DEFAULT 0, comprobante_id INTEGER);
CREATE INDEX i_cola ON cola(estado);
CREATE TABLE pausadas(id INTEGER PRIMARY KEY, fecha TEXT NOT NULL, nombre TEXT NOT NULL, contenido TEXT NOT NULL);
";
