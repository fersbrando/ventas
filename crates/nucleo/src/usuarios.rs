use crate::{R, Sistema};
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier, password_hash::SaltString};
use rusqlite::params;

/// Permiso y cómo se muestra.
pub const PERMISOS: [(&str, &str); 12] = [("vender", "Vender"), ("descuento", "Hacer descuentos y cambiar precios"), ("anular", "Anular comprobantes"), ("caja", "Abrir caja y registrar movimientos"), ("cerrar", "Cerrar caja"), ("productos", "Modificar productos y stock"), ("compras", "Compras y proveedores"), ("clientes", "Clientes y cuentas"), ("reportes", "Ver informes y costos"), ("importar", "Importar y exportar"), ("respaldo", "Copias de seguridad"), ("config", "Configuración y usuarios")];
pub const ROLES: [&str; 3] = ["Administrador", "Encargado", "Cajero"];
pub fn permisos_de(rol: &str) -> Vec<String> {
    PERMISOS.iter().map(|p| p.0).filter(|p| match rol { "Administrador" => true, "Encargado" => !matches!(*p, "config" | "respaldo"), _ => matches!(*p, "vender" | "caja" | "clientes") }).map(String::from).collect()
}
#[derive(Clone, Debug, Default)]
pub struct Usuario { pub id: i64, pub usuario: String, pub nombre: String, pub rol: String, pub permisos: Vec<String>, pub activo: bool }
impl Usuario { pub fn puede(&self, p: &str) -> bool { self.permisos.iter().any(|x| x == p) } }

fn cifrar(c: &str) -> R<String> {
    if c.chars().count() < 4 { return Err("La contraseña necesita al menos 4 caracteres".into()) }
    let sal = SaltString::encode_b64(&crate::base::azar(16)?).map_err(|e| e.to_string())?;
    Ok(Argon2::default().hash_password(c.as_bytes(), &sal).map_err(|e| e.to_string())?.to_string())
}
impl Sistema {
    pub fn usuarios(&self) -> R<Vec<Usuario>> {
        let mut q = self.db.prepare("SELECT id,usuario,nombre,rol,permisos,activo FROM usuarios ORDER BY activo DESC,nombre")?;
        let v = q.query_map([], |r| Ok(Usuario { id: r.get(0)?, usuario: r.get(1)?, nombre: r.get(2)?, rol: r.get(3)?, permisos: serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or_default(), activo: r.get(5)? }))?.collect::<Result<_, _>>()?;
        Ok(v)
    }
    pub fn entrar(&mut self, usuario: &str, clave: &str) -> R<Usuario> {
        let h: Result<(i64, String), _> = self.db.query_row("SELECT id,clave FROM usuarios WHERE usuario=? AND activo=1", [usuario.trim()], |r| Ok((r.get(0)?, r.get(1)?)));
        let bien = h.as_ref().is_ok_and(|(_, h)| PasswordHash::new(h).is_ok_and(|h| Argon2::default().verify_password(clave.as_bytes(), &h).is_ok()));
        let Ok((id, _)) = h else { return Err("Usuario o contraseña incorrectos".into()) };
        if !bien { self.auditar("Ingreso fallido", usuario)?; return Err("Usuario o contraseña incorrectos".into()) }
        self.usuario = id;
        self.auditar("Ingreso", usuario)?;
        Ok(self.usuarios()?.into_iter().find(|u| u.id == id).unwrap())
    }
    /// Crea o modifica. La clave vacía deja la que estaba.
    pub fn guardar_usuario(&self, u: &Usuario, clave: &str) -> R<i64> {
        if u.usuario.trim().is_empty() || u.nombre.trim().is_empty() { return Err("Completá el usuario y el nombre".into()) }
        let p = serde_json::to_string(&u.permisos)?;
        let tx = self.tx()?;
        let id = if u.id == 0 {
            tx.execute("INSERT INTO usuarios(usuario,nombre,clave,rol,permisos,activo) VALUES(?,?,?,?,?,?)", params![u.usuario.trim(), u.nombre.trim(), cifrar(clave)?, u.rol, p, u.activo]).map_err(|_| "Ese usuario ya existe")?;
            tx.last_insert_rowid()
        } else {
            tx.execute("UPDATE usuarios SET usuario=?,nombre=?,rol=?,permisos=?,activo=? WHERE id=?", params![u.usuario.trim(), u.nombre.trim(), u.rol, p, u.activo, u.id]).map_err(|_| "Ese usuario ya existe")?;
            if !clave.is_empty() { tx.execute("UPDATE usuarios SET clave=? WHERE id=?", params![cifrar(clave)?, u.id])?; }
            u.id
        };
        let n: i64 = tx.query_row("SELECT count(*) FROM usuarios WHERE activo=1 AND permisos LIKE '%\"config\"%'", [], |r| r.get(0))?;
        if n == 0 { return Err("Tiene que quedar al menos un administrador activo".into()) }
        self.auditar("Usuario guardado", &u.usuario)?;
        tx.commit()?;
        Ok(id)
    }
    pub fn nombre_usuario(&self, id: i64) -> String { self.db.query_row("SELECT nombre FROM usuarios WHERE id=?", [id], |r| r.get(0)).unwrap_or_default() }
}
