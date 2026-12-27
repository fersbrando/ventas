//! Copias de seguridad cifradas: para llevar (con contraseña) y diarias (con la llave de esta instalación).
use crate::{R, Sistema, util};
use rusqlite::{Connection, params};
use std::path::{Path, PathBuf};

fn volcar(db: &Connection, destino: &Path, clave: &str) -> R<()> {
    let _ = std::fs::remove_file(destino);
    db.execute("ATTACH DATABASE ? AS copia KEY ?", params![destino.to_str().ok_or("Ruta inválida")?, clave])?;
    let r = (|| -> R<()> { db.query_row("SELECT sqlcipher_export('copia')", [], |_| Ok(()))?; let v: i64 = db.query_row("PRAGMA main.user_version", [], |r| r.get(0))?; db.execute_batch(&format!("PRAGMA copia.user_version={v}"))?; Ok(()) })();
    db.execute_batch("DETACH DATABASE copia")?;
    if r.is_err() { let _ = std::fs::remove_file(destino); }
    r
}
impl Sistema {
    fn temporal(&self, n: &str) -> PathBuf { self.dir.join(format!("{n}.tmp")) }
    /// Copia completa protegida con contraseña, para guardar afuera o pasar a otro equipo.
    pub fn respaldar(&self, clave: &str) -> R<Vec<u8>> {
        self.exigir("respaldo")?;
        if clave.chars().count() < 8 { return Err("La contraseña de la copia necesita al menos 8 caracteres".into()) }
        let t = self.temporal("respaldo");
        volcar(&self.db, &t, clave)?;
        let b = std::fs::read(&t)?; std::fs::remove_file(&t)?;
        self.auditar("Copia de seguridad", "Extraída")?;
        Ok(b)
    }
    /// Reemplaza todos los datos por los de la copia. Antes guarda una copia del estado actual.
    pub fn restaurar(&mut self, b: &[u8], clave: &str) -> R<()> {
        self.exigir("respaldo")?;
        let (t, n) = (self.temporal("restaurar"), self.temporal("nueva"));
        crate::base::escribir_seguro(&t, b)?;
        let r = (|| -> R<()> {
            let d = Connection::open(&t)?;
            d.pragma_update(None, "key", clave)?;
            let v: i64 = d.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(|_| "La contraseña no es correcta o el archivo no es una copia de seguridad")?;
            let ok: String = d.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
            let u: i64 = d.query_row("SELECT count(*) FROM usuarios WHERE activo=1", [], |r| r.get(0)).map_err(|_| "El archivo no es una copia de este programa")?;
            if ok != "ok" || u == 0 { return Err("La copia está dañada".into()) }
            if v > 1 { return Err("La copia es de una versión más nueva del programa".into()) }
            volcar(&d, &n, &format!("x'{}'", self.llave))?;
            self.copia_en(&format!("antes-de-restaurar-{}.db", chrono::Local::now().format("%Y%m%d-%H%M%S")))?;
            let o = crate::base::conectar(&n, &self.llave)?;
            rusqlite::backup::Backup::new(&o, &mut self.db)?.run_to_completion(1000, std::time::Duration::from_millis(5), None)?;
            Ok(())
        })();
        for p in [&t, &n] { for s in ["", "-wal", "-shm", "-journal"] { let _ = std::fs::remove_file(format!("{}{s}", p.display())); } }
        r?;
        self.migrar_tras_restaurar()?;
        self.usuario = 0;
        self.auditar("Copia de seguridad", "Restaurada")
    }
    fn migrar_tras_restaurar(&self) -> R<()> { self.db.pragma_update(None, "journal_mode", "WAL")?; Ok(()) }
    fn copia_en(&self, n: &str) -> R<PathBuf> { let d = self.dir.join("copias"); std::fs::create_dir_all(&d)?; let p = d.join(n); let t = d.join(format!("{n}.tmp")); volcar(&self.db, &t, &format!("x'{}'", self.llave))?; std::fs::rename(&t, &p)?; Ok(p) }
    /// Una copia por día, guardando las últimas que diga la configuración.
    pub fn copia_diaria(&self) -> R<Option<PathBuf>> {
        let k = self.config()?.copias_diarias;
        if k == 0 { return Ok(None) }
        let n = format!("diaria-{}.db", util::hoy());
        if self.dir.join("copias").join(&n).exists() { return Ok(None) }
        let p = self.copia_en(&n)?;
        let mut v: Vec<PathBuf> = std::fs::read_dir(self.dir.join("copias"))?.flatten().map(|e| e.path()).filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("diaria-") && n.ends_with(".db"))).collect();
        v.sort();
        while v.len() > k { std::fs::remove_file(v.remove(0))? }
        Ok(Some(p))
    }
}
