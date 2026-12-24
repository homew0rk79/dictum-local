# Dictum Local

**Español** · [English](README.en.md)

Dictado 100 % local para Windows. La interfaz Prisma está disponible en español e inglés. El reconocimiento de voz y las correcciones de vocabulario funcionan en tu equipo, sin cuenta, claves API, telemetría ni sincronización. Después de instalar los modelos puedes dictar sin internet. Dictum Local usa la red para las descargas opcionales del catálogo. Comprueba Ollama y solicita el pulido opcional en `127.0.0.1:11434`. Consulta la [política de privacidad](PRIVACY.md).

## Instalar y dictar

1. En [Releases](https://github.com/homew0rk79/dictum-local/releases), descarga el instalador `Dictum-Local-…-windows-x64-setup.exe` para Windows 10 u 11 de 64 bits con WebView2. Compara su SHA-256 con `SHA256SUMS.txt`. Si la publicación indica que el instalador está sin firmar, Windows puede mostrar un aviso de editor desconocido.
2. Abre **Dictum Local** desde Inicio. En el asistente, elige el idioma y el micrófono, descarga o selecciona un modelo de voz como **Whisper Base** y completa el dictado de prueba. Puedes omitir Ollama.
3. Coloca el cursor en un campo y pulsa **Ctrl + Mayús + Espacio** para empezar y de nuevo para terminar. **Esc** cancela una grabación. En **Ajustes** puedes cambiar el atajo y el idioma de la interfaz.

Esta guía describe la rama `main` con Prisma. Consulta las notas del instalador para saber qué funciones incluye. Para usar esta versión antes de que se publique, compílala siguiendo los pasos de abajo.

## Modelos de voz

En **Modelos**, elige **Descargar** y luego **Usar modelo** al terminar. Si ya tienes los archivos en una unidad local, abre **Importar modelo**, selecciona el modelo correspondiente, pega la ruta y pulsa **Verificar e importar**. Puedes usar el archivo original del catálogo o la carpeta local que contiene directamente los archivos del modelo. Consulta la [guía de modelos locales](docs/local-models.md).

## Vocabulario y modo Live

- En **Vocabulario → Añadir término**, escribe la forma que quieres insertar, como `pull request`, y en **Suena como** pon una variante que transcribe el modelo, como `pul ricuest`. Escribe una variante por línea y usa **Probar** para comprobar el resultado. También puedes seleccionar texto crudo del último dictado en **Inicio** y usar **Añadir término**.
- Las entradas activas con reemplazos fijos corrigen el texto final antes del pulido opcional. Las coincidencias respetan los límites de palabra, ignoran mayúsculas y acentos y conservan la distinción entre **ñ** y **n**.
- Activa **Decidir por contexto** para variantes que también tienen un uso común. Por ejemplo, añade `Claude` con la variante `cloud` y el significado «asistente de inteligencia artificial». Ollama evalúa la oración durante el pulido. Si el pulido está desactivado, no está disponible o la respuesta se rechaza, se conserva la variante transcrita. Puedes mantener otra entrada fija para `cloud code` → `Claude Code`. **Probar** aplica los reemplazos fijos y señala las variantes que necesitan contexto.
- Para transcribir mientras hablas, instala **Nemotron 3.5 Live** en **Modelos** y activa **Modo Live** en **Ajustes**. Con el pulido desactivado, Live escribe el borrador en el campo y aplica el vocabulario al terminar. Con el pulido activado, la configuración predeterminada inserta el resultado al terminar.

## Pulido opcional con Ollama

1. Instala [Ollama para Windows](https://docs.ollama.com/windows). Crea la variable de usuario `OLLAMA_NO_CLOUD` con valor `1` en Windows, cierra Ollama desde la bandeja y ábrelo de nuevo. Consulta el [modo solo local de Ollama](https://docs.ollama.com/faq#how-do-i-disable-ollamas-cloud-features).
2. En **Modelos → Ollama**, copia el comando del modelo configurado y ejecútalo en PowerShell. Este comando descarga el modelo predeterminado.

   ```powershell
   ollama pull qwen3:4b-instruct-2507-q4_K_M
   ```

3. Pulsa **Volver a comprobar**. Cuando el panel confirme el modelo local, activa **Pulido local con Ollama** en **Ajustes** y guarda. Si el pulido falla, Dictum conserva la transcripción corregida por el vocabulario.

## Actualizar una instalación anterior

La migración conserva el asistente completado y los términos existentes. Adapta las selecciones de modelos al catálogo local e ignora los ajustes de proveedores retirados. Si **Modelos** avisa que el modelo seleccionado no está instalado, descárgalo, impórtalo o elige otro que ya tengas.

## Compilar en Windows

Instala Node.js 22, Rust estable para MSVC, las herramientas de C++ de Visual Studio, WebView2, LLVM con `libclang` y CMake. Consulta los [requisitos de Tauri 2](https://v2.tauri.app/start/prerequisites/#windows) y la [configuración de compilación nativa de CI](.github/actions/setup-native/action.yml).

Configura `LIBCLANG_PATH` con la carpeta que contiene `libclang.dll`. Desde la raíz del repositorio, instala las dependencias y genera el instalador NSIS.

```powershell
npm ci
npm run desktop:build -- --bundles nsis -- --locked
```

El instalador queda en `src-tauri/target/release/bundle/nsis/` con la configuración de Cargo predeterminada. Para abrir la app durante el desarrollo usa `npm run desktop:dev`.

## Licencia

Dictum Local es una derivación independiente de [Vkandil/dictum](https://github.com/Vkandil/dictum), con su historial y [licencia MIT](LICENSE). El copyright original corresponde a los contribuidores de Dictum. Las bibliotecas y modelos conservan sus propias licencias. Consulta los [avisos de las bibliotecas nativas](docs/licenses/README.md).
