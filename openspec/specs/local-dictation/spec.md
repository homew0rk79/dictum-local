# Local Dictation Specification

## Purpose

Pipeline de dictado exclusivamente local: STT nativo (sherpa/whisper), Live con Nemotron, pulido opcional con Ollama en loopback y `last_dictation` en memoria.

## Requirements

### Requirement: Solo proveedor local

El sistema MUST transcribir únicamente con motores locales y MUST NOT realizar tráfico de red salvo descargas de modelos y Ollama en `127.0.0.1`. MUST NOT existir STT en la nube, claves API, keychain, sync, historial, snippets, modo comando, tono por app, fallback, zero-retention ni coste.

#### Scenario: Sin tráfico externo
- GIVEN la app configurada y un modelo instalado
- WHEN el usuario dicta
- THEN no se abre ninguna conexión salvo a `127.0.0.1:11434` si el pulido está activo

#### Scenario: Funciones eliminadas
- GIVEN la build final
- WHEN se listan los comandos Tauri y los ajustes
- THEN no existen comandos ni campos de proveedores, claves, sync, historial, snippets ni modo comando

### Requirement: Modos de hotkey y modo de inserción

El sistema MUST ofrecer los modos de hotkey mantener (hold) y alternar (toggle), y un modo de inserción configurable. Live MUST forzar toggle (normalización existente). La prosodia y la ganancia de susurro MUST conservarse.

#### Scenario: Hold con Live
- GIVEN hotkey en hold y Live activado
- WHEN se cargan los ajustes
- THEN el modo efectivo es toggle

#### Scenario: Hold sin Live
- GIVEN hold y Live desactivado
- WHEN el usuario mantiene y suelta la tecla
- THEN se graba al pulsar y se procesa e inserta al soltar

### Requirement: Pulido con Ollama

Con el pulido activo el texto (ya corregido por vocabulario) MUST enviarse a Ollama local. Si Ollama no responde o el validador rechaza la salida, el sistema MUST insertar el texto sin pulir y MUST NOT perder la dictación.

#### Scenario: Ollama caído
- GIVEN pulido activo y Ollama sin servicio
- WHEN termina una dictación
- THEN se inserta el texto corregido sin pulir y `last_dictation.polished`=false

#### Scenario: Pulido correcto
- GIVEN pulido activo y Ollama con el modelo
- WHEN la salida pasa el validador
- THEN se inserta el pulido y `polished`=true

### Requirement: Última dictación en memoria

El sistema MUST mantener `last_dictation {raw, final, polished, at}` solo en memoria, MUST emitir un evento al actualizarse y MUST NOT persistirla en disco.

#### Scenario: Actualización
- GIVEN no hay dictación previa
- WHEN se completa una dictación
- THEN `get_last_dictation` devuelve raw/final/polished/at y se emite el evento

#### Scenario: Reinicio
- GIVEN una dictación previa
- WHEN se reinicia la app
- THEN `get_last_dictation` devuelve vacío

### Requirement: CLI local

`dictum-cli` MUST ofrecer solo: `models list|download|import` y transcribir un WAV con un modelo local.

#### Scenario: Transcribir WAV
- GIVEN un WAV y un modelo instalado
- WHEN se ejecuta `dictum-cli transcribe archivo.wav`
- THEN imprime el texto sin acceso a red

#### Scenario: Comando retirado
- GIVEN la CLI nueva
- WHEN se invoca un subcomando de proveedores o claves
- THEN falla con error de comando desconocido
