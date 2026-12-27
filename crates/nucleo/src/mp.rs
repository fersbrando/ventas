//! Mercado Pago: cobro con QR dinámico por la API de Órdenes.
use crate::{R, base, http, util};
use serde_json::{Value, json};
const URL: &str = "https://api.mercadopago.com";

#[derive(Clone, Debug)]
pub struct Orden { pub id: String, pub estado: String, pub qr: String, pub pago: String }
#[derive(Clone, Debug)]
pub struct CajaMp { pub id: i64, pub nombre: String, pub externo: String }

fn pedir(token: &str, m: &str, ruta: &str, cuerpo: Option<Value>, idem: Option<&str>) -> R<Value> {
    if token.trim().is_empty() { return Err("Falta el Access Token de Mercado Pago en Configuración".into()) }
    let au = format!("Bearer {}", token.trim());
    let mut h = vec![("Authorization", au.as_str()), ("Content-Type", "application/json")];
    if let Some(i) = idem { h.push(("X-Idempotency-Key", i)) }
    let r = http::pedir(m, &format!("{URL}{ruta}"), &h, cuerpo.map(|c| c.to_string()).as_deref())?;
    let v: Value = serde_json::from_str(&r.cuerpo).unwrap_or(Value::Null);
    if (200..300).contains(&r.codigo) { return Ok(v) }
    let d = v["errors"][0]["message"].as_str().or(v["message"].as_str()).unwrap_or("sin detalle");
    Err(match r.codigo { 401 | 403 => format!("Mercado Pago rechazó el Access Token ({d})"), c => format!("Mercado Pago ({c}): {d}") }.into())
}
fn orden(v: &Value) -> R<Orden> {
    let s = |x: &Value| x.as_str().unwrap_or("").to_string();
    let o = Orden { id: s(&v["id"]), estado: s(&v["status"]), qr: s(&v["type_response"]["qr_data"]), pago: s(&v["transactions"]["payments"][0]["id"]) };
    if o.id.is_empty() { Err("Mercado Pago no devolvió la orden".into()) } else { Ok(o) }
}
/// Pide el QR por el importe. `referencia` identifica el cobro: con la misma, un reintento no genera otra orden.
pub fn crear(token: &str, caja: &str, monto: i64, detalle: &str, referencia: &str) -> R<Orden> {
    if caja.trim().is_empty() { return Err("Elegí la caja de Mercado Pago en Configuración".into()) }
    let m = util::dec(monto);
    let o = orden(&pedir(token, "POST", "/v1/orders", Some(json!({
        "type": "qr", "total_amount": m, "description": detalle, "external_reference": referencia, "expiration_time": "PT10M",
        "config": { "qr": { "external_pos_id": caja, "mode": "dynamic" } },
        "transactions": { "payments": [{ "amount": m }] },
        "items": [{ "title": detalle, "unit_price": m, "quantity": 1, "unit_measure": "unit" }]
    })), Some(referencia))?)?;
    if o.qr.is_empty() { return Err("Mercado Pago no devolvió el código QR".into()) }
    Ok(o)
}
fn id_valido(id: &str) -> R<&str> { if !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric()) { Ok(id) } else { Err("Orden inválida".into()) } }
pub fn consultar(token: &str, id: &str) -> R<Orden> { orden(&pedir(token, "GET", &format!("/v1/orders/{}", id_valido(id)?), None, None)?) }
/// Cancela; si justo se pagó, devuelve la orden ya cobrada.
pub fn cancelar(token: &str, id: &str) -> R<Orden> {
    match pedir(token, "POST", &format!("/v1/orders/{}/cancel", id_valido(id)?), None, Some(&referencia()?)) { Ok(v) => orden(&v), Err(e) => match consultar(token, id) { Ok(o) if o.estado != "created" => Ok(o), _ => Err(e) } }
}
/// Devuelve el total del cobro al cliente.
pub fn reembolsar(token: &str, id: &str) -> R<()> { pedir(token, "POST", &format!("/v1/orders/{}/refund", id_valido(id)?), None, Some(&format!("devolucion-{id}")))?; Ok(()) }
pub fn referencia() -> R<String> { Ok(format!("venta-{}", base::hex(&base::azar(12)?))) }
pub fn cuenta(token: &str) -> R<String> { let v = pedir(token, "GET", "/users/me", None, None)?; Ok(v["nickname"].as_str().unwrap_or("cuenta sin nombre").into()) }
pub fn cajas(token: &str) -> R<Vec<CajaMp>> {
    let v = pedir(token, "GET", "/pos?limit=50", None, None)?;
    Ok(v["results"].as_array().into_iter().flatten().map(|p| CajaMp { id: p["id"].as_i64().unwrap_or(0), nombre: p["name"].as_str().unwrap_or("").into(), externo: p["external_id"].as_str().unwrap_or("").into() }).collect())
}
/// Las cajas creadas desde la página de Mercado Pago pueden no tener identificador externo; hace falta para cobrar.
pub fn identificar(token: &str, c: &CajaMp) -> R<String> {
    if !c.externo.is_empty() { return Ok(c.externo.clone()) }
    let e = format!("VENTAS{}", c.id);
    pedir(token, "PUT", &format!("/pos/{}", c.id), Some(json!({ "external_id": e })), None)?;
    Ok(e)
}
#[cfg(test)]
mod t {
    #[test] fn respuesta() {
        let o = super::orden(&serde_json::json!({"id":"ORD1","status":"created","type_response":{"qr_data":"0002"},"transactions":{"payments":[{"id":"PAY1"}]}})).unwrap();
        assert_eq!((o.id.as_str(), o.qr.as_str(), o.pago.as_str()), ("ORD1", "0002", "PAY1")); assert!(super::id_valido("../x").is_err());
    }
}
