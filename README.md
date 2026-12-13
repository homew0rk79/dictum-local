# Dictum Local

**Español** · [English](README.en.md)

Dictado por voz para Windows. Escribe mientras hablas y pule el texto al terminar, con modelos que se ejecutan en tu equipo. Está pensado para quien dicta en español o inglés y mezcla términos como *pull request*, *merge* o *deploy* sin cambiar de idioma.

[Descargar el instalador para Windows](https://github.com/homew0rk79/dictum-local/releases/latest)

*Local voice dictation for Windows with live typing and on-device polishing for Spanish and English.*

## Primer dictado

1. En **Releases**, descarga y ejecuta `Dictum-Local-…-windows-x64-setup.exe`. Requiere Windows 10 u 11 de 64 bits y WebView2. El instalador se distribuye sin firma Authenticode, así que Windows puede mostrar un aviso de editor desconocido. La publicación incluye el SHA-256.
2. Abre **Dictum Local** desde Inicio. Selecciona **On this computer**, descarga **Whisper Base** y completa la prueba de micrófono. Los modelos se descargan antes del primer uso y la transcripción local funciona sin internet después.
3. Coloca el cursor en un campo. Presiona **Ctrl + Mayús + Espacio** para empezar y de nuevo para terminar. **Esc** cancela. Puedes cambiar el atajo en **Settings** y activar **Launch on startup** para tenerlo en la bandeja al iniciar Windows.

## Escribir en vivo y pulir al terminar

1. En **Settings → Transcription**, selecciona **Live**, elige **On this computer** en **Live service** y descarga **Nemotron 3.5 Live**. Usa la opción de atajo **Press to start / stop**.
2. Instala [Ollama para Windows](https://docs.ollama.com/windows), activa su [modo solo local](https://docs.ollama.com/faq#how-do-i-disable-ollamas-cloud-features) y reinícialo. Descarga el modelo de pulido en PowerShell:

   ```powershell
   ollama pull qwen3:4b-instruct-2507-q4_K_M
   ```

3. Activa **Clean up dictation locally**, **Paste polished text when I stop** y **Type the draft as I speak**. Guarda los ajustes con **Save changes**. Prueba «Eh, revisa el pull request antes de hacer merge a main».

El indicador junto al campo muestra la grabación y sigue visible mientras se corrige el texto. Si el editor impide verificar el borrador para reemplazarlo, puedes copiar el resultado en Dictum Local. Si el pulido falla, la transcripción se conserva. El pulido admite hasta 6000 bytes UTF-8 por dictado. Los textos más largos se conservan como transcripción.

El dictado, el pulido local y los modelos indicados se pueden usar gratis. El instalador incluye la app y sus bibliotecas nativas. Descarga aparte los modelos de voz y el de Ollama. La app también conserva los proveedores remotos opcionales de Dictum. Consulta la [política de privacidad](PRIVACY.md) antes de habilitarlos.

## Desarrollo

En Windows x64, instala Node.js 22, Rust estable, las herramientas de compilación de C++ de Visual Studio, LLVM y CMake. Consulta los [requisitos de Tauri](https://v2.tauri.app/start/prerequisites/#windows) y la [documentación de modelos locales](docs/local-models.md).

```powershell
npm ci
npm test
npm run desktop:dev
```

El flujo **Windows Release** de GitHub Actions genera un instalador NSIS y su archivo de sumas SHA-256. Las actualizaciones se descargan desde [Releases](https://github.com/homew0rk79/dictum-local/releases).

## Licencia

Dictum Local es una derivación independiente de [Vkandil/dictum](https://github.com/Vkandil/dictum), con su historial y [licencia MIT](LICENSE). El copyright original corresponde a los contribuidores de Dictum. Las bibliotecas y modelos conservan sus propias licencias. Consulta los [avisos de las bibliotecas nativas](docs/licenses/README.md).
