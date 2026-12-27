use std::{io::Read, path::PathBuf};
use ventas_nucleo::{*, catalogo::*, config::*, impresion::Contenido, importar::*, reportes::Informe, usuarios::*, ventas::{*, Tipo}};

struct T(Sistema, PathBuf);
impl Drop for T { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.1); } }
fn nuevo(n: &str) -> T {
    let d = std::env::temp_dir().join(format!("ventas-prueba-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let mut s = Sistema::abrir(&d, None).unwrap();
    s.guardar_usuario(&Usuario { usuario: "admin".into(), nombre: "Dueño".into(), rol: "Administrador".into(), permisos: permisos_de("Administrador"), activo: true, id: 0 }, "clave").unwrap();
    s.entrar("ADMIN", "clave").unwrap();
    T(s, d)
}
fn prod(s: &Sistema, cod: &str, nom: &str, precio: i64, stock: i64) -> Producto { let id = s.guardar_producto(&Producto { codigo: cod.into(), nombre: nom.into(), costo: precio / 2, precio, stock, categoria: "Cosas".into(), ..Default::default() }).unwrap(); s.producto(id).unwrap() }
fn pago(clase: Clase, monto: i64) -> Pago { Pago { medio: format!("{clase:?}"), clase, monto, referencia: String::new() } }
fn vender(s: &Sistema, i: Vec<Item>, p: Vec<Pago>) -> R<i64> { let a = p.iter().map(|p| p.monto).sum::<i64>() - i.iter().map(Item::total).sum::<i64>(); s.emitir(&Nuevo { items: i, pagos: p, ajuste: a, ..Default::default() }) }
fn err<X>(r: R<X>, t: &str) { let e = r.err().expect("tenía que fallar").to_string(); assert!(e.contains(t), "{e}") }

#[test] fn base_cifrada_y_contrasena() {
    let t = nuevo("cifrada"); let (s, d) = (&t.0, &t.1);
    prod(s, "1", "Secretísimo", 100, 0);
    s.db.pragma_update(None, "wal_checkpoint", "TRUNCATE").ok();
    for f in ["ventas.db", "ventas.db-wal"] { if let Ok(b) = std::fs::read(d.join(f)) { assert!(!b.starts_with(b"SQLite format 3")); assert!(!b.windows(6).any(|w| w == b"Secret"), "texto a la vista en {f}") } }
    s.cambiar_clave_base(Some("mi clave")).unwrap();
    assert!(Sistema::pide_clave(d)); err(Sistema::abrir(d, Some("otra")), "incorrecta"); err(Sistema::abrir(d, None), "incorrecta");
    assert!(Sistema::abrir(d, Some("mi clave")).unwrap().por_codigo("1").unwrap().is_some());
}
#[test] fn venta_stock_caja_y_anulacion() {
    let t = nuevo("venta"); let s = &t.0;
    let (a, b) = (prod(s, "7791234567898", "Martillo", 1_000_00, 10_000), prod(s, "2", "Cable", 333, 5_500));
    let it = || vec![Item::de(&a, 2_000), Item::de(&b, 1_500)];
    err(vender(s, it(), vec![pago(Clase::Efectivo, 200_500)]), "caja está cerrada");
    assert_eq!(s.producto(a.id).unwrap().stock, 10_000, "un error no deja nada a medias");
    s.abrir_caja(500_00).unwrap(); err(s.abrir_caja(0), "ya está abierta");
    assert_eq!(it()[1].total(), 500);
    let v = vender(s, it(), vec![pago(Clase::Efectivo, 100_000), pago(Clase::Tarjeta, 100_500)]).unwrap();
    assert_eq!((s.producto(a.id).unwrap().stock, s.producto(b.id).unwrap().stock), (8_000, 4_000));
    let r = s.resumen_caja(s.sesion().unwrap().unwrap().id).unwrap();
    assert_eq!((r.esperado, r.ventas, r.ventas_total), (50_000 + 100_000, 1, 200_500));
    err(s.anular(v, " "), "motivo"); s.anular(v, "error").unwrap(); err(s.anular(v, "otra"), "Ya estaba");
    assert_eq!((s.producto(a.id).unwrap().stock, s.producto(b.id).unwrap().stock), (10_000, 5_500));
    s.ingreso_egreso(false, 10_000, "Retiro").unwrap(); err(s.ingreso_egreso(true, 0, "x"), "mayor");
    let x = s.cierre_parcial().unwrap(); assert_eq!((x.esperado, x.cerrada, x.anuladas), (40_000, false, 1));
    let z = s.cerrar_caja(39_000, "falta").unwrap(); assert_eq!((z.esperado, z.contado), (40_000, Some(39_000)));
    assert!(s.sesion().unwrap().is_none()); assert_eq!(s.resumen_caja(z.sesion).unwrap(), z); err(s.cerrar_caja(0, ""), "cerrada");
    let mut c = s.config().unwrap(); c.vender_sin_stock = false; s.guardar_config(&c).unwrap(); s.abrir_caja(0).unwrap();
    err(vender(s, vec![Item::de(&a, 11_000)], vec![pago(Clase::Efectivo, 11_000_00)]), "No alcanza");
    err(s.emitir(&Nuevo { items: it(), pagos: vec![pago(Clase::Efectivo, 1)], ..Default::default() }), "pagos suman");
}
#[test] fn devoluciones_parciales_cuadran() {
    let t = nuevo("devol"); let s = &t.0;
    let a = prod(s, "1", "Remera", 999, 10_000); s.abrir_caja(0).unwrap();
    let v = vender(s, vec![Item::de(&a, 3_000)], vec![pago(Clase::Efectivo, 2_000), pago(Clase::Tarjeta, 700)]).unwrap();
    for q in [1_000, 1_000] { s.devolver(v, &[q], None, "cambio").unwrap(); }
    err(s.devolver(v, &[2_000], None, "x"), "supera"); err(s.anular(v, "x"), "devoluciones");
    s.devolver(v, &[1_000], None, "x").unwrap();
    assert_eq!(s.devolvible(v).unwrap(), [0]); assert_eq!(s.producto(a.id).unwrap().stock, 10_000);
    let r = s.resumen_caja(1).unwrap(); assert_eq!(r.devoluciones, 2_700); assert_eq!(r.medios.iter().map(|m| m.1).sum::<i64>(), 0);
    let h = util::hoy(); let x = s.totales(&h, &h).unwrap(); assert_eq!((x.total, x.ganancia), (0, 0));
}
#[test] fn cuenta_corriente_compras_y_documentos() {
    let t = nuevo("cuenta"); let s = &t.0;
    let a = prod(s, "1", "Taladro", 10_000, 0); s.abrir_caja(100_000).unwrap();
    let mut p = Persona { nombre: "Ana Pérez".into(), doc: "20-12345678-5".into(), limite: 15_000, ..Default::default() };
    err(s.guardar_persona(&p), "CUIT"); p.doc = "20-12345678-6".into(); p.id = s.guardar_persona(&p).unwrap();
    let n = |tipo, per: &Persona, items: Vec<Item>, pagos| Nuevo { tipo, persona: Some(per.clone()), items, pagos, mueve_stock: true, ..Default::default() };
    s.emitir(&n(Tipo::Venta, &p, vec![Item::de(&a, 1_000)], vec![pago(Clase::Cuenta, 10_000)])).unwrap();
    err(s.emitir(&n(Tipo::Venta, &p, vec![Item::de(&a, 1_000)], vec![pago(Clase::Cuenta, 10_000)])), "límite");
    let rec = s.emitir(&n(Tipo::Recibo, &p, vec![], vec![pago(Clase::Efectivo, 4_000)])).unwrap();
    assert_eq!(s.persona(p.id).unwrap().saldo, 6_000); s.anular(rec, "mal").unwrap(); assert_eq!(s.persona(p.id).unwrap().saldo, 10_000);
    assert_eq!(s.personas("cliente", "perez").unwrap().len(), 1);
    let mut q = Persona { tipo: "proveedor".into(), nombre: "Mayorista".into(), ..Default::default() }; q.id = s.guardar_persona(&q).unwrap();
    let mut i = Item::de(&a, 5_000); i.precio = 6_000;
    let c = s.comprar(&n(Tipo::Compra, &q, vec![i], vec![pago(Clase::Cuenta, 30_000)]), true).unwrap();
    let z = s.producto(a.id).unwrap(); assert_eq!((z.stock, z.costo, z.precio), (4_000, 6_000, 12_000)); assert_eq!(s.persona(q.id).unwrap().saldo, 30_000);
    let r = s.emitir(&n(Tipo::Remito, &p, vec![Item::de(&z, 1_000)], vec![])).unwrap(); assert_eq!(s.producto(a.id).unwrap().stock, 3_000);
    let e = s.emitir(&n(Tipo::Presupuesto, &p, vec![Item::de(&z, 1_000)], vec![])).unwrap(); assert_eq!(s.producto(a.id).unwrap().stock, 3_000);
    let mut cfg = s.config().unwrap();
    for papel in Papel::TODOS { for apaisado in [false, true] { cfg.hojas.papel = papel; cfg.hojas.apaisado = apaisado; s.guardar_config(&cfg).unwrap();
        for id in [r, e, c, rec] { let (_, k) = s.contenido_comprobante(id, true).unwrap(); let d = s.dibujar(&k).unwrap(); assert!(d.pdf("x").starts_with(b"%PDF")); for o in d.paginas.iter().flatten() { if let doc::Op::Texto { x, y, tam, letra, s, .. } = o { assert!(*x >= 0. && x + doc::ancho(s, *tam, *letra) <= d.ancho + 1. && *y <= d.alto, "{papel:?} {apaisado}: «{s}» se sale de la hoja") } } } } }
    for (k, _) in Informe::TODOS { s.informe(k, "2020-01-01", "2099-01-01").unwrap(); }
}
#[test] fn permisos() {
    let mut t = nuevo("permisos"); let s = &mut t.0;
    s.guardar_usuario(&Usuario { usuario: "caja".into(), nombre: "Caja".into(), rol: "Cajero".into(), permisos: permisos_de("Cajero"), activo: true, id: 0 }, "1234").unwrap();
    let mut a = s.usuarios().unwrap().into_iter().find(|u| u.usuario == "admin").unwrap(); a.activo = false; err(s.guardar_usuario(&a, ""), "administrador");
    err(s.entrar("caja", "mal"), "incorrectos"); s.entrar("caja", "1234").unwrap();
    s.abrir_caja(0).unwrap(); err(s.cerrar_caja(0, ""), "permiso"); err(s.anular(1, "x"), "permiso"); err(s.respaldar("12345678"), "permiso"); err(s.informe(Informe::Dia, "", ""), "permiso");
}
#[test] fn respaldo_ida_y_vuelta() {
    let (a, mut b) = (nuevo("resp-a"), nuevo("resp-b"));
    prod(&a.0, "77", "Yerba", 5_000, 3_000); prod(&b.0, "88", "Viejo", 1, 0);
    let c = a.0.respaldar("contraseña larga").unwrap(); assert!(!c.windows(5).any(|w| w == b"Yerba"));
    let otra = b.0.otra().unwrap();
    err(b.0.restaurar(&c, "equivocada"), "contraseña"); assert!(b.0.por_codigo("88").unwrap().is_some());
    b.0.restaurar(&c, "contraseña larga").unwrap();
    assert_eq!(b.0.por_codigo("77").unwrap().unwrap().stock, 3_000); assert!(b.0.por_codigo("88").unwrap().is_none()); assert!(otra.por_codigo("77").unwrap().is_some());
    drop(otra); let d = b.1.clone(); let s = Sistema::abrir(&d, None).unwrap(); assert!(s.por_codigo("77").unwrap().is_some());
    assert!(s.copia_diaria().unwrap().is_some()); assert!(s.copia_diaria().unwrap().is_none());
    assert!(std::fs::read_dir(d.join("copias")).unwrap().flatten().any(|f| f.file_name().to_string_lossy().starts_with("antes-de-restaurar")));
}
#[test] fn importar_y_exportar() {
    let t = nuevo("importar"); let s = &t.0;
    let csv = "Código;Descripción;Precio de venta;Costo;Stock;Proveedor;IVA\n001;Ñandú de peluche;1.234,56;1.000;2,5;Juguetes SA;21\n002;Pelota;$ 500;300;10;Juguetes SA;10,5\n7,79E+12;Roto;1;1;1;;21\n003;Mal precio;abc;1;1;;21\n;;;;;;\n";
    let b = encoding_rs::WINDOWS_1252.encode(csv).0.into_owned();
    let p = leer("lista.txt", &b, 0, None).unwrap(); assert!(p.detalle.contains("1252") && p.detalle.contains("«;»"), "{}", p.detalle);
    let m = sugerir(&p.filas[0], &[]); assert!(m.iter().all(Option::is_some), "{m:?}");
    let op = Opciones::default();
    let sim = s.importar(&p.filas, &m, &op, true, |_| {}).unwrap(); assert_eq!(s.contar(&Filtro::default()).unwrap().0, 0);
    let r = s.importar(&p.filas, &m, &op, false, |_| {}).unwrap(); assert_eq!(r, sim); assert_eq!((r.nuevos, r.errores.len()), (2, 2), "{r:?}");
    let x = s.por_codigo("001").unwrap().unwrap(); assert_eq!((x.nombre.as_str(), x.precio, x.costo, x.stock, x.iva), ("Ñandú de peluche", 123_456, 100_000, 2_500, 2_100)); assert!(x.proveedor_id.is_some());
    assert_eq!(s.importar(&p.filas, &m, &op, false, |_| {}).unwrap().iguales, 2);
    assert_eq!(s.importar(&p.filas, &m, &Opciones { stock: ModoStock::Sumar, ..op.clone() }, false, |_| {}).unwrap().actualizados, 2); assert_eq!(s.por_codigo("002").unwrap().unwrap().stock, 20_000);
    let tab = s.tabla_productos(&Filtro::default(), true).unwrap();
    // Lo que se exporta se vuelve a importar igual, en los dos formatos.
    for ext in ["csv", "xlsx"] {
        let b = exportar::guardar(&tab, ext, &s.config().unwrap(), &[]).unwrap();
        let p = leer("x", &b, 0, None).unwrap(); assert_eq!(p.filas.len(), 3); let m = sugerir(&p.filas[0], &[]);
        let o = nuevo(&format!("reimp-{ext}")); let r = o.0.importar(&p.filas, &m, &op, false, |_| {}).unwrap(); assert_eq!((r.nuevos, r.errores.len()), (2, 0), "{ext} {r:?}");
        let y = o.0.por_codigo("001").unwrap().unwrap(); assert_eq!((y.nombre, y.precio, y.costo, y.stock, y.iva), (x.nombre.clone(), x.precio, x.costo, 5_000, x.iva), "{ext}");
    }
    assert!(exportar::guardar(&tab, "pdf", &s.config().unwrap(), &[]).unwrap().len() > 500);
    assert!(leer("x", &[0, 1, 2, 0, 0], 0, None).is_err());
}
#[test] fn buscador_y_escaner() {
    let t = nuevo("buscar"); let s = &t.0;
    let a = prod(s, "12345", "Queso Cremoso", 800_000, 0); prod(s, "2", "Queso rallado 100%", 100, 1_000); prod(s, "3", "Jamón", 100, 0);
    let n = |x: &str| s.buscar(&Filtro { texto: x.into(), ..Default::default() }).unwrap().len();
    assert_eq!((n("queso"), n("crem QUES"), n("queso -rallado"), n("jamon"), n("100%"), n("0%0"), n("cosas")), (2, 1, 1, 1, 1, 0, 3));
    assert_eq!(s.buscar(&Filtro { stock: FStock::Con, hasta: Some(500), ..Default::default() }).unwrap().len(), 1);
    s.poner_codigos(a.id, &["ABC".into()]).unwrap(); assert_eq!(s.escanear("ABC").unwrap().unwrap().0.id, a.id); err(s.poner_codigos(a.id, &["3".into()]), "en uso");
    let mut c = s.config().unwrap(); c.balanza.activa = true; s.guardar_config(&c).unwrap();
    let e = "201234501250"; let e = format!("{e}{}", util::ean_control(e)); assert_eq!(s.escanear(&e).unwrap().unwrap().1, 1_250);
    c.balanza.importe = true; s.guardar_config(&c).unwrap(); let e = "201234504000"; let e = format!("{e}{}", util::ean_control(e)); assert_eq!(s.escanear(&e).unwrap().unwrap().1, 500);
    assert_eq!(s.actualizar_precios(&Filtro { texto: "cremoso".into(), ..Default::default() }, 1_000, false, 0).unwrap(), 1); assert_eq!(s.producto(a.id).unwrap().precio, 880_000);
    assert_eq!(s.codigo_nuevo().unwrap().len(), 13);
}
#[test] fn cola_de_impresion() {
    let t = nuevo("cola"); let s = &t.0;
    let a = prod(s, "1", "Ñoquis", 1_000, 0); s.abrir_caja(0).unwrap(); let v = vender(s, vec![Item::de(&a, 1_000)], vec![pago(Clase::Efectivo, 1_000)]).unwrap();
    s.imprimir_comprobante(v, false, 1).unwrap(); assert!(s.imprimir_siguiente().unwrap()); assert!(!s.imprimir_siguiente().unwrap());
    let c = s.cola().unwrap(); assert_eq!(c[0].estado, "listo"); assert!(c[0].error.contains(".pdf"));
    // Impresora de red simulada: llega el ticket con su codificación y el corte.
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap(); let mut cfg = s.config().unwrap(); cfg.termica.conexion = Conexion::Red(l.local_addr().unwrap().to_string()); s.guardar_config(&cfg).unwrap();
    let h = std::thread::spawn(move || { let mut b = vec![]; l.accept().unwrap().0.read_to_end(&mut b).unwrap(); b });
    s.reimprimir(c[0].id).unwrap(); s.imprimir_siguiente().unwrap(); let b = h.join().unwrap();
    assert!(b.starts_with(&[0x1b, b'@'])); assert!(b.windows(6).any(|w| w == [0xA5, b'o', b'q', b'u', b'i', b's'])); assert!(b.ends_with(&[0x1d, b'V', 66, 0]));
    assert_eq!(s.cola().unwrap()[0].intentos, 2);
    s.imprimir_comprobante(v, false, 1).unwrap(); s.imprimir_siguiente().unwrap(); let x = s.cola().unwrap()[0].clone(); assert_eq!(x.estado, "error"); s.cancelar_impresion(x.id).unwrap(); err(s.cancelar_impresion(x.id), "Ya se envió");
    for mm in [55., 80.] { cfg.termica.medida(mm); for r in formatos::ticket(&s.comprobante(v).unwrap(), &cfg) { if let formatos::Lt::Izq(x) = r { assert!(x.len() < 200) } } let d = formatos::ticket_doc(&formatos::ticket_prueba(&cfg), &cfg.termica, &[]).unwrap(); assert!((d.ancho - mm * 72. / 25.4).abs() < 0.1); }
    assert!(matches!(s.contenido_cola(x.id).unwrap(), Contenido::Ticket(_)));
}
#[test] fn montos_de_factura() {
    let t = nuevo("arca"); let s = &t.0; s.abrir_caja(0).unwrap();
    let i = |precio, iva| Item { producto_id: None, codigo: String::new(), nombre: "x".into(), cantidad: 1_000, unidad: "u".into(), precio, costo: 0, iva, descuento: 0 };
    let v = vender(s, vec![i(12_100, 2_100), i(11_050, 1_050), i(5_000, -1)], vec![pago(Clase::Efectivo, 28_149)]).unwrap();
    let c = s.comprobante(v).unwrap(); let m = arca::montos(&c, CondIva::Inscripto).unwrap(); assert_eq!(m.neto + m.exento + m.total_iva(), 28_149);
    let m = arca::montos(&s.comprobante(v).unwrap(), CondIva::Monotributo).unwrap(); assert_eq!((m.neto, m.iva.len()), (28_149, 0));
    err(s.facturar(v), "no está activada"); assert_eq!(s.comprobante(v).unwrap().arca_estado, "error");
    s.db.execute("UPDATE comprobantes SET cae='75123456789012',cae_vence='2027-01-10',arca_fecha='2026-12-27',cbte_tipo=6,pto_vta=1,cbte_nro=9 WHERE id=?", [v]).unwrap();
    let mut cfg = s.config().unwrap(); cfg.negocio.cuit = "20-12345678-6".into(); cfg.negocio.iva = CondIva::Inscripto; cfg.arca.activo = true; s.guardar_config(&cfg).unwrap();
    let c = s.comprobante(v).unwrap(); assert!(arca::qr(&c, &cfg.negocio.cuit).unwrap().starts_with("https://www.arca.gob.ar/fe/qr/?p=")); assert_eq!(c.titulo(), "Factura B 00001-00000009"); formatos::hoja(&c, &cfg, &[]).unwrap();
    let nc = s.anular(v, "prueba").unwrap().expect("nota de crédito"); assert_eq!(s.comprobante(nc).unwrap().total, 28_149); err(s.anular(v, "x"), "por completo");
}
