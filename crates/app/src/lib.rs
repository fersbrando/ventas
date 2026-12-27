//! Ventas: punto de venta, inventario y caja. La misma interfaz en Linux, Windows y Android.
mod app;
mod equipo;
mod iconos;
mod tema;
mod vistas;
use eframe::egui;

fn icono() -> egui::IconData {
    let i = image::load_from_memory(include_bytes!("../../../docs/icono.png")).unwrap().to_rgba8();
    egui::IconData { width: i.width(), height: i.height(), rgba: i.into_raw() }
}
fn carpeta() -> std::path::PathBuf {
    if let Some(d) = std::env::var_os("VENTAS_DATOS") { return d.into() }
    #[cfg(windows)] let b = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from);
    #[cfg(not(windows))] let b = std::env::var_os("XDG_DATA_HOME").map(std::path::PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/share")));
    b.unwrap_or_else(|| ".".into()).join("ventas")
}
pub fn iniciar(dir: std::path::PathBuf, tactil: bool, base: eframe::NativeOptions) -> eframe::Result {
    let op = eframe::NativeOptions { viewport: egui::ViewportBuilder::default().with_title("Ventas").with_app_id("ventas").with_inner_size(if tactil { [412., 860.] } else { [1280., 780.] }).with_min_inner_size([340., 420.]).with_icon(icono()), ..base };
    eframe::run_native("Ventas", op, Box::new(move |cc| Ok(Box::new(app::App::nueva(&cc.egui_ctx, dir, tactil)))))
}
pub fn escritorio() -> eframe::Result {
    let d = carpeta();
    let _ = std::fs::create_dir_all(&d);
    // Dos programas abiertos sobre la misma base duplicarían la cola de impresión.
    let f = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(d.join("abierto.lock"));
    if let Ok(f) = &f && matches!(f.try_lock(), Err(std::fs::TryLockError::WouldBlock)) { rfd::MessageDialog::new().set_title("Ventas").set_description("El programa ya está abierto.").show(); return Ok(()) }
    let r = iniciar(d, false, Default::default()); drop(f); r
}
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    let d = app.internal_data_path().unwrap_or_else(|| ".".into());
    equipo::tomar(app.clone());
    if let Err(e) = iniciar(d, true, eframe::NativeOptions { android_app: Some(app), ..Default::default() }) { eprintln!("{e}") }
    // El ciclo de ventanas no se puede volver a crear dentro del mismo proceso.
    std::process::exit(0)
}
