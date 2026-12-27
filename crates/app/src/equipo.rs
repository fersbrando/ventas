//! Lo que depende del aparato: elegir y guardar archivos, cámara, teclado y Bluetooth.
use ventas_nucleo::R;
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Para { Importar, Respaldo, Logo, Certificado, Llave }
pub enum Suceso { Abierto(Para, String, Vec<u8>), Aviso(String), Error(String), Codigo(String) }
pub type Salida = std::sync::mpsc::Sender<Suceso>;
const TOPE: u64 = 300_000_000;

#[cfg(not(target_os = "android"))]
mod so {
    use super::*;
    pub fn abrir(p: Para, s: Salida, ctx: eframe::egui::Context) {
        std::thread::spawn(move || {
            let (n, e): (&str, &[&str]) = match p { Para::Importar => ("Listas", &["csv", "txt", "tsv", "xlsx", "xls", "xlsb", "xlsm", "ods"]), Para::Respaldo => ("Copia de seguridad", &["ventas"]), Para::Logo => ("Imagen", &["png", "jpg", "jpeg"]), Para::Certificado => ("Certificado", &["crt", "pem", "cer"]), Para::Llave => ("Clave privada", &["key", "pem"]) };
            if let Some(f) = rfd::FileDialog::new().add_filter(n, e).add_filter("Todos", &["*"]).pick_file() {
                let nom = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let r = std::fs::metadata(&f).and_then(|m| if m.len() > TOPE { Err(std::io::Error::other("es demasiado grande")) } else { std::fs::read(&f) });
                let _ = s.send(match r { Ok(b) => Suceso::Abierto(p, nom, b), Err(e) => Suceso::Error(format!("No se pudo leer «{nom}»: {e}")) }); ctx.request_repaint();
            }
        });
    }
    pub fn guardar(nombre: &str, b: Vec<u8>, s: Salida, ctx: eframe::egui::Context) {
        let n = nombre.to_string();
        std::thread::spawn(move || {
            let e = n.rsplit('.').next().unwrap_or("").to_string();
            if let Some(mut f) = rfd::FileDialog::new().set_file_name(&n).add_filter(&e, &[&e]).save_file() {
                if f.extension().is_none() { f.set_extension(&e); }
                let _ = s.send(match std::fs::write(&f, b) { Ok(()) => Suceso::Aviso(format!("Guardado en {}", f.display())), Err(e) => Suceso::Error(format!("No se pudo guardar: {e}")) }); ctx.request_repaint();
            }
        });
    }
    pub fn escanear() -> bool { false }
    pub fn hay_camara() -> bool { false }
    pub fn sucesos(_: &Salida) {}
    pub fn teclado(_: bool) {}
    pub fn pegar() -> Option<String> { None }
    pub fn bordes() -> Option<[i32; 4]> { None }
    pub fn bluetooth() -> Vec<(String, String)> { vec![] }
    pub fn preparar() {}
    pub fn abrir_archivo(p: &std::path::Path) -> R<()> {
        #[cfg(windows)] let mut c = { let mut c = std::process::Command::new("explorer"); c.arg(p); c };
        #[cfg(not(windows))] let mut c = { let mut c = std::process::Command::new("xdg-open"); c.arg(p); c };
        c.spawn().map_err(|e| format!("No se pudo abrir: {e}"))?; Ok(())
    }
}
#[cfg(target_os = "android")]
#[path = "android.rs"]
mod so;
pub use so::*;
