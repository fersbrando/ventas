//! Todo lo que se puede personalizar. Se guarda dentro de la base cifrada, incluidos el token y el certificado.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Default)]
pub enum Tema { #[default] Claro, MedioClaro, MedioOscuro, Oscuro, Personalizado }
impl Tema {
    pub const TODOS: [(Tema, &'static str); 5] = [(Tema::Claro, "Claro"), (Tema::MedioClaro, "Medio claro"), (Tema::MedioOscuro, "Medio oscuro"), (Tema::Oscuro, "Oscuro"), (Tema::Personalizado, "Personalizado")];
}
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Paleta { pub fondo: [u8; 3], pub panel: [u8; 3], pub texto: [u8; 3], pub acento: [u8; 3], pub borde: [u8; 3] }
impl Default for Paleta { fn default() -> Self { Self { fondo: [245, 243, 238], panel: [255, 255, 255], texto: [38, 34, 30], acento: [176, 74, 32], borde: [214, 208, 198] } } }

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Default)]
pub enum Rubro { #[default] General, Ferreteria, Kiosko, Roticeria, Farmacia, Ropa }
impl Rubro {
    pub const TODOS: [(Rubro, &'static str); 6] = [(Rubro::General, "General"), (Rubro::Ferreteria, "Ferretería"), (Rubro::Kiosko, "Kiosko"), (Rubro::Roticeria, "Rotisería"), (Rubro::Farmacia, "Farmacia"), (Rubro::Ropa, "Ropa")];
    pub fn categorias(self) -> &'static [&'static str] {
        match self {
            Rubro::General => &["General"],
            Rubro::Ferreteria => &["Herramientas", "Bulonería", "Electricidad", "Plomería", "Pinturas", "Construcción", "Jardín"],
            Rubro::Kiosko => &["Golosinas", "Bebidas", "Cigarrillos", "Galletitas", "Lácteos", "Librería", "Limpieza"],
            Rubro::Roticeria => &["Pollos", "Minutas", "Empanadas", "Pizzas", "Guarniciones", "Ensaladas", "Bebidas", "Postres"],
            Rubro::Farmacia => &["Medicamentos", "Venta libre", "Perfumería", "Cuidado personal", "Bebés", "Ortopedia"],
            Rubro::Ropa => &["Remeras", "Pantalones", "Camperas", "Calzado", "Ropa interior", "Accesorios"],
        }
    }
    /// Campos del producto que usa cada rubro. Después se cambian a gusto.
    pub fn campos(self) -> Campos {
        let b = Campos { marca: true, proveedor: true, ubicacion: false, vence: false, lote: false, talle: false, color: false, precio2: false };
        match self {
            Rubro::General => b,
            Rubro::Ferreteria => Campos { ubicacion: true, precio2: true, ..b },
            Rubro::Kiosko => Campos { vence: true, ..b },
            Rubro::Roticeria => Campos { marca: false, vence: true, ..b },
            Rubro::Farmacia => Campos { vence: true, lote: true, ubicacion: true, ..b },
            Rubro::Ropa => Campos { talle: true, color: true, ..b },
        }
    }
}
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Campos { pub marca: bool, pub proveedor: bool, pub ubicacion: bool, pub vence: bool, pub lote: bool, pub talle: bool, pub color: bool, pub precio2: bool }
impl Default for Campos { fn default() -> Self { Rubro::General.campos() } }

#[derive(Clone, PartialEq, Serialize, Deserialize, Debug, Default)]
#[serde(default)]
pub struct Negocio { pub nombre: String, pub razon: String, pub cuit: String, pub iibb: String, pub inicio: String, pub direccion: String, pub telefono: String, pub email: String, pub web: String, pub iva: CondIva }
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Default)]
pub enum CondIva { Inscripto, #[default] Monotributo, Exento }
impl CondIva {
    pub const TODOS: [(CondIva, &'static str); 3] = [(CondIva::Inscripto, "IVA Responsable Inscripto"), (CondIva::Monotributo, "Responsable Monotributo"), (CondIva::Exento, "IVA Sujeto Exento")];
    pub fn nombre(self) -> &'static str { Self::TODOS.iter().find(|x| x.0 == self).unwrap().1 }
}
/// Condición frente al IVA del cliente, con los códigos de ARCA.
pub const IVA_CLIENTE: [(i64, &str); 7] = [(5, "Consumidor Final"), (1, "IVA Responsable Inscripto"), (6, "Responsable Monotributo"), (4, "IVA Sujeto Exento"), (13, "Monotributista Social"), (7, "Sujeto No Categorizado"), (15, "IVA No Alcanzado")];
pub fn iva_cliente(c: i64) -> &'static str { IVA_CLIENTE.iter().find(|x| x.0 == c).map_or("Consumidor Final", |x| x.1) }

#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub enum Conexion {
    /// Impresora instalada en el sistema, por nombre.
    Sistema(String),
    /// Impresora de red, «192.168.0.50:9100».
    Red(String),
    /// Bluetooth emparejado (Android), por dirección.
    Bluetooth(String),
    /// Puerto directo: /dev/usb/lp0, COM3, LPT1.
    Puerto(String),
    /// Ninguna: queda guardado el PDF.
    Archivo,
}
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, PartialOrd, Ord)]
pub enum Papel { A2, A3, A4, A5, A6 }
impl Papel {
    pub const TODOS: [Papel; 5] = [Papel::A2, Papel::A3, Papel::A4, Papel::A5, Papel::A6];
    pub fn mm(self) -> (f32, f32) { match self { Papel::A2 => (420., 594.), Papel::A3 => (297., 420.), Papel::A4 => (210., 297.), Papel::A5 => (148., 210.), Papel::A6 => (105., 148.) } }
}
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum Letras { Pc850, Pc858, Windows1252, SinAcentos }
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Termica { pub conexion: Conexion, pub ancho_mm: f32, pub columnas: usize, pub puntos: usize, pub letras: Letras, pub tabla: u8, pub corte: bool, pub avance: u8, pub cajon: bool, pub grafica: bool, pub qr_imagen: bool }
impl Default for Termica { fn default() -> Self { Self { conexion: Conexion::Archivo, ancho_mm: 80., columnas: 48, puntos: 576, letras: Letras::Pc858, tabla: 19, corte: true, avance: 4, cajon: false, grafica: false, qr_imagen: false } } }
impl Termica {
    /// Medidas habituales: 55/58 mm imprime 384 puntos y 32 letras; 80 mm, 576 y 48.
    pub fn medida(&mut self, mm: f32) { self.ancho_mm = mm; (self.columnas, self.puntos) = if mm < 70. { (32, 384) } else { (48, 576) } }
}
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Hojas { pub conexion: Conexion, pub papel: Papel, pub apaisado: bool }
impl Default for Hojas { fn default() -> Self { Self { conexion: Conexion::Archivo, papel: Papel::A4, apaisado: false } } }

#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Ticket { pub automatico: bool, pub copias: u8, pub logo: bool, pub encabezado: String, pub pie: String, pub codigos: bool, pub vendedor: bool, pub qr_propio: String }
impl Default for Ticket { fn default() -> Self { Self { automatico: true, copias: 1, logo: true, encabezado: String::new(), pie: "¡Gracias por su compra!".into(), codigos: false, vendedor: true, qr_propio: String::new() } } }

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum Clase { Efectivo, Tarjeta, Transferencia, MercadoPago, Cuenta, Otro }
impl Clase { pub fn txt(self) -> &'static str { match self { Clase::Efectivo => "efectivo", Clase::Tarjeta => "tarjeta", Clase::Transferencia => "transferencia", Clase::MercadoPago => "mercadopago", Clase::Cuenta => "cuenta", Clase::Otro => "otro" } } }
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub struct Medio { pub nombre: String, pub clase: Clase, /** Recargo (+) o descuento (−) en centésimas de por ciento. */ pub ajuste: i64, pub activo: bool }
fn medios() -> Vec<Medio> {
    [("Efectivo", Clase::Efectivo), ("Mercado Pago QR", Clase::MercadoPago), ("Débito", Clase::Tarjeta), ("Crédito", Clase::Tarjeta), ("Transferencia", Clase::Transferencia), ("Cuenta corriente", Clase::Cuenta)]
        .into_iter().map(|(n, clase)| Medio { nombre: n.into(), clase, ajuste: 0, activo: true }).collect()
}
#[derive(Clone, PartialEq, Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct Arca { pub activo: bool, pub produccion: bool, pub punto: u32, pub certificado: String, pub llave: String, /** Facturar todas las ventas sin preguntar. */ pub siempre: bool }
#[derive(Clone, PartialEq, Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct Mp { pub token: String, pub caja: String }
/// Etiquetas de balanza: EAN-13 que empieza con el prefijo, sigue el código del producto y termina con peso o importe.
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Balanza { pub activa: bool, pub prefijo: String, pub digitos: usize, pub importe: bool }
impl Default for Balanza { fn default() -> Self { Self { activa: false, prefijo: "20".into(), digitos: 5, importe: false } } }

#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Config {
    pub negocio: Negocio, pub rubro: Rubro, pub campos: Campos, pub extras: Vec<String>, pub categorias: Vec<String>, pub unidades: Vec<String>,
    pub tema: Tema, pub paleta: Paleta, pub acento: Option<[u8; 3]>, pub iconos: usize, pub escala: f32, pub pantalla_completa: bool, pub mosaicos: bool,
    pub termica: Termica, pub hojas: Hojas, pub ticket: Ticket, pub medios: Vec<Medio>, pub arca: Arca, pub mp: Mp, pub balanza: Balanza,
    pub vender_sin_stock: bool, pub iva_defecto: i64, pub margen_defecto: i64, pub redondeo: i64, pub avisar_vence: i64, pub copias_diarias: usize,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            negocio: Negocio::default(), rubro: Rubro::General, campos: Campos::default(), extras: vec![], categorias: vec!["General".into()], unidades: ["u", "kg", "m", "l", "par", "caja"].map(String::from).into(),
            tema: Tema::Claro, paleta: Paleta::default(), acento: None, iconos: 2, escala: 1., pantalla_completa: false, mosaicos: true,
            termica: Termica::default(), hojas: Hojas::default(), ticket: Ticket::default(), medios: medios(), arca: Arca { punto: 1, ..Default::default() }, mp: Mp::default(), balanza: Balanza::default(),
            vender_sin_stock: true, iva_defecto: 2100, margen_defecto: 4000, redondeo: 0, avisar_vence: 30, copias_diarias: 14,
        }
    }
}
impl Config {
    pub fn aplicar_rubro(&mut self, r: Rubro) {
        self.rubro = r; self.campos = r.campos();
        self.categorias = r.categorias().iter().map(|s| s.to_string()).collect();
        self.balanza.activa = r == Rubro::Roticeria;
    }
    /// Precio de venta a partir del costo, el margen y el redondeo elegido.
    pub fn precio_de(&self, costo: i64, margen: i64) -> i64 { let p = costo + crate::util::porc(costo, margen); if self.redondeo > 1 { crate::util::divr(p as i128, self.redondeo as i128) * self.redondeo } else { p } }
}
