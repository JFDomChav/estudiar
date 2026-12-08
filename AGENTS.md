# AGENTS.md — pautas para trabajar en Estudiar

## Contexto rápido

- Workspace Rust con 10 crates (`crates/`), interfaz web incrustada en el binario
  y persistencia SQLCipher.
- El `.exe` de Windows se compila **dentro de Docker** con
  `scripts/build-windows-docker.ps1` (cross-compilación a
  `x86_64-pc-windows-gnu`) y se arranca con `scripts/start.ps1` (o
  `start.cmd`). El host no necesita Rust ni MinGW instalados.
- Las pruebas y la compilación para Linux se siguen haciendo en Docker.
- El usuario ejecuta el binario compilado en Windows para probar la aplicación
  completa y la UI. No mates ese proceso ni lo reemplaces mientras esté abierto.

## Compilar y probar

### Windows (el `.exe` que usa el usuario)

La vía normal es cross-compilar en Docker; el host no necesita toolchain:

```powershell
# Compilar en Docker y copiar a dist\estudiar.exe
powershell -ExecutionPolicy Bypass -File scripts/build-windows-docker.ps1

# Arrancar (usa dist\estudiar.exe y respeta .env)
powershell -ExecutionPolicy Bypass -File scripts/start.ps1
```

- Requiere la imagen base `estudiar-rust-builder` (la crea `scripts/build.ps1`)
  y construye `estudiar-windows-builder` con `gcc-mingw-w64-x86-64`,
  `binutils-mingw-w64-x86-64` y el target `x86_64-pc-windows-gnu`.
- Los artefactos intermedios van al volumen `estudiar-target-windows` y el
  `.exe` final se copia a `dist\estudiar.exe`.
- SQLCipher exige OpenSSL en Windows. `vendor\openssl-mingw` (bibliotecas
  estáticas ya incluidas en el proyecto) se monta en el contenedor y **debe
  conservarse**. No instales OpenSSL en el sistema.
- `scripts/build-native.ps1` sigue existiendo como alternativa si algún día hay
  Rust + MinGW en el host. Usa `C:\mingw64` (con `libgcc_eh.a`; `w64devkit` no
  sirve para enlazar) y se puede forzar con `-Mingw <carpeta>`.
- `start.cmd` en la raíz es el equivalente de doble clic; si el puerto ya está
  ocupado, solo abre el navegador.

### Docker (pruebas y Linux)

Imagen constructora ya preparada (reutiliza `rust:latest`, que ya está
descargada, y añade solo `make`, `pkg-config` y `libssl-dev`):

```powershell
# Compilar (release)
powershell -ExecutionPolicy Bypass -File scripts/build.ps1

# Probar todo el workspace
powershell -ExecutionPolicy Bypass -File scripts/test.ps1
```

Equivalentes directos, si hace falta ejecutar otro comando de Cargo:

```powershell
docker run --rm `
  -v "${PWD}:/app" `
  -v estudiar-cargo-registry:/usr/local/cargo/registry `
  -v estudiar-cargo-git:/usr/local/cargo/git `
  -v estudiar-target:/app/target `
  -w /app `
  estudiar-rust-builder cargo <comando>
```

Reglas:

1. **No ejecutes `cargo` a mano en el host.** Para el `.exe` usa
   `scripts/build-windows-docker.ps1`; para pruebas y Linux, los scripts de
   Docker.
2. Usa siempre `--locked` para no modificar `Cargo.lock` sin querer.
3. Usa las cachés en volúmenes (`estudiar-cargo-registry`, `estudiar-cargo-git`,
   `estudiar-target`, `estudiar-target-windows`). No montes `target/` del host:
   mezcla artefactos Linux y Windows y duplica GB.
4. Las pruebas se ejecutan en `--release` para compartir los artefactos con la
   compilación y no crear un segundo `target` de debug.
5. Para levantar la interfaz web en Docker: `powershell -ExecutionPolicy Bypass -File scripts/run.ps1` (queda
   en `http://127.0.0.1:7373`, datos en el volumen `estudiar-data`). Si el puerto
   está ocupado por el binario nativo del usuario, usa otro `ESTUDIAR_PORT`; no
   cierres su proceso.
6. No metas `target/`, `.env` ni secretos en imágenes ni en el contexto de
   compilación (`.dockerignore` ya los excluye). Pasa secretos con `-e` o
   `--env-file`.

## Minimizar espacio en disco

La máquina tiene muchas imágenes y cachés de otros proyectos. El objetivo es
que este proyecto ocupe lo mínimo y **no tocar recursos ajenos**.

- **Reutiliza imágenes locales** antes de descargar: `docker images`. La base es
  `rust:latest` (Debian 12 bookworm) y el runtime, si se necesita, es
  `debian:bookworm-slim`. No descargues otra imagen de Rust salvo que sea
  imprescindible; si hay que fijar versión, pásala como build-arg y documenta el
  motivo.
- Instala paquetes del sistema con `--no-install-recommends` y borra
  `/var/lib/apt/lists/*` en la misma capa.
- Para la imagen final, usa multi-stage y deja **solo el binario** más las
  librerías de ejecución (`libssl3`, `ca-certificates`). El perfil `release` ya
  aplica `strip = true`.
- Usa `docker run --rm` para contenedores de un solo uso.
- Prefiere volúmenes con nombre para cachés antes que copiar `target/` o meterlo
  en capas de imagen.
- **No ejecutes `docker system prune -a`, `docker volume prune` ni borres
  imágenes/volúmenes de otros proyectos.** Limpia solo lo de Estudiar:
  - `docker volume rm estudiar-target` para forzar una reconstrucción limpia.
  - `docker volume rm estudiar-target-windows` para forzar una cross-compilación
    limpia del `.exe`.
  - `docker image rm estudiar-rust-builder` para retirar la imagen constructora
    y `docker image rm estudiar-windows-builder` para la de cross-compilación.
  - `docker builder prune` solo si se sabe que la caché es de este proyecto;
    revisa antes `docker system df`.
- **`vendor/openssl-mingw` no se borra**: es la única dependencia que necesita
  la cross-compilación en Docker para enlazar SQLCipher.
- Comprueba el consumo con `docker system df` y, si una operación va a añadir
  cientos de MB, busca primero la alternativa que reutilice lo existente.
- No generes binarios ni artefactos duplicados en el host si el usuario no los
  ha pedido; el binario que él usa está en `dist/estudiar.exe`.

## Notas del proyecto

- `dist/estudiar.exe` es el binario de Windows que el usuario ejecuta para sus
  pruebas. `scripts/build-windows-docker.ps1` lo regenera desde Docker. No lo
  borres ni lo reemplaces sin pedirlo.
- El frontend se incrusta al compilar (`crates/app/ui/` → `include_dir`), así que
  un cambio de HTML/CSS/JS requiere recompilar (cross-compilación en Docker).
- La base de datos y la biblioteca se guardan fuera del código (`ESTUDIAR_DB`,
  `ESTUDIAR_LIBRARY`); no las incluyas en imágenes.
