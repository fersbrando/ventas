//! Dinero en centavos y cantidades en milésimas, siempre enteros: así las sumas no pierden precisión.
use chrono::Local;

pub fn ahora() -> String { Local::now().format("%Y-%m-%d %H:%M:%S").to_string() }
pub fn hoy() -> String { Local::now().format("%Y-%m-%d").to_string() }

fn miles(n: u64) -> String {
    let s = n.to_string();
    let mut o = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 { o.push('.') }
        o.push(c)
    }
    o
}
/// 123456 → «1.234,56»
pub fn plata(c: i64) -> String {
    let a = c.unsigned_abs();
    format!("{}{},{:02}", if c < 0 { "-" } else { "" }, miles(a / 100), a % 100)
}
pub fn pesos(c: i64) -> String { format!("$ {}", plata(c)) }
/// 1500 → «1,5»; 2000 → «2»
pub fn cant(m: i64) -> String {
    let a = m.unsigned_abs();
    let mut s = format!("{}{}", if m < 0 { "-" } else { "" }, miles(a / 1000));
    if a % 1000 != 0 { s += &format!(",{:03}", a % 1000); s.truncate(s.trim_end_matches('0').len()) }
    s
}
/// Decimal con punto, para servicios web y planillas.
pub fn dec(c: i64) -> String { format!("{}{}.{:02}", if c < 0 { "-" } else { "" }, c.unsigned_abs() / 100, c.unsigned_abs() % 100) }

/// Lee un número escrito a la argentina o a la inglesa y lo lleva a la escala pedida (100 = centavos, 1000 = milésimas).
/// «1.234,56», «1,234.56», «1234.5», «$ 1.234» y «1.234.567» se entienden. Un solo punto con tres cifras detrás
/// («1.234») es de miles, salvo que `punto_decimal` diga lo contrario.
pub fn numero(s: &str, escala: i64, punto_decimal: bool) -> Option<i64> {
    let t: String = s.chars().filter(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-')).collect();
    let neg = t.starts_with('-');
    let t = t.trim_matches('-');
    if t.contains('-') || !t.contains(|c: char| c.is_ascii_digit()) { return None }
    let (np, nc) = (t.matches('.').count(), t.matches(',').count());
    let sep = match (np, nc) {
        (0, 0) => None,
        (_, 0) if np > 1 => None,
        (0, _) if nc > 1 => None,
        (1, 0) => {
            let p = t.find('.')?;
            if !punto_decimal && t.len() - p - 1 == 3 && p > 0 && !t.starts_with('0') { None } else { Some(p) }
        }
        (0, 1) => t.find(','),
        _ => { let p = t.rfind('.')?.max(t.rfind(',')?); Some(p) }
    };
    let (e, f) = match sep { Some(p) => (&t[..p], &t[p + 1..]), None => (t, "") };
    let dig = |x: &str| x.chars().filter(char::is_ascii_digit).collect::<String>();
    let ent: i64 = { let d = dig(e); if d.is_empty() { 0 } else { d.parse().ok()? } };
    let mut v = ent.checked_mul(escala)?;
    let (mut peso, mut resto) = (escala, 0i64);
    for c in dig(f).bytes() {
        if peso == 1 { if c >= b'5' { resto = 1 } break }
        peso /= 10;
        v = v.checked_add((c - b'0') as i64 * peso)?;
    }
    v += resto;
    Some(if neg { -v } else { v })
}
pub fn leer_plata(s: &str) -> Option<i64> { numero(s, 100, false) }
/// En cantidades escritas a mano «1.250» de balanza es 1 kilo y cuarto.
pub fn leer_cant(s: &str) -> Option<i64> { numero(s, 1000, true) }

/// División redondeada al más cercano.
pub fn divr(a: i128, b: i128) -> i64 {
    let (a, b) = if b < 0 { (-a, -b) } else { (a, b) };
    (if a >= 0 { (a + b / 2) / b } else { -((-a + b / 2) / b) }) as i64
}
/// Porcentaje en centésimas (1050 = 10,5 %).
pub fn porc(c: i64, bp: i64) -> i64 { divr(c as i128 * bp as i128, 10_000) }

/// Minúsculas y sin acentos, para buscar.
pub fn normal(s: &str) -> String {
    s.chars().flat_map(char::to_lowercase).map(sin_acento).collect()
}
pub fn sin_acento(c: char) -> char {
    match c {
        'á' | 'à' | 'ä' | 'â' | 'ã' => 'a', 'é' | 'è' | 'ë' | 'ê' => 'e', 'í' | 'ì' | 'ï' | 'î' => 'i', 'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u', 'ñ' => 'n', 'ç' => 'c', 'Á' => 'A', 'É' => 'E', 'Í' => 'I', 'Ó' => 'O', 'Ú' | 'Ü' => 'U', 'Ñ' => 'N', o => o,
    }
}
pub fn fecha_ar(s: &str) -> String {
    if s.len() >= 10 && s.is_char_boundary(10) && s.as_bytes()[4] == b'-' { format!("{}/{}/{}{}", &s[8..10], &s[5..7], &s[..4], s.get(10..16).unwrap_or("")) } else { s.into() }
}
/// «31/12/2026» o «2026-12-31» → «2026-12-31»
pub fn leer_fecha(s: &str) -> Option<String> {
    let s = s.trim();
    ["%d/%m/%Y", "%Y-%m-%d", "%d-%m-%Y", "%d/%m/%y"].iter()
        .find_map(|f| chrono::NaiveDate::parse_from_str(s, f).ok().filter(|d| (1900..2200).contains(&chrono::Datelike::year(d))))
        .map(|d| d.to_string())
}
pub fn solo_digitos(s: &str) -> String { s.chars().filter(char::is_ascii_digit).collect() }
pub fn cuit_valido(s: &str) -> bool {
    let d: Vec<u32> = s.chars().filter_map(|c| c.to_digit(10)).collect();
    if d.len() != 11 { return false }
    let s: u32 = d.iter().zip([5, 4, 3, 2, 7, 6, 5, 4, 3, 2]).map(|(a, b)| a * b).sum();
    match 11 - s % 11 { 11 => d[10] == 0, 10 => false, x => d[10] == x }
}
pub fn ean_control(d12: &str) -> u32 {
    let s: u32 = d12.bytes().rev().enumerate().map(|(i, b)| (b - b'0') as u32 * if i % 2 == 0 { 3 } else { 1 }).sum();
    (10 - s % 10) % 10
}

#[cfg(test)]
mod t {
    use super::*;
    #[test] fn numeros() {
        for (s, v) in [("1.234,56", 123456), ("1,234.56", 123456), ("1234.5", 123450), ("$ 1.234", 123400), ("1.234.567", 123456700), ("0,005", 1), ("-3,5", -350), ("0.500", 50), (",5", 50)] {
            assert_eq!(leer_plata(s), Some(v), "{s}");
        }
        for s in ["", "abc", "-", "1-2", "99999999999999999999"] { assert_eq!(leer_plata(s), None, "{s}") }
        assert_eq!(leer_cant("1.250"), Some(1250)); assert_eq!(leer_cant("0,3"), Some(300));
        assert_eq!(plata(-123456789), "-1.234.567,89"); assert_eq!(cant(1250), "1,25"); assert_eq!(cant(-500), "-0,5");
    }
    #[test] fn claves() {
        assert!(cuit_valido("20-12345678-6")); assert!(!cuit_valido("20-12345678-5"));
        assert_eq!(ean_control("779123456789"), 8);
        assert_eq!(leer_fecha("31/12/2026").as_deref(), Some("2026-12-31")); assert_eq!(normal("Ñandú Ácido"), "nandu acido");
        assert_eq!(fecha_ar("2026-12-31 10:20:30"), "31/12/2026 10:20");
    }
}
