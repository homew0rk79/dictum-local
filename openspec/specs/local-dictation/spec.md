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

### Requirement: Variantes de vocabulario contextuales en el pulido

El prompt MUST incluir en orden estable todos los pares contextuales habilitados, aunque la variante no aparezca en el texto. MUST tratar sus valores y notas como datos, delimitar y escapar los valores, y acotar la nota sin saltos de línea ni caracteres de control. Sin pares contextuales, el prompt MUST ser idéntico al de entradas fijas. El validador MUST permitir un par declarado solo en la dirección variante → término y en la posición alineada. MUST conservar las palabras vecinas y las comprobaciones de términos protegidos. El reemplazo declarado MUST quedar fuera del presupuesto de correcciones por unidad.

#### Scenario: Una misma variante con dos sentidos
- GIVEN «cloud» es una variante contextual de «Claude» y la nota lo describe como asistente de inteligencia artificial
- WHEN Ollama corrige «pregunta a cloud cómo resumir esto» o conserva «la cloud de Amazon»
- THEN el validador acepta ambos resultados si pasan las demás comprobaciones
- AND si el pulido está desactivado, falla o se rechaza, el motor fijo conserva «cloud»

### Requirement: Pulido incremental de Live con pegado al final

Con Live y el pegado pulido al final activos, el sistema MUST pulir en segundo plano el tramo abierto junto con los nuevos segmentos confirmados por Nemotron. La cápsula MUST seguir mostrando el texto crudo. La última oración MUST seguir abierta hasta recibir más contexto o detener el dictado, aunque el modelo ya le haya puesto punto. El sistema MUST consolidar el resto de las oraciones validadas solo si puede ubicar todos sus límites sin ambigüedad en el texto original. Al detener la grabación MUST aplicar el vocabulario al texto final completo y revalidar las coincidencias del texto corregido y el diccionario antes de reutilizar resultados.

#### Scenario: Borrador en el cuadro de texto
- GIVEN Live, pulido y «Escribir el borrador mientras hablo» activos
- WHEN llegan parciales y el control original conserva el foco
- THEN se escriben en el cursor y al terminar se reemplazan por el texto pulido solo si se verifica que el borrador sigue intacto
- AND si no se puede verificar, el borrador se conserva y el texto final se copia al portapapeles

#### Scenario: Pausa y continuación del dictado
- GIVEN Nemotron confirma un segmento en mitad de una oración
- WHEN Ollama devuelve un punto al final del tramo o se acumulan más segmentos mientras responde
- THEN se agrupan los segmentos pendientes y la oración abierta se pule con la continuación
- AND las oraciones ya consolidadas con contexto a la derecha se reutilizan sin reenviarlas
- AND al detenerse se pule el tramo abierto junto con la cola pendiente dentro del plazo, o se reutiliza la última respuesta si su entrada coincide exactamente
- AND si el tramo abierto supera el límite especulativo, se reserva para el pulido final sin cortarlo en una pausa

#### Scenario: Un reemplazo cruza una pausa
- GIVEN la variante «cloud code» abarca dos segmentos confirmados
- WHEN el vocabulario corrige el texto a «Claude Code»
- THEN se pule el tramo que contiene el reemplazo entero y se reutilizan las oraciones consolidadas que sigan coincidiendo

#### Scenario: Cambian los datos contextuales al detenerse
- GIVEN se envió una petición especulativa con un conjunto de pares contextuales y notas
- WHEN una variante, el término o el significado usado por el prompt cambia
- THEN se descarta el trabajo especulativo y se usa el conjunto actualizado
- AND se deja abierto un tramo con un reemplazo de varias palabras cuando el corte no puede establecerse con certeza

#### Scenario: El pulido falla o se cancela
- GIVEN hay trabajo de pulido incremental pendiente
- WHEN una respuesta especulativa se rechaza o falla y se dispone de más contexto
- THEN se vuelve a intentar con el tramo ampliado
- AND si el validador rechaza una respuesta que se usaría para la inserción, se inserta el texto corregido completo con polished=false
- AND un error transitorio permite el intento final dentro del plazo; si el intento falla o vence el plazo, se aplica el formato determinista a todo el texto
- AND si el usuario cancela, comienza otro dictado o se invalida el permiso de pulido, se cancela el trabajo anterior y sus resultados se descartan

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
