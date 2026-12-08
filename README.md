# Estudiar

Chat de estudio **pedagógico** con un modelo de IA, escrito en Rust y con
**persistencia en SQLite cifrada** (SQLCipher, AES-256). Incluye una **interfaz
web local** pensada para cualquier persona, además de la interfaz de terminal.

El objetivo no es "preguntar cosas a una IA", sino **estudiar acompañado**: el
modelo actúa como un maestro que diagnostica lo que sabes, explica con ejemplos,
propone ejercicios y te da retroalimentación. La aplicación está pensada para
crecer con **más modalidades** de estudio, y por eso está construida como
**módulos que se comunican mediante contratos fijos**.

---

## Ideas de diseño

- **Dominio y contratos aislados.** El crate `estudiar-core` define el modelo y
  los *traits* (contratos). No depende de HTTP, SQLite ni criptografía.
- **Responsabilidades separadas por crate.** Cada pieza de infraestructura
  implementa un contrato y se puede sustituir sin tocar el resto.
- **La aplicación solo conoce contratos.** El orquestador (`ChatEngine`) guarda
  referencias a `dyn ChatStore`, `dyn LlmProvider` y a un registro de `dyn
  Modality`; nunca conoce implementaciones concretas.
- **Extensible.** Añadir una modalidad (una forma de enseñar) o un proveedor de
  IA son cambios locales y pequeños.

### Contratos

| Contrato (trait)  | Qué describe                                    | Implementación incluida                          |
| ----------------- | ----------------------------------------------- | ------------------------------------------------ |
| `ChatStore`       | Guardar sesiones y mensajes                     | `SqliteChatStore` (SQLite cifrada con SQLCipher) |
| `LlmProvider`     | Hablar con un modelo de lenguaje                | `OpenAiCompatibleProvider` y `MockProvider`      |
| `Modality`        | **Cómo** enseña el modelo                       | pedagogía, socrática, Feynman, examen            |
| `KeyDerivation`   | Convertir una frase de paso en una clave        | `Argon2KeyDerivation` (Argon2id)                 |
| `SaltStore`       | Obtener la sal de cifrado de forma estable      | `FileSaltStore`                                  |

### Flujo de un mensaje

```text
  usuario escribe
        │
        ▼
   ChatEngine::send ──▶ Modality::build_request
        │               (instrucciones + historial + mensaje actual)
        ▼
   LlmProvider::chat ──▶ ChatResponse
        │
        ▼
   ChatStore::append_message(usuario + asistente) ──▶ pantalla
```

Solo se guarda la conversación cuando el proveedor responde: si algo falla, no
queda una pregunta huérfana en el historial.

### Memoria, biblioteca y herramientas

- **Memoria jerárquica.** El historial reciente se envía literal hasta agotar su
  presupuesto de tokens. Lo antiguo se compacta en un resumen incremental y en
  hechos durables (preferencias, objetivos, errores conceptuales…). La memoria
  no guarda el razonamiento interno del modelo. La herramienta `[H:RECALL]`
  permite recuperar el texto exacto de un turno antiguo sin enviarlo siempre.
- **Biblioteca por sesión.** Cada sesión de estudio (el contenedor de chats)
  tiene su propia biblioteca. Todos los chats de esa sesión comparten los
  documentos; borrar un chat no los elimina ni los desvincula. Los documentos se
  añaden con el **selector de archivos** (se pueden elegir varios a la vez) o
  por su **ruta local** (`.md`, `.markdown` o `.txt`). No se copia el
  contenido: el manifiesto guarda la ruta canónica, metadatos y rangos de bytes
  de los fragmentos. Si el archivo desaparece, se marca como no encontrado y
  deja de ofrecerse al modelo; si se pregunta explícitamente por él, la
  herramienta avisa de que ya no existe.
- **Búsqueda léxica.** Índice BM25 en español, sin acentos y con palabras vacías.
  La búsqueda es local y no usa embeddings ni servicios externos.
- **Catálogo en el prompt.** El modelo recibe los títulos y resúmenes de una
  línea de la biblioteca de su sesión, nunca los documentos completos. Si
  necesita un dato, llama a `[H:RAG]`.
- **Búsqueda en internet.** La herramienta `[H:WEB] consulta` consulta un
  buscador público (RSS de Bing, con DuckDuckGo como alternativa) y devuelve
  hasta cinco resultados con título, URL y resumen. No necesita clave de API y
  no usa los endpoints de pago de DeepSeek. Los resultados se tratan como texto
  no confiable, se limpian de HTML y se citan por URL. Si no hay red o el
  buscador falla, la herramienta lo dice para que el modelo no invente datos.
- **Protocolo de herramientas.** La llamada recomendada es una línea
  `[H:RAG] consulta`. El parser es tolerante con los errores habituales de los
  modelos: acepta una frase breve antes de la llamada, `[H:RAG]: consulta`,
  varias llamadas seguidas, bloques de código con una única llamada, IDs en
  minúsculas o mayúsculas, alias como `[H:BUSCAR]` y salidas con forma JSON de
  OpenAI/MCP (`tool_calls`, `name`+`arguments`, `tools/call`). Si no hay llamada
  válida, el mensaje es la respuesta final; no hace falta envolverla en
  `<final_response>`. Las llamadas repetidas con la misma consulta no se
  ejecutan dos veces y los ejemplos estructurados que solo mencionan
  herramientas inexistentes se tratan como texto, no como llamadas.
- **Encadenamiento.** Tras cada resultado el modelo decide si necesita otra
  herramienta o si ya puede responder. Puede encadenar búsquedas, consultas a
  apuntes y recuperación de historial en el mismo turno. El límite
  `ESTUDIAR_TOOL_ROUNDS` es solo una protección contra bucles (12 por defecto),
  no un máximo de herramientas útiles.
- **Cache de prefijo.** El prompt se ordena de lo más estable a lo más volátil:
  protocolo y especificaciones de herramientas, modalidad, perfil, catálogo de la
  biblioteca, memoria, historial y, al final, la pregunta actual. Los resultados
  de herramientas se añaden al final de la siguiente llamada sin tocar el prefijo.

---

## Estructura del workspace

```text
Estudiar/
├── Cargo.toml                 # workspace
├── Dockerfile                 # entorno de compilación (Rust + SQLCipher)
├── docker/Dockerfile          # imagen final (solo el binario)
├── docker/windows.Dockerfile  # cross-compilación del .exe de Windows
├── scripts/                   # build/test/run, build-windows-docker y start
└── crates/
    ├── core/                  # dominio + contratos (sin infraestructura)
    ├── crypto/                # Argon2id + almacén de sal
    ├── store-sqlite/          # ChatStore sobre SQLite cifrada
    ├── llm/                   # LlmProvider (OpenAI-compatible y simulado)
    ├── modalities/            # Modality (pedagogía, socrática, Feynman, examen)
    ├── context/               # presupuesto de tokens y orden del prompt
    ├── tools/                 # protocolo [H:ID], registro y tools RAG/RECALL/WEB
    ├── rag/                   # biblioteca local por referencia + BM25
    ├── memory/                # resumen incremental y hechos durables
    └── app/                   # composición + ChatEngine + interfaces
        ├── src/ui/            # servidor local y API JSON
        └── ui/                # frontend (HTML, CSS y JS) incrustado al compilar
```

---

## Cifrado

- La base de datos completa se cifra con **SQLCipher** (AES-256).
- La clave **no se guarda**: se deriva de tu frase de paso con **Argon2id**
  (64 MiB, 3 iteraciones) usando una **sal** aleatoria de 16 bytes que se guarda
  junto a la base (`<nombre>.db.salt`). La sal no es secreta; la frase de paso sí.
- El material de la clave se borra de memoria al destruirse (`zeroize`).
- Con una frase de paso incorrecta, la base **no se puede abrir** (SQLCipher
  rechaza la clave).

> Si pierdes la frase de paso, **pierdes el contenido** de la base. No hay forma
> de recuperarlo: es el precio de que esté realmente cifrada.

---

## Compilar y ejecutar con Docker

La imagen oficial de Rust no trae `make`/`pkg-config`/OpenSSL, que SQLCipher
necesita. El `Dockerfile` del proyecto las añade sobre `rust:latest` (Debian 12
bookworm), de modo que **reutiliza la imagen que ya está descargada** y no
duplica GB. No hace falta Rust en el equipo.

```bash
# 1) Construir la imagen de compilación (solo añade make, pkg-config y libssl-dev)
docker build -t estudiar-rust-builder .

# 2) Compilar
docker run --rm \
  -v "$PWD":/app \
  -v estudiar-cargo-registry:/usr/local/cargo/registry \
  -v estudiar-cargo-git:/usr/local/cargo/git \
  -v estudiar-target:/app/target \
  -w /app \
  estudiar-rust-builder cargo build --release --locked
```

En PowerShell (Windows) hay scripts equivalentes:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/build.ps1
```

> El `Dockerfile` usa `rust:latest` (Debian 12 bookworm) para aprovechar la
> imagen local. Si necesitas fijar una versión, pásala con
> `--build-arg RUST_IMAGE=rust:1.99.1-bookworm` y procura que esa etiqueta ya
> exista en `docker images`. La imagen final de `docker/Dockerfile` también
> reutiliza `debian:bookworm-slim`.

### Imagen final portable

Si prefieres una imagen que solo contenga el binario (sin toolchain), el
`docker/Dockerfile` hace una construcción multi-etapa y lo deja sobre
`debian:bookworm-slim`:

```bash
docker build -f docker/Dockerfile -t estudiar .
docker run -d --name estudiar \
  --env-file .env \
  -e ESTUDIAR_NO_BROWSER=1 \
  -p 127.0.0.1:7373:7373 \
  -v estudiar-data:/data \
  estudiar --host 0.0.0.0
```

Después abre `http://127.0.0.1:7373`. La primera vez la propia página pide crear
una contraseña; no hace falta definir `ESTUDIAR_PASSPHRASE`. El `.env` no se
incluye en la imagen (para no filtrar claves); Docker lo lee con `--env-file` o
pasando las variables con `-e`.

La base del builder está fijada a la misma Debian 12 que el runtime para evitar
desajustes de `glibc`. La imagen resultante solo necesita `libssl3` en ejecución
y los datos persisten en el volumen `/data`.

### Ejecutar

```bash
docker run --rm -it \
  -p 127.0.0.1:7373:7373 \
  -v "$PWD":/app \
  -v estudiar-target:/app/target \
  -v estudiar-data:/data \
  -w /app \
  -e ESTUDIAR_DB=/data/estudiar.db \
  -e ESTUDIAR_NO_BROWSER=1 \
  -e ESTUDIAR_PROVIDER=mock \
  estudiar-rust-builder cargo run --release --locked --bin estudiar -- --host 0.0.0.0
```

La aplicación queda disponible en `http://127.0.0.1:7373`. `ESTUDIAR_NO_BROWSER`
evita que intente abrir un navegador dentro del contenedor; `--host 0.0.0.0` es
necesario para que el puerto publicado por Docker llegue al servidor.

### Compilar el `.exe` de Windows desde Docker

No hace falta Rust ni MinGW en el equipo. La cross-compilación parte de la
imagen `estudiar-rust-builder` y le añade `gcc-mingw-w64-x86-64`,
`binutils-mingw-w64-x86-64` y el target `x86_64-pc-windows-gnu`
(`docker/windows.Dockerfile`):

```powershell
# 1) Crea la imagen base si aún no existe
powershell -ExecutionPolicy Bypass -File scripts/build.ps1

# 2) Cross-compila y deja dist\estudiar.exe
powershell -ExecutionPolicy Bypass -File scripts/build-windows-docker.ps1
```

- Los artefactos intermedios viven en el volumen `estudiar-target-windows`.
- Las bibliotecas estáticas de OpenSSL para SQLCipher están en
  `vendor/openssl-mingw`, que se monta en el contenedor; **no las borres**.
- La imagen `estudiar-windows-builder` ocupa ~2,2 GB y comparte capas con
  `estudiar-rust-builder`, así que solo añade el compilador cruzado y el target.

### Ejecutar en Windows

El binario se ejecuta directamente en el equipo. Así el **selector nativo de
archivos** de la biblioteca puede ver tus archivos y solo guarda referencias (no
los copia).

```powershell
# Arranca la interfaz web (abre el navegador)
powershell -ExecutionPolicy Bypass -File scripts/start.ps1
```

`start.ps1` carga el `.env` del proyecto, usa el binario más reciente de
`dist\estudiar.exe` o `target\release\estudiar.exe` y, si el puerto ya está
ocupado, solo abre el navegador. También puedes hacer doble clic en
`start.cmd`. Opciones útiles: `-Port 8080`, `-Cli`, `-NoBrowser`, `-Address`.

### Compilar sin Docker (alternativa)

Si tienes Rust (`x86_64-pc-windows-gnu`) y MinGW-w64 con `libgcc_eh.a`
(`C:\mingw64`) en el host:

```powershell
# Compila y copia el binario a dist\estudiar.exe
powershell -ExecutionPolicy Bypass -File scripts/build-native.ps1
```

Si el gcc válido no está en `C:\mingw64` ni en PATH, pásalo con
`-Mingw C:\ruta\a\mingw64`. `w64devkit` no sirve para enlazar porque no incluye
`libgcc_eh.a`.

Equivalente manual:

```powershell
$env:OPENSSL_LIB_DIR = "$PWD\vendor\openssl-mingw\lib"
$env:OPENSSL_INCLUDE_DIR = "$PWD\vendor\openssl-mingw\include"
cargo build --release --locked --bin estudiar
.\target\release\estudiar.exe --host 127.0.0.1 --port 7373
```

Si el puerto 7373 está ocupado por el contenedor, usa otro (`--port 7374`) o
detén el contenedor.

Con el proveedor `mock` no hace falta conexión ni claves: sirve para probar todo
el flujo. Para usar un modelo real:

```bash
-e ESTUDIAR_PROVIDER=openai \
-e ESTUDIAR_API_KEY=sk-... \
-e ESTUDIAR_MODEL=gpt-4o-mini
```

También funciona con cualquier servicio **compatible con OpenAI** (Groq, Ollama,
LM Studio…) cambiando `ESTUDIAR_BASE_URL`.

---

## Interfaz web

La interfaz web es la opción por defecto y está pensada para usarse sin
conocimientos técnicos. Al arrancar se abre el navegador en
`http://127.0.0.1:7373`; si no puede abrirse, la dirección aparece en la
terminal.

- La primera vez se crea una **contraseña** desde la propia página (mínimo 8
  caracteres). En visitas posteriores se pide para abrir las conversaciones.
- Si defines `ESTUDIAR_PASSPHRASE`, la aplicación se abre sola y no pregunta.
- El frontend viaja dentro del binario: no hay que instalar nada ni descargar
  recursos. Con el proveedor `mock` funciona sin conexión.
- El historial se organiza en **sesiones**: cada sesión agrupa sus propias
  conversaciones. Dentro de una conversación se puede cambiar el método de
  estudio desde el selector discreto de la caja de escritura.
- Incluye Markdown, fórmulas LaTeX, tablas, bloques de código con botón de
  copiar, tamaño de texto ajustable y un tema claro.
- La barra lateral se puede **plegar en PC y en móvil**. En el móvil se abre
  como panel superpuesto con el botón de menú; en PC se oculta por completo para
  dejar más ancho a los mensajes y a las pestañas.
- La **cabecera** también es plegable y empieza **plegada por defecto**: los
  controles aparecen como una pequeña pastilla flotante en la esquina superior
  derecha. Al desplegarla vuelven el título, el menú de la conversación y el
  control de tamaño de texto. Ambas preferencias se recuerdan entre visitas.
- El tamaño del texto se cambia con los botones de la cabecera, con `Ctrl` (o
  `Cmd`) + rueda del ratón y con `Ctrl` + `+`, `-` o `0`. La preferencia se
  recuerda entre visitas.
- La arquitectura de temas está preparada para añadir más adelante un tema
  oscuro sin tocar el resto de la interfaz.
- Si el modelo expone su razonamiento interno (por ejemplo, `reasoning_content`
  en DeepSeek), se guarda con la conversación y aparece **plegado** bajo
  «Razonamiento». Por defecto solo se ve una vista previa; el texto completo se
  carga al abrirlo y no se reenvía al modelo en turnos posteriores.
- **Respuestas que se quedan «pensando».** En los modelos con razonamiento, el
  límite `max_tokens` incluye el razonamiento. Si se agota antes de empezar la
  respuesta visible, el proveedor devuelve `content` vacío con
  `finish_reason = "length"`. La aplicación detecta ese caso y repite una vez
  con más espacio (hasta 32 768 tokens). Si aun así el proveedor vuelca todo en
  el razonamiento, se recupera la respuesta (separando por marcas como
  «Respuesta final:» o promocionando el texto) para que nunca quede oculta
  dentro de «Razonamiento». Esto también se aplica al abrir conversaciones
  antiguas guardadas con el formato anterior.

```bash
estudiar                 # interfaz web y abre el navegador
estudiar --no-browser    # no abre el navegador; muestra la dirección
estudiar --port 8080     # otro puerto (0 = uno libre)
estudiar --host 0.0.0.0  # accesible desde la red local (ver aviso)
estudiar --cli           # interfaz de terminal
```

> Por defecto solo escucha en `127.0.0.1`. Si usas `--host 0.0.0.0`, cualquier
> persona que llegue a ese puerto puede usar la aplicación mientras esté
> desbloqueada. En Docker, publica el puerto solo en loopback:
> `-p 127.0.0.1:7373:7373`.

### Sesiones, chats de dudas y configuración

- **Sesiones.** Cada sesión agrupa un conjunto de conversaciones y conserva su
  propia configuración local. La barra lateral permite crearlas, renombrarlas y
  eliminarlas.
- **Método de estudio en caliente.** El selector pequeño sobre la caja de
  escritura cambia la modalidad de esa conversación sin perder el historial.
- **Citar y preguntar.** Al seleccionar un fragmento de una respuesta aparece
  una barra flotante para copiarlo o **crear un chat de dudas**. Ese chat
  conserva el historial hasta el mensaje citado, se abre como una pestaña junto
  a la conversación principal y **no modifica** el chat original. Las pestañas
  alternan la vista; no se divide la pantalla.
- **Copiado fiel al código.** Las fórmulas se copian como LaTeX (`$...$` /
  `$$...$$`), las tablas como tablas Markdown y el código como bloque con su
  lenguaje. La cita de un fragmento reconstruye ese Markdown aunque el texto se
  haya seleccionado en medio de una fórmula o una tabla.
- **Configuración global y local.** La configuración local de una sesión
  sobrescribe campo a campo a la global. Cada campo local tiene además
  «Forzar sobre la global» para imponerlo incluso cuando está vacío.
- **Perfil y métodos propios.** Desde Configuración se puede cargar un Markdown
  de perfil del estudiante y subir métodos de estudio nuevos (`.md`). Los
  métodos cargados aparecen en el selector de la conversación junto a los de
  serie. La **biblioteca de la sesión** se llena con el selector nativo de
  archivos (varios a la vez) o, si no hay entorno gráfico, escribiendo la ruta.

### Búsqueda web y endpoints de pago

La aplicación habla con el modelo únicamente a través de `POST /chat/completions`.
No llama a los endpoints de búsqueda ni descarga de DeepSeek
(`/v1/tools/search` y `/v1/tools/fetch`), que se facturan por petición, y tampoco
envía `tools`, `tool_choice` ni `web_search_options`. La búsqueda en internet la
hace una herramienta local (`[H:WEB]`) contra un buscador público, así que no
añade coste por petición al proveedor del modelo. Si el proveedor devolviera una
llamada a herramienta nativa, la respuesta se rechaza en lugar de ejecutarla.

### Fichero `.env`

La aplicación carga automáticamente el `.env` más cercano al directorio de
trabajo (o a sus carpetas padre). Las variables ya definidas en el entorno real
tienen prioridad, así que se pueden sobrescribir al vuelo. Hay un
`.env.example` con todas las opciones.

Los valores pueden ir entre comillas simples o dobles; la aplicación las quita.
Así el mismo `.env` funciona tanto al ejecutar el binario como con
`docker run --env-file .env` (Docker no elimina las comillas por sí solo).

---

## Configuración

| Variable              | Para qué                                                       |
| --------------------- | -------------------------------------------------------------- |
| `ESTUDIAR_PASSPHRASE` | Frase de paso de la base (si no, se pide en la interfaz o TTY) |
| `ESTUDIAR_DB`         | Ruta de la base cifrada                                        |
| `ESTUDIAR_PROVIDER`   | `mock` u `openai`                                              |
| `ESTUDIAR_API_KEY`    | Clave de API (o `OPENAI_API_KEY`)                              |
| `ESTUDIAR_BASE_URL`   | URL base compatible con OpenAI                                 |
| `ESTUDIAR_MODEL`      | Modelo                                                         |
| `ESTUDIAR_MODALITY`   | Modalidad por defecto                                          |
| `ESTUDIAR_LIBRARY`    | Directorio raíz de las bibliotecas por sesión (junto a la base) |
| `ESTUDIAR_CONTEXT_TOKENS` | Presupuesto de tokens del prompt (por defecto 16000)      |
| `ESTUDIAR_OUTPUT_TOKENS`  | Tokens reservados para la respuesta (por defecto 8192)    |
| `ESTUDIAR_TOOL_ROUNDS`    | Rondas máximas de herramientas por turno (por defecto 12; el modelo encadena hasta responder) |
| `ESTUDIAR_HOST`       | Dirección local de la interfaz web (por defecto `127.0.0.1`)   |
| `ESTUDIAR_PORT`       | Puerto de la interfaz web (por defecto `7373`; `0` = libre)    |
| `ESTUDIAR_NO_BROWSER` | Si se define, no abre el navegador automáticamente             |

Argumentos equivalentes: `--db`, `--provider`, `--base-url`, `--model`,
`--modality`, `--host`, `--port`, `--ui`, `--cli`, `--no-browser`. Ejecuta con
`--help`.

---

## Uso de la interfaz de terminal (`--cli`)

La interfaz web es la opción por defecto. Para usar la de terminal, arranca con
`--cli`:

```bash
estudiar --cli
```

Al arrancar verás el menú principal (lista de sesiones). Escribe el número de una
sesión para abrirla, `n` para crear una nueva, `m` para ver las modalidades o `s`
para salir.

Dentro de una sesión:

| Orden              | Efecto                                  |
| ------------------ | --------------------------------------- |
| (texto)            | Se lo envía al modelo                   |
| `/ayuda`           | Ayuda, incluidas las órdenes de la modalidad |
| `/info`            | Datos de la sesión                      |
| `/renombrar <t>`   | Cambia el título                        |
| `/salir`           | Vuelve al menú principal                |

Cada modalidad añade sus propias órdenes (por ejemplo, `/ejercicio`, `/resumen`,
`/plan` en la modalidad de maestro; `/pista` en la socrática; `/lagunas` en
Feynman; `/examen` en la de evaluación).

### Modalidades incluidas

- **Maestro (pedagogía)** — enseña paso a paso y da retroalimentación.
- **Diálogo socrático** — no explica: pregunta para que descubras.
- **Técnica Feynman** — tú explicas y el modelo detecta lagunas.
- **Examen y evaluación** — te evalúa y corrige con nota.

---

## Añadir una modalidad nueva

1. Crea `crates/modalities/src/mi_modalidad.rs` e implementa `Modality`:
   `id`, `title`, `description`, `system_prompt` y, si quieres, `temperature`,
   `commands`, `expand_command`, `greeting` y `build_request`.
2. Regístrala en `crates/modalities/src/lib.rs` (`mod`, `pub use` y
   `default_registry`).

Nada más: el motor, las interfaces y la persistencia no cambian. El `id` de la
modalidad se guarda con cada sesión, así que las sesiones antiguas siguen
funcionando.

También se pueden añadir métodos **sin recompilar**: en Configuración, sube un
Markdown con las instrucciones. El primer encabezado `# Título` se usa como
nombre y el primer párrafo como descripción. El método queda guardado en la base
cifrada y se puede alternar desde el selector de cualquier conversación.

## Añadir una herramienta nueva

1. Implementa `estudiar_core::Tool` en `crates/tools/src/builtin/`: `id`,
   `description` (una línea para el catálogo), `spec` (propósito, cuándo usarla,
   cuándo no, entrada, formato de llamada, ejemplos y salida), `always_hot`,
   `aliases` y `execute` asíncrona. La `spec` sigue el mismo esquema que las
   herramientas de función de OpenAI y MCP; `execute` puede hacer E/S de red sin
   bloquear el motor.
2. Regístrala en `ToolRegistry::new` dentro de `crates/app/src/bootstrap.rs`.
3. Si es una herramienta principal, marca `always_hot`; si no, el registro
   incluirá su especificación completa solo cuando se use.
4. Añade pruebas del parser y de la ejecución. El motor no cambia.

## Añadir un proveedor de IA nuevo

Implementa `LlmProvider` en `crates/llm` (o en un crate aparte) y selecciónalo en
la composición (`crates/app/src/config.rs`). El resto de la aplicación no cambia.

---

## Pruebas

```bash
docker run --rm \
  -v "$PWD":/app \
  -v estudiar-cargo-registry:/usr/local/cargo/registry \
  -v estudiar-cargo-git:/usr/local/cargo/git \
  -v estudiar-target:/app/target \
  -w /app \
  estudiar-rust-builder cargo test --workspace --release --locked
```

En PowerShell:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/test.ps1
```

Las pruebas se ejecutan en `--release` para reutilizar los artefactos de la
compilación y no crear un `target` de debug aparte. Cubren la derivación de
clave, el almacén de sal, el ciclo completo de persistencia cifrada, la
construcción de peticiones, el protocolo de herramientas, la búsqueda web y el
flujo de extremo a extremo con el proveedor simulado.

La prueba `busca_en_internet_real` está marcada como `#[ignore]` para no depender
de la red en cada ejecución. Se puede lanzar a propósito con
`cargo test -p estudiar-tools busca_en_internet_real -- --ignored`.

---

## Limitaciones y siguientes pasos

- La interfaz web está pensada para un solo usuario en su equipo. No incluye
  cuentas ni autenticación más allá de la contraseña que abre la base.
- Por ahora solo hay tema claro; añadir otro tema es definir sus variables en
  `crates/app/ui/assets/styles/tokens.css` y registrarlo en
  `crates/app/ui/assets/js/features/theme.js`.
- El prompt se limita por **tokens** (`ESTUDIAR_CONTEXT_TOKENS`), no por número de
  mensajes. Lo que no cabe se resume; la memoria efectiva puede ser mucho mayor
  que el prompt de un turno.
- La biblioteca guarda un manifiesto de metadatos y términos en el sistema de
  ficheros. Es local y no se cifra con SQLCipher; el contenido completo de los
  documentos nunca se copia. Si necesitas cifrar también el índice, es el
  siguiente paso natural.
- Por ahora solo se indexan Markdown y TXT. PDF y DOCX quedan para una fase
  posterior.
- La búsqueda es léxica (BM25). No hay embeddings; se puede añadir después sin
  cambiar el contrato `KnowledgeBase`.
- La búsqueda web usa un buscador público (RSS de Bing y, como alternativa,
  DuckDuckGo). Devuelve títulos, enlaces y resúmenes, no el texto completo de las
  páginas. Puede fallar por falta de red, cambios del buscador o bloqueos
  temporales; en ese caso la herramienta lo comunica y el modelo no debe inventar
  el resultado.
- El protocolo de herramientas es textual (`[H:ID]`) para controlar el prefijo
  cacheado. No se envían `tools` nativos al proveedor, pero el parser acepta las
  formas JSON equivalentes de OpenAI y MCP por si el modelo las produce. Se puede
  añadir un adaptador nativo más adelante sin cambiar el bucle del agente.
- `bundled-sqlcipher` enlaza OpenSSL dinámicamente; el binario necesita `libssl`.
