//! Factura electrónica de ARCA: autenticación (WSAA) y autorización de comprobantes (WSFEv1).
use crate::{R, Sistema, config::{Arca, CondIva}, http, util, ventas::{Comprobante, Tipo}};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use openssl::{cms::{CMSOptions, CmsContentInfo}, hash::MessageDigest, nid::Nid, pkey::PKey, rsa::Rsa, stack::Stack, x509::{X509, X509NameBuilder, X509ReqBuilder}};
use rusqlite::params;

pub fn nombre_cbte(t: i64) -> &'static str { match t { 1 => "Factura A", 3 => "Nota de Crédito A", 6 => "Factura B", 8 => "Nota de Crédito B", 11 => "Factura C", 13 => "Nota de Crédito C", _ => "Comprobante" } }
pub fn letra(t: i64) -> &'static str { match t { 1 | 3 => "A", 6 | 8 => "B", 11 | 13 => "C", _ => "X" } }
/// Tipo de comprobante según quién vende y quién compra.
pub fn tipo_cbte(yo: CondIva, cliente: i64, nc: bool) -> i64 {
    match (yo, cliente) { (CondIva::Inscripto, 1 | 6 | 13) => if nc { 3 } else { 1 }, (CondIva::Inscripto, _) => if nc { 8 } else { 6 }, _ => if nc { 13 } else { 11 } }
}
#[derive(Debug, PartialEq, Default, Clone)]
pub struct Montos { pub neto: i64, pub exento: i64, /** (código de alícuota, tasa, base, impuesto) */ pub iva: Vec<(i64, i64, i64, i64)>, pub total: i64 }
impl Montos { pub fn total_iva(&self) -> i64 { self.iva.iter().map(|x| x.3).sum() } }
/// Separa neto e IVA de precios que ya lo incluyen. El descuento o recargo general se reparte entre las alícuotas.
pub fn montos(c: &Comprobante, yo: CondIva) -> R<Montos> {
    if yo != CondIva::Inscripto { return Ok(Montos { neto: c.total, total: c.total, ..Default::default() }) }
    let mut g: std::collections::BTreeMap<i64, i64> = Default::default();
    for i in &c.items { *g.entry(i.iva).or_default() += i.total() }
    let mut m = Montos { total: c.total, ..Default::default() };
    let (mut resto, n) = (c.total, g.len());
    for (k, (tasa, b)) in g.into_iter().enumerate() {
        let t = if k + 1 == n { resto } else { util::divr(b as i128 * c.total as i128, c.bruto.max(1) as i128) };
        resto -= t;
        if tasa < 0 { m.exento += t; continue }
        let id = match tasa { 0 => 3, 1050 => 4, 2100 => 5, 2700 => 6, 500 => 8, 250 => 9, _ => return Err(format!("ARCA no admite la alícuota de {} %", util::plata(tasa)).into()) };
        let base = util::divr(t as i128 * 10_000, 10_000 + tasa as i128);
        m.neto += base; m.iva.push((id, tasa, base, t - base));
    }
    Ok(m)
}
fn doc_cliente(c: &Comprobante) -> (i64, String) { match c.persona.as_ref().map(|p| p.doc.as_str()).filter(|d| !d.is_empty()) { Some(d) if d.len() == 11 => (80, d.into()), Some(d) => (96, d.into()), None => (99, "0".into()) } }

/// Genera la clave privada y el pedido de certificado (CSR) que se sube en la página de ARCA.
pub fn pedido_certificado(cuit: &str, razon: &str) -> R<(String, String)> {
    let cuit = util::solo_digitos(cuit);
    if !util::cuit_valido(&cuit) { return Err("Completá un CUIT válido en los datos del negocio".into()) }
    if razon.trim().is_empty() { return Err("Completá la razón social".into()) }
    let k = PKey::from_rsa(Rsa::generate(2048)?)?;
    let mut n = X509NameBuilder::new()?;
    n.append_entry_by_nid(Nid::COUNTRYNAME, "AR")?;
    n.append_entry_by_nid(Nid::ORGANIZATIONNAME, &razon.trim().chars().take(60).collect::<String>())?;
    n.append_entry_by_nid(Nid::COMMONNAME, "ventas")?;
    n.append_entry_by_nid(Nid::SERIALNUMBER, &format!("CUIT {cuit}"))?;
    let mut r = X509ReqBuilder::new()?;
    r.set_subject_name(&n.build())?; r.set_pubkey(&k)?; r.sign(&k, MessageDigest::sha256())?;
    Ok((String::from_utf8(k.private_key_to_pem_pkcs8()?)?, String::from_utf8(r.build().to_pem()?)?))
}
/// Comprueba que el certificado sea el de la clave y devuelve hasta cuándo vale.
pub fn revisar_certificado(a: &Arca) -> R<String> {
    let c = X509::from_pem(a.certificado.as_bytes()).map_err(|_| "El certificado no es un archivo .crt/.pem válido")?;
    let k = PKey::private_key_from_pem(a.llave.as_bytes()).map_err(|_| "La clave privada no es válida")?;
    if !c.public_key()?.public_eq(&k) { return Err("El certificado no corresponde a la clave privada guardada".into()) }
    Ok(c.not_after().to_string())
}
fn firmar(tra: &str, a: &Arca) -> R<String> {
    revisar_certificado(a)?;
    let (c, k) = (X509::from_pem(a.certificado.as_bytes())?, PKey::private_key_from_pem(a.llave.as_bytes())?);
    let v: Stack<X509> = Stack::new()?;
    let m = CmsContentInfo::sign(Some(&c), Some(&k), Some(&v), Some(tra.as_bytes()), CMSOptions::BINARY)?;
    Ok(B64.encode(m.to_der()?))
}
fn esc(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }
fn desesc(s: &str) -> String { s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&#xD;", "").replace("&amp;", "&") }
/// Contenido de la primera etiqueta con ese nombre, con o sin prefijo.
fn tag<'a>(x: &'a str, n: &str) -> Option<&'a str> {
    let mut d = 0;
    while let Some(i) = x[d..].find('<') {
        let i = d + i + 1;
        let f = i + x[i..].find('>')?;
        let nom = x[i..f].split([' ', '\t', '\r', '\n', '/']).next().unwrap_or("");
        if nom.rsplit(':').next() == Some(n) && !x[i..].starts_with('/') {
            if x[i..f].ends_with('/') { return Some("") }
            return Some(&x[f + 1..f + 1 + x[f + 1..].find(&format!("</{nom}>"))?]);
        }
        d = f + 1;
    }
    None
}
fn soap(url: &str, accion: &str, cuerpo: &str) -> R<String> {
    let e = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><soapenv:Envelope xmlns:soapenv=\"http://schemas.xmlsoap.org/soap/envelope/\" xmlns:ar=\"http://ar.gov.afip.dif.FEV1/\" xmlns:w=\"http://wsaa.view.sua.dvadac.desein.afip.gov\"><soapenv:Header/><soapenv:Body>{cuerpo}</soapenv:Body></soapenv:Envelope>");
    let r = http::pedir("POST", url, &[("Content-Type", "text/xml; charset=utf-8"), ("SOAPAction", accion)], Some(&e))?;
    if let Some(f) = tag(&r.cuerpo, "faultstring") { return Err(format!("ARCA: {}", desesc(f)).into()) }
    if r.codigo != 200 { return Err(format!("ARCA respondió con el error {}", r.codigo).into()) }
    Ok(r.cuerpo)
}
fn url_fe(a: &Arca) -> &'static str { if a.produccion { "https://servicios1.afip.gov.ar/wsfev1/service.asmx" } else { "https://wswhomo.afip.gov.ar/wsfev1/service.asmx" } }
fn fe(a: &Arca, m: &str, cuerpo: &str) -> R<String> { soap(url_fe(a), &format!("\"http://ar.gov.afip.dif.FEV1/{m}\""), &format!("<ar:{m}>{cuerpo}</ar:{m}>")) }
fn errores(x: &str) -> String {
    let mut v = vec![];
    for g in ["Errors", "Observaciones"] {
        let mut r = tag(x, g).unwrap_or("");
        while let Some(i) = r.find("<Code>") { r = &r[i..]; v.push(format!("{} ({})", desesc(tag(r, "Msg").unwrap_or("")), tag(r, "Code").unwrap_or(""))); r = &r[6..] }
    }
    v.join(" · ")
}
/// Estado de los servidores de facturación.
pub fn estado(a: &Arca) -> R<String> {
    let r = fe(a, "FEDummy", "")?;
    Ok(format!("Aplicación {} · Base {} · Autenticación {}", tag(&r, "AppServer").unwrap_or("?"), tag(&r, "DbServer").unwrap_or("?"), tag(&r, "AuthServer").unwrap_or("?")))
}

impl Sistema {
    /// Permiso de acceso de ARCA (dura 12 horas); se guarda porque ARCA no entrega otro mientras uno siga vigente.
    fn acceso(&self, a: &Arca) -> R<(String, String)> {
        let huella = crate::base::hex(&openssl::sha::sha256(a.certificado.as_bytes()));
        let k = format!("ta_{}_{huella}", a.produccion);
        let ahora = chrono::Utc::now().timestamp();
        if let Some(b) = self.dato(&k)? && let Ok((t, s, v)) = serde_json::from_slice::<(String, String, i64)>(&b) && v > ahora + 300 { return Ok((t, s)) }
        let f = |m| (chrono::Utc::now() + chrono::Duration::minutes(m)).with_timezone(&chrono::FixedOffset::west_opt(3 * 3600).unwrap()).format("%Y-%m-%dT%H:%M:%S-03:00");
        let tra = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><loginTicketRequest version=\"1.0\"><header><uniqueId>{ahora}</uniqueId><generationTime>{}</generationTime><expirationTime>{}</expirationTime></header><service>wsfe</service></loginTicketRequest>", f(-10), f(10));
        let r = soap(if a.produccion { "https://wsaa.afip.gov.ar/ws/services/LoginCms" } else { "https://wsaahomo.afip.gov.ar/ws/services/LoginCms" }, "\"\"", &format!("<w:loginCms><w:in0>{}</w:in0></w:loginCms>", firmar(&tra, a)?))?;
        let x = desesc(tag(&r, "loginCmsReturn").ok_or("ARCA no devolvió el permiso de acceso")?);
        let (t, s) = (tag(&x, "token").ok_or("Permiso de ARCA sin token")?.to_string(), tag(&x, "sign").ok_or("Permiso de ARCA sin firma")?.to_string());
        let v = tag(&x, "expirationTime").and_then(|v| chrono::DateTime::parse_from_rfc3339(v).ok()).map_or(ahora + 3600, |d| d.timestamp());
        self.poner_dato(&k, &serde_json::to_vec(&(&t, &s, v))?)?;
        Ok((t, s))
    }
    pub fn probar_arca(&self) -> R<String> {
        let c = self.config()?;
        let e = estado(&c.arca)?;
        let (t, s) = self.acceso(&c.arca)?;
        let n = self.ultimo(&c.arca, &auth(&t, &s, &c.negocio.cuit), tipo_cbte(c.negocio.iva, 5, false))?;
        Ok(format!("{e}. Punto de venta {}: último número {n}.", c.arca.punto))
    }
    fn ultimo(&self, a: &Arca, au: &str, tipo: i64) -> R<i64> {
        let r = fe(a, "FECompUltimoAutorizado", &format!("{au}<ar:PtoVta>{}</ar:PtoVta><ar:CbteTipo>{tipo}</ar:CbteTipo>", a.punto))?;
        let e = errores(&r);
        if !e.is_empty() { return Err(format!("ARCA: {e}").into()) }
        Ok(tag(&r, "CbteNro").ok_or("ARCA no informó el último número")?.trim().parse()?)
    }
    /// Pide el CAE. Puede demorar: llamar desde otro hilo con `otra()`. Si se corta la conexión después de enviar, al
    /// reintentar primero consulta si aquel número quedó autorizado, para no facturar dos veces.
    pub fn facturar(&self, id: i64) -> R<Comprobante> {
        let c = self.comprobante(id)?;
        if c.cae.is_some() { return Ok(c) }
        if !matches!(c.tipo, Tipo::Venta | Tipo::Devolucion) { return Err("Este comprobante no lleva factura".into()) }
        if c.anulado.is_some() { return Err("Está anulado".into()) }
        let r = self.facturar_en(&c);
        if let Err(e) = &r { self.db.execute("UPDATE comprobantes SET arca_estado='error',arca_error=? WHERE id=? AND cae IS NULL", params![e.to_string(), id])?; }
        r?;
        self.comprobante(id)
    }
    fn facturar_en(&self, c: &Comprobante) -> R<()> {
        let cfg = self.config()?;
        let a = &cfg.arca;
        if !a.activo { return Err("La facturación de ARCA no está activada en Configuración".into()) }
        let orig = match (c.tipo, c.relacion) { (Tipo::Devolucion, Some(r)) => { let o = self.comprobante(r)?; if o.cae.is_none() { return Err("La venta original no tiene factura electrónica".into()) } Some(o) } _ => None };
        let cond = c.persona.as_ref().map_or(5, |p| p.iva);
        // La nota de crédito va con la misma letra que la factura que corrige.
        let tipo = match orig.as_ref().and_then(|o| o.cbte_tipo) { Some(1) => 3, Some(6) => 8, Some(11) => 13, _ => tipo_cbte(cfg.negocio.iva, cond, c.tipo == Tipo::Devolucion) };
        if c.total <= 0 { return Err("El total tiene que ser mayor que cero para facturar".into()) }
        let m = montos(c, cfg.negocio.iva)?;
        let (dt, dn) = doc_cliente(c);
        let (t, s) = self.acceso(a)?;
        let au = auth(&t, &s, &cfg.negocio.cuit);
        if let (Some(n), Some(pv), Some(tp)) = (c.cbte_nro, c.pto_vta, c.cbte_tipo) {
            let r = fe(a, "FECompConsultar", &format!("{au}<ar:FeCompConsReq><ar:CbteTipo>{tp}</ar:CbteTipo><ar:CbteNro>{n}</ar:CbteNro><ar:PtoVta>{pv}</ar:PtoVta></ar:FeCompConsReq>"))?;
            let usado: bool = self.db.query_row("SELECT EXISTS(SELECT 1 FROM comprobantes WHERE id<>? AND cae IS NOT NULL AND cbte_tipo=? AND pto_vta=? AND cbte_nro=?)", params![c.id, tp, pv, n], |r| r.get(0))?;
            if let Some(cae) = tag(&r, "CodAutorizacion").filter(|x| !x.is_empty()) {
                let igual = tag(&r, "ImpTotal").and_then(|x| util::numero(x, 100, true)) == Some(m.total) && tag(&r, "DocNro").map(str::trim) == Some(dn.as_str());
                if igual && !usado { return self.con_cae(c.id, cae, tag(&r, "FchVto").unwrap_or(""), tag(&r, "CbteFch")) }
            } else if !errores(&r).contains("(602)") { return Err(format!("No se pudo confirmar el envío anterior: {}", errores(&r)).into()) }
        }
        let n = self.ultimo(a, &au, tipo)? + 1;
        let f = chrono::Utc::now().with_timezone(&chrono::FixedOffset::west_opt(3 * 3600).unwrap()).format("%Y%m%d").to_string();
        let iva = if m.iva.is_empty() { String::new() } else { format!("<ar:Iva>{}</ar:Iva>", m.iva.iter().map(|(i, _, b, x)| format!("<ar:AlicIva><ar:Id>{i}</ar:Id><ar:BaseImp>{}</ar:BaseImp><ar:Importe>{}</ar:Importe></ar:AlicIva>", util::dec(*b), util::dec(*x))).collect::<String>()) };
        let aso = orig.map(|o| format!("<ar:CbtesAsoc><ar:CbteAsoc><ar:Tipo>{}</ar:Tipo><ar:PtoVta>{}</ar:PtoVta><ar:Nro>{}</ar:Nro><ar:Cuit>{}</ar:Cuit><ar:CbteFch>{}</ar:CbteFch></ar:CbteAsoc></ar:CbtesAsoc>", o.cbte_tipo.unwrap_or(0), o.pto_vta.unwrap_or(0), o.cbte_nro.unwrap_or(0), util::solo_digitos(&cfg.negocio.cuit), util::solo_digitos(o.arca_fecha.as_deref().unwrap_or("")))).unwrap_or_default();
        self.db.execute("UPDATE comprobantes SET cbte_tipo=?,pto_vta=?,cbte_nro=?,arca_estado='pendiente',arca_error='' WHERE id=?", params![tipo, a.punto, n, c.id])?;
        let r = fe(a, "FECAESolicitar", &format!("{au}<ar:FeCAEReq><ar:FeCabReq><ar:CantReg>1</ar:CantReg><ar:PtoVta>{}</ar:PtoVta><ar:CbteTipo>{tipo}</ar:CbteTipo></ar:FeCabReq><ar:FeDetReq><ar:FECAEDetRequest><ar:Concepto>1</ar:Concepto><ar:DocTipo>{dt}</ar:DocTipo><ar:DocNro>{dn}</ar:DocNro><ar:CbteDesde>{n}</ar:CbteDesde><ar:CbteHasta>{n}</ar:CbteHasta><ar:CbteFch>{f}</ar:CbteFch><ar:ImpTotal>{}</ar:ImpTotal><ar:ImpTotConc>0</ar:ImpTotConc><ar:ImpNeto>{}</ar:ImpNeto><ar:ImpOpEx>{}</ar:ImpOpEx><ar:ImpTrib>0</ar:ImpTrib><ar:ImpIVA>{}</ar:ImpIVA><ar:MonId>PES</ar:MonId><ar:MonCotiz>1</ar:MonCotiz><ar:CondicionIVAReceptorId>{cond}</ar:CondicionIVAReceptorId>{aso}{iva}</ar:FECAEDetRequest></ar:FeDetReq></ar:FeCAEReq>",
            a.punto, util::dec(m.total), util::dec(m.neto), util::dec(m.exento), util::dec(m.total_iva())))?;
        match tag(&r, "CAE").filter(|x| !x.trim().is_empty()) {
            Some(cae) => self.con_cae(c.id, cae, tag(&r, "CAEFchVto").unwrap_or(""), Some(&f)),
            None => {
                let e = errores(&r);
                // Rechazo expreso: ese número no se usó. Cualquier otra cosa queda en trámite, para consultar después.
                if tag(&r, "Resultado").is_some_and(|x| x.trim() == "R") { self.db.execute("UPDATE comprobantes SET cbte_tipo=NULL,pto_vta=NULL,cbte_nro=NULL WHERE id=?", [c.id])?; }
                Err(format!("ARCA no autorizó: {}", if e.is_empty() { "sin detalle" } else { &e }).into())
            }
        }
    }
    fn con_cae(&self, id: i64, cae: &str, vto: &str, fecha: Option<&str>) -> R<()> {
        self.db.execute("UPDATE comprobantes SET cae=?,cae_vence=?,arca_fecha=?,arca_estado='autorizado',arca_error='' WHERE id=?", params![cae.trim(), guiones(vto), fecha.map(guiones), id])?; Ok(())
    }
}
fn guiones(f: &str) -> String { let f = f.trim(); if f.len() == 8 && f.is_ascii() { format!("{}-{}-{}", &f[..4], &f[4..6], &f[6..]) } else { f.into() } }
fn auth(t: &str, s: &str, cuit: &str) -> String { format!("<ar:Auth><ar:Token>{}</ar:Token><ar:Sign>{}</ar:Sign><ar:Cuit>{}</ar:Cuit></ar:Auth>", esc(t), esc(s), util::solo_digitos(cuit)) }
/// Dirección del QR obligatorio de la factura.
pub fn qr(c: &Comprobante, cuit: &str) -> Option<String> {
    let (dt, dn) = doc_cliente(c);
    let j = format!("{{\"ver\":1,\"fecha\":\"{}\",\"cuit\":{},\"ptoVta\":{},\"tipoCmp\":{},\"nroCmp\":{},\"importe\":{},\"moneda\":\"PES\",\"ctz\":1,\"tipoDocRec\":{dt},\"nroDocRec\":{dn},\"tipoCodAut\":\"E\",\"codAut\":{}}}",
        c.arca_fecha.as_deref()?, util::solo_digitos(cuit), c.pto_vta?, c.cbte_tipo?, c.cbte_nro?, util::dec(c.total), c.cae.as_ref()?);
    Some(format!("https://www.arca.gob.ar/fe/qr/?p={}", B64.encode(j)))
}
#[cfg(test)]
mod t {
    use super::*;
    #[test] fn xml() {
        let x = "<s:Env><a:FEx b=\"1\"><Errors><Err><Code>10</Code><Msg>uno</Msg></Err><Err><Code>11</Code><Msg>d &amp; s</Msg></Err></Errors><CAE/></a:FEx></s:Env>";
        assert_eq!(errores(x), "uno (10) · d & s (11)"); assert_eq!(tag(x, "CAE"), Some("")); assert_eq!(tag(x, "No"), None);
    }
    #[test] fn certificado_y_firma() {
        let (k, csr) = pedido_certificado("20-12345678-6", "Prueba SA").unwrap();
        assert!(csr.contains("CERTIFICATE REQUEST"));
        let key = PKey::private_key_from_pem(k.as_bytes()).unwrap();
        let mut b = X509::builder().unwrap();
        let mut n = X509NameBuilder::new().unwrap(); n.append_entry_by_nid(Nid::COMMONNAME, "x").unwrap(); let n = n.build();
        b.set_version(2).unwrap(); b.set_subject_name(&n).unwrap(); b.set_issuer_name(&n).unwrap(); b.set_pubkey(&key).unwrap();
        b.set_not_before(&openssl::asn1::Asn1Time::days_from_now(0).unwrap()).unwrap(); b.set_not_after(&openssl::asn1::Asn1Time::days_from_now(9).unwrap()).unwrap();
        b.sign(&key, MessageDigest::sha256()).unwrap();
        let mut a = Arca { certificado: String::from_utf8(b.build().to_pem().unwrap()).unwrap(), llave: k, ..Default::default() };
        let mut m = CmsContentInfo::from_der(&B64.decode(firmar("<hola/>", &a).unwrap()).unwrap()).unwrap();
        let mut o = vec![];
        m.verify(None, None, None, Some(&mut o), CMSOptions::NO_SIGNER_CERT_VERIFY | CMSOptions::BINARY).unwrap();
        assert_eq!(o, b"<hola/>");
        a.llave = pedido_certificado("20-12345678-6", "Otra").unwrap().0;
        assert!(revisar_certificado(&a).is_err());
    }
    #[test] fn letras() { use CondIva::*; assert_eq!(tipo_cbte(Inscripto, 1, false), 1); assert_eq!(tipo_cbte(Inscripto, 6, true), 3); assert_eq!(tipo_cbte(Inscripto, 5, false), 6); assert_eq!(tipo_cbte(Monotributo, 1, true), 13); }
}
