# Fotos por Fecha

Organiza fotos en macOS por **año y mes de captura**. Arrastra una carpeta local o de un disco externo, revisa los destinos y confirma los movimientos. La app procesa los archivos en tu Mac sin enviar fotos ni metadatos a ningún servidor.

![Pantalla inicial de Fotos por Fecha con el selector de carpeta](docs/inicio.png)

## Compilar y abrir

Necesitas macOS 14 o posterior, las herramientas de línea de comandos de Xcode con Swift 5.9 o posterior y [Rust con Cargo](https://www.rust-lang.org/tools/install) 1.85 o posterior. Si te faltan las herramientas de Apple, instálalas con `xcode-select --install`.

Desde la raíz del repositorio, ejecuta

```sh
./build.sh
open "dist/Fotos por Fecha.app"
```

El script compila para la arquitectura del Mac, genera el icono y verifica la firma local. Puedes copiar la aplicación a **Aplicaciones**. El repositorio incluye el código fuente y las pruebas. La carpeta `dist/` se genera al compilar y queda fuera de Git.

## Cómo organizar una carpeta

Por ejemplo, si eliges `Viajes` y la foto se tomó el 4 de marzo de 2024, el cambio será

```text
Viajes/Playa/IMG_0012.HEIC  →  Viajes/2024/03/IMG_0012.HEIC
```

1. Pulsa **Elegir carpeta…** o arrastra una carpeta a la ventana. El análisis incluye las subcarpetas y no mueve archivos.
2. Revisa los destinos. Haz doble clic en una fila para localizar el archivo en Finder.
3. En **Sin fecha**, selecciona una o varias filas y pulsa **Asignar año y mes…** si conoces la fecha. Las fotos que queden sin fecha se conservan en su ubicación actual.
4. Pulsa **Mover** y confirma. Se procesan **todas** las filas de **Por mover**, incluso si hay un filtro de búsqueda. **Detener** interrumpe el proceso entre archivos y conserva los movimientos completados.

> [!IMPORTANT]
> Haz una copia de seguridad antes de reorganizar tu colección. La app mueve originales y no tiene una función de deshacer. Deja el disco conectado y evita editar los archivos mientras se procesan.

## Fechas y protección de archivos

- Se usa el día local que consta en EXIF `DateTimeOriginal`, seguido de IPTC `DateCreated` si falta o es inválido. No se convierte la hora a UTC. Se ignoran las fechas de copia, modificación y digitalización, que pueden ser distintas a la captura. La precisión depende de los metadatos de la cámara.
- Los archivos sin fecha asignados manualmente conservan su contenido. En un análisis posterior seguirán apareciendo en **Sin fecha**, incluso si ya están en el mes correcto.
- Se revisan JPEG, HEIC/HEIF, PNG, TIFF, WebP, AVIF, DNG y otros formatos RAW, entre otros. La lectura depende de ImageIO y de la versión de macOS. Una imagen ilegible se informa como error.
- Se omiten los nombres que empiezan por punto, los enlaces simbólicos, otros volúmenes anidados y paquetes como las fototecas de Apple. Los vídeos de Live Photos, archivos auxiliares como XMP o AAE y carpetas vacías se dejan en su lugar.
- Los nombres repetidos reciben un sufijo como `foto (2).jpg`. Si otra aplicación ocupa el destino tras el análisis, el original se conserva y se muestra un error. No se eliminan duplicados.
- El motor usa renombrado exclusivo cuando el volumen lo admite. En exFAT crea una copia exclusiva, sincroniza y compara los bytes antes de retirar el original. Este método necesita espacio libre adicional para una foto. Una desconexión o interrupción imprevista puede dejar una copia incompleta o dos archivos. Revisa ambas ubicaciones antes de repetir.

## Desarrollo y pruebas

El [motor en Rust](src/lib.rs) analiza las carpetas, planifica los destinos y mueve las fotos. [ImageIO](src/metadata.rs) lee los metadatos y la [interfaz en SwiftUI](macos/App.swift) usa la biblioteca estática de Rust mediante [Bridge.h](macos/Bridge.h). El proyecto no requiere dependencias externas de Cargo.

```sh
cargo fmt --all --check
cargo test --locked --offline
./test-ui.sh
```

Ejecuta la última orden en una sesión gráfica de macOS. El script compila la app, comprueba la firma y prueba el recorrido desde el análisis hasta una segunda revisión de las fotos ya organizadas. Compara los archivos movidos con los originales byte por byte.

Las pruebas usan imágenes sintéticas de [tests/fixtures](tests/fixtures) en directorios temporales. El [flujo de GitHub Actions](.github/workflows/macos.yml) ejecuta las mismas comprobaciones en macOS para los cambios en `main` y las solicitudes de incorporación.
