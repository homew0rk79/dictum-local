# Vocabulary Specification

## Purpose

El vocabulario del usuario admite reemplazos fijos y reemplazos que dependen del contexto. El dictado y «Probar» comparten el motor Rust de reemplazos fijos (`vocabulary::apply`).

## Requirements

### Requirement: Modelo de entrada y migración de esquema

El sistema MUST almacenar por entrada el término canónico, las variantes, la nota, `enabled` y `contextual`. Las migraciones MUST ser transaccionales e idempotentes. La migración 0→1 añade `enabled` (por defecto 1) y `note` (por defecto vacío) y crea `vocabulary_variant` con borrado en cascada. La migración 1→2 MUST conservar todas las filas, incluidas sus variantes, y añadir `contextual` (por defecto 0).

#### Scenario: Migrar base existente
- GIVEN una base con `user_version` 0 y 3 términos
- WHEN la app abre el almacén
- THEN los 3 términos siguen con su id, `enabled`=1 y `note`=""
- AND `user_version` es 2 y reabrir no cambia nada

#### Scenario: Migrar vocabulario con variantes
- GIVEN una base versión 1 con un término deshabilitado, una nota y variantes
- WHEN la app abre y vuelve a abrir el almacén
- THEN la versión es 2 y se conservan los datos con `contextual` desactivado

#### Scenario: Borrado en cascada
- GIVEN una entrada con 2 variantes
- WHEN se elimina la entrada
- THEN no queda ninguna fila en `vocabulary_variant` para ese id

### Requirement: Validación de entradas y colisiones

Rust MUST ser el validador. Se MUST rechazar un término vacío o duplicado, una variante vacía, y cualquier variante cuya clave normalizada coincida con un término (incluido el propio) o con una variante de otra entrada. Las variantes repetidas dentro de la misma entrada se deduplican. Un error MUST identificar el conflicto y no guardar nada.

#### Scenario: Término duplicado
- GIVEN existe "Claude Code"
- WHEN se guarda otra entrada "claude code"
- THEN se rechaza con error de duplicado y no se persiste

#### Scenario: Colisión de variante
- GIVEN "Claude Code" con variante "cloud code"
- WHEN se guarda "Cloud Code" como variante de otra entrada "Foo"
- THEN se rechaza indicando la entrada en conflicto

#### Scenario: Variante igual a un término
- GIVEN existe el término "Tauri"
- WHEN otra entrada añade la variante "tauri"
- THEN se rechaza

### Requirement: Reemplazo determinista

`vocabulary::apply(text, entries)` MUST devolver el texto corregido y la lista de correcciones aplicadas. MUST ignorar mayúsculas y acentos al comparar, respetar límites de palabra, preferir la variante más larga y hacer una sola pasada. Solo MUST aplicarse las entradas fijas habilitadas. El resultado MUST ser el término canónico tal como se escribió. La misma entrada y el mismo vocabulario MUST producir el mismo resultado.

#### Scenario: Reemplazo básico
- GIVEN "Claude Code" con variante "cloud code"
- WHEN se aplica a "abre cloud code ahora"
- THEN el resultado es "abre Claude Code ahora" con 1 corrección

#### Scenario: Mayúsculas y acentos
- GIVEN "Taurí" con variante "táury"
- WHEN se aplica a "usa TAURY hoy"
- THEN el resultado es "usa Taurí hoy"

#### Scenario: Límites de palabra
- GIVEN "Claude" con variante "cloud"
- WHEN se aplica a "cloudflare y cloud"
- THEN el resultado es "cloudflare y Claude"

#### Scenario: Gana la más larga
- GIVEN "Claude" (variante "cloud") y "Claude Code" (variante "cloud code")
- WHEN se aplica a "cloud code"
- THEN el resultado es "Claude Code" con 1 corrección

#### Scenario: Una variante contextual comparte palabras con una fija
- GIVEN «Claude» contextual con «cloud» y «Claude Code» fijo con «cloud code»
- WHEN se aplica el motor a «abre cloud code en la cloud de Amazon»
- THEN devuelve «abre Claude Code en la cloud de Amazon»
- AND las variantes contextuales siguen sujetas a las mismas reglas de colisión

#### Scenario: Entrada deshabilitada
- GIVEN "Claude Code" con "cloud code" y `enabled`=false
- WHEN se aplica a "cloud code"
- THEN el texto no cambia y no hay correcciones

#### Scenario: Sin variantes habilitadas en el texto
- GIVEN un texto sin variantes de entradas habilitadas
- WHEN se aplica el vocabulario
- THEN el texto queda igual y la lista de correcciones está vacía

#### Scenario: Una sola pasada
- GIVEN el término "A B" con variante "B C"
- WHEN se aplica a "B C C"
- THEN el resultado es "A B C" con 1 corrección

### Requirement: Probar usa el mismo motor

El comando `test_vocabulary(text)` MUST invocar `vocabulary::apply` con las entradas guardadas y devolver el mismo resultado fijo que el pipeline. MUST indicar si queda alguna variante contextual habilitada para evaluar durante el pulido. La detección MUST hacerse en Rust.

#### Scenario: Paridad probar/pipeline
- GIVEN entradas guardadas y el texto crudo "cloud code"
- WHEN se llama a `test_vocabulary` y se procesa el mismo texto por el pipeline
- THEN ambos resultados y listas de correcciones son idénticos

### Requirement: Integración en el pipeline

El reemplazo MUST aplicarse al texto final crudo antes del pulido con Ollama y antes de insertar. El texto crudo MUST conservarse sin modificar en `last_dictation`. Los términos canónicos habilitados MUST seguir enviándose al prompt de Ollama, al check `Protected` y al prompt de Whisper. El reemplazo MUST funcionar con Parakeet, Nemotron y Whisper. En Live, los parciales MUST seguir siendo solo de anexado. El pulido en segundo plano MAY corregir segmentos confirmados con el mismo motor, siempre que al detenerse se apliquen los reemplazos al texto final completo.

#### Scenario: Crudo preservado
- GIVEN dictado crudo "abre cloud code"
- WHEN termina el pipeline
- THEN `last_dictation.raw`="abre cloud code" y `final`="abre Claude Code"

#### Scenario: Live solo al final
- GIVEN Live con Nemotron y parciales anexados "abre cloud"
- WHEN llega el texto final "abre cloud code"
- THEN los parciales no se reescriben y `live_update` recibe "abre Claude Code"

#### Scenario: Pulido no revierte
- GIVEN pulido activo y el término "Claude Code"
- WHEN Ollama devuelve una salida que lo elimina
- THEN se rechaza por `Protected` y se inserta el texto corregido sin pulir

### Requirement: Añadir desde la última dictación

Inicio MUST permitir añadir un término a partir de `last_dictation` (texto crudo prellenado como variante). La entrada MUST pasar por la misma validación.

#### Scenario: Añadir término desde Inicio
- GIVEN `last_dictation.raw`="abre cloud code"
- WHEN el usuario elige "cloud code" y el término "Claude Code"
- THEN se crea la entrada con variante "cloud code"
- AND si colisiona, se muestra el error sin cerrar el diálogo
