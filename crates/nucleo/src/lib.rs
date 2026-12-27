//! Núcleo del sistema de ventas: base cifrada, catálogo, ventas, caja, impresión, ARCA y Mercado Pago.
//! No depende de la interfaz: todo se puede usar y probar sin pantalla.
pub mod arca;
pub mod base;
pub mod caja;
pub mod catalogo;
pub mod config;
pub mod doc;
pub mod exportar;
pub mod formatos;
pub mod http;
pub mod importar;
pub mod impresion;
pub mod mp;
pub mod reportes;
pub mod respaldo;
pub mod usuarios;
pub mod util;
pub mod ventas;

pub use base::Sistema;
pub type R<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;
