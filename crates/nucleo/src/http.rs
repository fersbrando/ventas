//! Cliente HTTPS mínimo sobre el mismo OpenSSL que usa la base.
use crate::R;
use openssl::ssl::{SslConnector, SslMethod};
use std::{io::{Read, Write}, net::{TcpStream, ToSocketAddrs}, time::Duration};

pub struct Respuesta { pub codigo: u16, pub cuerpo: String }

pub fn pedir(metodo: &str, url: &str, cabeceras: &[(&str, &str)], cuerpo: Option<&str>) -> R<Respuesta> {
    let resto = url.strip_prefix("https://").ok_or("Solo se admite https")?;
    let (host, ruta) = resto.split_once('/').map_or((resto, String::from("/")), |(h, r)| (h, format!("/{r}")));
    if cabeceras.iter().any(|(k, v)| k.contains(['\r', '\n']) || v.contains(['\r', '\n'])) || ruta.contains([' ', '\r', '\n']) { return Err("Dato inválido en el pedido".into()) }
    let mut c = SslConnector::builder(SslMethod::tls())?;
    for r in webpki_root_certs::TLS_SERVER_ROOT_CERTS { let _ = c.cert_store_mut().add_cert(openssl::x509::X509::from_der(r)?); }
    // Producción de ARCA todavía negocia una clave DH de 1024 bits, que OpenSSL rechaza por defecto. Se admite solo ahí;
    // la identidad del servidor se verifica igual.
    if host == "servicios1.afip.gov.ar" { c.set_cipher_list("DEFAULT@SECLEVEL=1")? }
    let mut tcp = None;
    let mut ultimo = String::from("no se encontró el servidor");
    for a in (host, 443).to_socket_addrs().map_err(|_| format!("Sin conexión a Internet, o {host} no responde"))? {
        match TcpStream::connect_timeout(&a, Duration::from_secs(12)) { Ok(t) => { tcp = Some(t); break } Err(e) => ultimo = e.to_string() }
    }
    let t = tcp.ok_or_else(|| format!("No se pudo conectar con {host}: {ultimo}"))?;
    t.set_read_timeout(Some(Duration::from_secs(45)))?; t.set_write_timeout(Some(Duration::from_secs(20)))?;
    let mut s = c.build().connect(host, t).map_err(|e| format!("Conexión segura con {host}: {e}"))?;
    let b = cuerpo.unwrap_or("");
    let mut q = format!("{metodo} {ruta} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nUser-Agent: Ventas\r\nAccept: */*\r\nContent-Length: {}\r\n", b.len());
    for (k, v) in cabeceras { q += &format!("{k}: {v}\r\n") }
    s.write_all((q + "\r\n").as_bytes())?; s.write_all(b.as_bytes())?;
    let mut d = vec![];
    let mut buf = [0; 16384];
    loop {
        match s.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => { d.extend_from_slice(&buf[..n]); if d.len() > 20_000_000 { return Err("Respuesta demasiado grande".into()) } if completa(&d) { break } }
            Err(e) => { if completa(&d) { break } return Err(format!("{host} dejó de responder: {e}").into()) }
        }
    }
    leer(&d)
}
fn cabeza(d: &[u8]) -> Option<(String, usize)> { let i = d.windows(4).position(|w| w == b"\r\n\r\n")?; Some((String::from_utf8_lossy(&d[..i]).to_string(), i + 4)) }
fn campo<'a>(h: &'a str, k: &str) -> Option<&'a str> { h.lines().skip(1).find_map(|l| l.split_once(':').filter(|(a, _)| a.eq_ignore_ascii_case(k)).map(|x| x.1.trim())) }
fn completa(d: &[u8]) -> bool {
    let Some((h, i)) = cabeza(d) else { return false };
    if campo(&h, "transfer-encoding").is_some_and(|v| v.eq_ignore_ascii_case("chunked")) { return trozos(&d[i..]).is_some() }
    campo(&h, "content-length").and_then(|v| v.parse::<usize>().ok()).is_some_and(|n| d.len() - i >= n)
}
fn trozos(mut d: &[u8]) -> Option<Vec<u8>> {
    let mut o = vec![];
    loop {
        let i = d.windows(2).position(|w| w == b"\r\n")?;
        let n = usize::from_str_radix(std::str::from_utf8(&d[..i]).ok()?.split(';').next()?.trim(), 16).ok()?;
        if n == 0 { return Some(o) }
        o.extend_from_slice(d.get(i + 2..(i + 2).checked_add(n)?)?);
        d = d.get(i + 2 + n + 2..)?;
    }
}
fn leer(d: &[u8]) -> R<Respuesta> {
    let (h, i) = cabeza(d).ok_or("Respuesta incompleta del servidor")?;
    let codigo = h.split_whitespace().nth(1).and_then(|c| c.parse().ok()).ok_or("Respuesta inválida del servidor")?;
    let chunk = campo(&h, "transfer-encoding").is_some_and(|v| v.eq_ignore_ascii_case("chunked"));
    if !chunk && campo(&h, "content-length").and_then(|v| v.parse::<usize>().ok()).is_some_and(|n| d.len() - i < n) { return Err("Respuesta cortada".into()) }
    let c = if chunk { trozos(&d[i..]).ok_or("Respuesta cortada")? } else { d[i..].to_vec() };
    Ok(Respuesta { codigo, cuerpo: String::from_utf8_lossy(&c).to_string() })
}
#[cfg(test)]
mod t {
    #[test] fn respuestas() {
        let r = super::leer(b"HTTP/1.1 201 X\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2;x\r\nde\r\n0\r\n\r\n").unwrap(); assert_eq!((r.codigo, r.cuerpo.as_str()), (201, "abcde"));
        assert!(super::leer(b"HTTP/1.1 200 X\r\nContent-Length: 9\r\n\r\nabc").is_err());
        assert!(!super::completa(b"HTTP/1.1 200 X\r\nTransfer-Encoding: chunked\r\n\r\n9\r\nabc"));
    }
}
