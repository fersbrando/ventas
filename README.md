# Ventas

Punto de venta, inventario y caja para ferreterías, kioscos, rotiserías, farmacias y tiendas de ropa. Escrito en Rust, con la misma interfaz en Linux, Windows y Android.

**En desarrollo: todavía no está listo para usarse en un negocio.**

## Estado

| Parte | Estado |
|---|---|
| Núcleo: base cifrada (SQLCipher), productos, ventas, devoluciones, caja, cuentas corrientes, usuarios | Hecho, con pruebas automáticas |
| Importar CSV, TXT, Excel y ODS; exportar CSV, Excel y PDF; copias de seguridad cifradas | Hecho, con pruebas automáticas |
| Tickets ESC/POS (55/58, 80 mm o a medida), hojas A2 a A6, cola de impresión | Hecho; falta probar con impresoras reales |
| Factura electrónica de ARCA y QR de Mercado Pago | Escrito; falta probar con credenciales |
| Interfaz de escritorio | Primera versión |
| Windows | Falta terminar la compilación y probarlo |
| Android | Falta la parte propia del teléfono (cámara, archivos, Bluetooth) y el APK |
| Manual en PDF y página web | Pendiente |

## Compilar

```sh
cargo run -p ventas            # programa
cargo test -p ventas-nucleo    # pruebas del núcleo
herramientas/windows.sh        # versión para Windows desde Linux (necesita MinGW)
```

Los datos quedan en `~/.local/share/ventas` (Linux) o `%LOCALAPPDATA%\ventas` (Windows). Con la variable `VENTAS_DATOS` se usa otra carpeta.

## Organización

- `crates/nucleo`: toda la lógica, sin interfaz.
- `crates/app`: la interfaz, con egui.

Íconos: [Phosphor](https://phosphoricons.com), licencia MIT.
