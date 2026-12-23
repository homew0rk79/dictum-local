# Verificación de local-prisma-revamp

**Veredicto: FAIL.** Hay incumplimientos observables del contrato de idioma, pulido y acceso a red. Faltan pruebas que demuestren varios escenarios de dictado en Windows.

Revisión independiente de `origin/main` en `5ecb0098f29678c6daacea3643a4f034f94eb9d2`, merge del PR #24. Modo Strict TDD según `openspec/config.yaml:10`. Los 30 elementos de `tasks.md` están marcados. La revisión tomó como contrato las cinco especificaciones y contrastó el diseño, la propuesta y las afirmaciones de `apply-progress.md` con el código y los resultados actuales. El árbol rastreado estaba limpio al comenzar. `.atl/skill-registry.md` era preexistente y se conservó. La única escritura en el repositorio fue este informe.

## CRITICAL

- **C1. ES/EN incompleto en pantalla.** El catálogo tiene ambas traducciones para sus 136 claves, pero el arranque fallido muestra título y botón fijos en inglés, y la cápsula usa el idioma del sistema incluso cuando los ajustes fijan otro. Además, los mensajes ingleses emitidos por Rust desplazan el catálogo durante la transcripción y el pulido. Evidencia en `src/App.tsx:33`, `src/App.tsx:46`, `src/routes/Overlay.tsx:27`, `src/routes/Overlay.tsx:59`, `src-tauri/src/commands.rs:382` y `src-tauri/src/commands.rs:555`.
- **C2. La CLI puede acceder a un WAV por red.** Lee la ruta recibida mediante la API de archivos de Windows sin restringirla a una unidad local. Un WAV en un recurso compartido queda fuera de las dos excepciones de red del contrato. El importador de modelos aplica controles de ruta local que la CLI de transcripción no aplica. La sonda pasó con un archivo local. Evidencia en `src-tauri/src/bin/dictum-cli.rs:103` y `src-tauri/src/transcribe/native.rs:396`.
- **C3. Un rechazo de Protected permite insertar el resto del dictado pulido.** El contrato pide el texto corregido sin pulir cuando se rechaza la salida. El validador rechaza por unidad y conserva el pulido de las otras. La prueba actual confirma dos unidades, una pulida y motivo `protected`. El pipeline toma ese resultado y fija `polished` si pasó alguna unidad. Evidencia en `src-tauri/src/format.rs:1069`, `src-tauri/src/format.rs:1535` y `src-tauri/src/commands.rs:574`.
- **C4. Los ajustes v2 admiten un estado de pulido incoherente con el interruptor único.** Con `enabled=true` y `pasteAtEnd=false`, Ajustes muestra pulido activo, pero batch omite Ollama. Live puede calcular una vista previa después de insertar y mantener `polished=false`. La unificación ocurre solo al migrar un esquema anterior a v2. Evidencia en `src-tauri/src/store.rs:217`, `src-tauri/src/settings_migration.rs:42`, `src/features/settings/SettingsScreen.tsx:66` y `src-tauri/src/commands.rs:304`, `:645`, `:664`.
- **C5. Faltan pruebas completas del dictado de escritorio.** Quedaron sin ejercicio directo el ciclo del atajo hold y la corrección final de Live en el editor. La evidencia de tráfico durante el dictado, publicación IPC y pulido caído o correcto cubre solo partes del recorrido. La prueba nativa con audio permanece omitida. Evidencia en `src-tauri/src/hotkey.rs:67`, `src-tauri/src/commands.rs:393`, `:560`, `:640`, `src-tauri/tests/cli.rs:4` y `src-tauri/tests/native_smoke.rs:14`. Véanse D1–D8 y V15.
- **C6. Falta ejecutar el rechazo de una descarga corrupta de principio a fin.** La prueba Rust de corrupción solo verifica el hash. La de interfaz simula el error y el test HTTP exitoso comprueba reanudación. Queda sin demostrar el borrado del parcial y la ausencia de activación en una misma descarga fallida. Evidencia en `src-tauri/src/transcribe/native.rs:298`, `:1012`, `:1143` y `src/features/models/ModelsScreen.test.tsx:34`.

## WARNING

- **W1. La UI enlaza a un tercer host.** El enlace a `ollama.com` es una navegación voluntaria de instalación documentada y no transporta audio ni texto. Queda fuera de los dos destinos permitidos si el contrato se aplica también a enlaces externos iniciados por el usuario. Evidencia en `src/features/models/components/ModelsView.tsx:38`, `src/features/models/ModelsScreen.test.tsx:110` y `PRIVACY.md:17`.
- **W2. La trazabilidad RED/GREEN y la triangulación son parciales.** Hay tablas RED/GREEN, pero incluyen errores de importación, descripciones sin prueba identificada y una prueba de red ejecutada tras la retirada del proveedor. Los casos del matcher y del validador sí tienen aserciones con resultados distintos en dos pruebas parametrizadas. Evidencia en `openspec/changes/local-prisma-revamp/apply-progress.md:7`, `:104`, `src-tauri/src/vocabulary/matcher.rs:94` y `src-tauri/src/vocabulary/validate.rs:116`.
- **W3. Quedó un ejemplo de configuración de STT retirado.** Está fuera del código ejecutable. Los README y PRIVACY describen Prisma. La tarea documental nombra NOTAS.md, que no figura en el árbol rastreado. Evidencia en `examples/providers/openai-compatible.json:3`, `README.md:5`, `PRIVACY.md:5` y `openspec/changes/local-prisma-revamp/tasks.md:104`.
- **W4. Las aserciones de CSS de la cápsula acoplan parte de la prueba a su implementación.** La prueba también verifica los roles y estados visibles. Evidencia en `src/routes/Overlay.test.tsx:39` y `:88`.
- **W5. Hay cobertura parcial de migración, validación y superficie IPC.** La prueba del aviso de Modelos monta la pantalla con un ajuste preparado. El duplicado canónico se prueba en el validador y la conservación de filas con otra colisión. La retirada de comandos Tauri se comprobó en el registro estático. Evidencia en `src/features/models/ModelsScreen.test.tsx:59`, `src-tauri/src/vocabulary/validate.rs:118`, `src-tauri/src/vocabulary/repo.rs:140` y `src-tauri/src/lib.rs:95`.

## SUGGESTION

- Probar en Windows una dictación por motor con una variante guardada y el mismo texto en «Probar». Para Nemotron, registrar el texto insertado por cada parcial y la corrección final. Sustituir Ollama por una respuesta controlada en loopback permitiría cubrir aceptación, caída y rechazo en el pipeline real.
- Añadir una prueba determinista de descarga inválida con un servidor de prueba en loopback, comprobando el error devuelto, el estado del modelo y la ausencia del archivo parcial.

## Resultados

| Comando o sonda | Resultado |
|---|---|
| `powershell -NoProfile -File D:\Proyectos\transcriptor-prueba\build-repo.ps1 -TestRust` | 95 aprobadas, 0 fallidas, 0 omitidas. Salida 0. |
| `cargo test --locked --all-targets`, con el mismo entorno portátil | 97 aprobadas, 0 fallidas, 1 omitida. Salida 0. Son las 95 de biblioteca y 2 de CLI. Los dos destinos binarios tienen 0 tests. La prueba omitida requiere `DICTUM_SMOKE_MODELS` y `DICTUM_SMOKE_WAV` (`src-tauri/tests/native_smoke.rs:14`). |
| `npm test` | 9 archivos, 38 aprobadas, 0 fallidas, 0 omitidas. Salida 0. |
| `npx tsc --noEmit` | Salida 0, sin diagnósticos. |
| `cargo clippy --locked --all-targets -- -D warnings`, con el mismo entorno portátil | Salida 0, sin diagnósticos de Clippy. El script de sherpa-onnx-sys anunció la copia de DLL. |
| Sondas CLI independientes | `providers` y `keys` terminaron cada uno con código 2 y «unrecognized subcommand». `transcribe` con Whisper Base y WAV sintético PCM mono de 16 kHz terminó con código 0 e imprimió `The local dictation test is working today.` La sonda usó datos temporales y pesos ya presentes. No incluyó captura de red. |

Las comprobaciones de todos los destinos y Clippy reutilizaron en memoria la configuración del script portátil. Frontend tiene 11 pruebas unitarias en 4 archivos y 27 pruebas de componentes e integración con IPC simulado en 5 archivos. Rust ejecutó 95 pruebas de biblioteca en 16 archivos fuente, con unidades puras e integración de componentes, SQLite y un servidor HTTP local. Las 2 pruebas del binario cubren la CLI por proceso. La prueba optativa del motor no cubre la UI ni el pipeline de vocabulario. No hubo sesión E2E de escritorio ni medición de cobertura. La configuración de OpenSpec declara cobertura desactivada en `openspec/config.yaml:16`, y no se encontró proveedor Vitest de cobertura en las dependencias instaladas. El historial RED y la red de seguridad por tarea no se verificaron mediante reproducción de commits.

## Red y funciones retiradas

| Superficie | Clasificación y evidencia |
|---|---|
| Descarga del catálogo | **Permitida.** Diez URLs de origen, seis de Hugging Face y cuatro de GitHub. El cliente de descarga GET usa la URL del modelo y admite las redirecciones de distribución de reqwest. El cuerpo descargado se verifica antes de activarlo. `src-tauri/catalog/local-models.json:6`, `:186`, `src-tauri/src/transcribe/native.rs:90`, `:222`, `:292`. |
| Ollama | **Permitida.** GET `/api/status` y `/api/tags`, POST `/api/show` y `/api/chat`, exclusivamente en `127.0.0.1:11434`. El cliente desactiva redirecciones y proxy. El pulido comprueba que la nube está desactivada y que el modelo es local antes de enviar el texto. `src-tauri/src/live_cleanup.rs:11`, `:87`, `:106`, `:138`, `:155`, `:184`. |
| Lectura WAV de la CLI | **Incumplimiento del alcance estricto.** El acceso a un archivo puede generar tráfico del sistema de archivos. Véase C2. |
| Instalador de Ollama | **Destino externo por acción del usuario.** Fuera de la lista cerrada de destinos, con la distinción documentada en W1. No se abrió el enlace durante la revisión. |
| Desarrollo, IPC, permisos, pruebas | `localhost:1420` es el servidor de desarrollo. `ipc.localhost` y `asset.localhost` pertenecen al WebView. El esquema JSON es una referencia de configuración. El comando de permisos abre `ms-settings:`. Los sockets efímeros y `example.com` son fixtures. `src-tauri/tauri.conf.json:2`, `:8`, `:46`, `src-tauri/src/commands.rs:962`, `src-tauri/src/transcribe/native.rs:1148`, `src-tauri/src/live_cleanup.rs:340`, `src-tauri/tests/cli.rs:7`. |

La búsqueda en `src/` y `src-tauri/src/` incluyó HTTP(S), WebSockets, clientes de red, apertura de URLs, proveedores, claves, keychain, modo comando, sync, historial, snippets, costes y zero-retention. No se encontraron consumidores de STT remoto ni opciones activas de esas funciones. Los usos de `history` y `snippets` en Rust permanecen en comentarios y fixtures de conservación. `Provider` en `NativeProvider` designa el motor local. El reconocimiento por lotes si Live falla y el reintento de temperatura de Whisper siguen siendo locales. Los nombres antiguos de nube que quedan en fixtures ejercitan la compatibilidad. El registro relevante está en `src-tauri/src/lib.rs:95`, la forma activa en `src-tauri/src/store.rs:61` y su regresión en `src-tauri/src/store.rs:446`. El selector de rutas está en `src/app/Sidebar.tsx:4`. La revisión estática no sustituye la medición del tráfico durante una sesión real.

## Matriz de requisitos

**PASS** implica evidencia de una prueba ejecutada del comportamiento. Se aceptan pruebas de capas complementarias cuando verifican el mismo contrato. **PARTIAL** indica evidencia de solo parte del comportamiento o uso de una simulación que omite una condición decisiva. **FAIL** indica un incumplimiento demostrado. **UNTESTED** indica ausencia de una prueba que ejecute el comportamiento. Las referencias de la primera columna indican la línea del encabezado en el `spec.md` de cada capacidad.

| Capacidad y requisito | Estado | Evidencia de implementación y verificación |
|---|---|---|
| App:9 · i18n ES/EN | FAIL | Catálogo y resolución en `src/shared/i18n/catalog.ts:4`, `:145`. Pruebas en `src/shared/i18n/catalog.test.ts:5`, `:17`. Incumplimientos del arranque y cápsula en C1. |
| App:23 · Navegación y tema | PASS | `src/app/Sidebar.tsx:4`, `src/App.tsx:55`, `src/shared/theme/tokens.css:1`. Navegación, atributo activo y tema persistido en `src/app/App.test.tsx:22`, `:57`. |
| App:32 · Inicio | PASS | `src/features/dictation/DictationScreen.tsx:21`, `:50` y `src/features/dictation/components/DictationView.tsx:64`. Vista previa, correcciones, pulido y alta en `src/features/dictation/DictationScreen.test.tsx:19`, `:37`. |
| App:46 · Cápsula flotante | PASS | `src/routes/Overlay.tsx:38`, `:58` y `src-tauri/src/commands.rs:804`. Estado, parciales y proceso en `src/routes/Overlay.test.tsx:25`, `:35`. La configuración de idioma se evalúa en App:9. |
| App:55 · Pantalla Vocabulario | PASS | `src/features/vocabulary/VocabularyScreen.tsx:29`, `:46` y `src/features/vocabulary/api.ts:18`. Lista, CRUD, errores y preview en `src/features/vocabulary/VocabularyScreen.test.tsx:23`, `:52`, `:75`. |
| App:69 · Ajustes | PASS | `src/features/settings/SettingsScreen.tsx:37`, `:55`, `:74`. Controles locales y exclusión de nube en `src/app/App.test.tsx:46`. |
| App:78 · Onboarding | PASS | `src/App.tsx:53`, `src/features/onboarding/OnboardingScreen.tsx:85`, `:112`, `src-tauri/src/store.rs:252`. Primera ejecución, selección, confirmación y reapertura con IPC simulado en `src/app/App.test.tsx:67`, `:90`. |
| Dictado:9 · Solo proveedor local | FAIL | Motores locales en `src-tauri/src/commands.rs:502`, `:789`. IPC y ajustes activos verificados estáticamente y en `src-tauri/src/store.rs:446`. La CLI admite lectura remota por la API de archivos. Véase C2. |
| Dictado:23 · Hotkey e inserción | PARTIAL | `src-tauri/src/hotkey.rs:67`, `src-tauri/src/store.rs:112`, `src-tauri/src/inject.rs:44`. Normalización, modo batch y ganancia en `src-tauri/src/store.rs:646`, `src-tauri/src/commands.rs:1324`, `src-tauri/src/audio.rs:499`. Ciclo hold de Windows sin prueba directa. |
| Dictado:37 · Pulido con Ollama | FAIL | `src-tauri/src/live_cleanup.rs:106` y `src-tauri/src/commands.rs:560`. `src-tauri/src/format.rs:1535` confirma pulido parcial tras rechazo. Los flags dispares en v2 también pueden impedir pulido activo en batch. Véanse C3 y C4. |
| Dictado:51 · Última dictación en memoria | PARTIAL | `src-tauri/src/commands.rs:50`, `:389`, `:474`. Reinicio y consumo de evento simulado probados en `src-tauri/src/commands.rs:1398` y `src/features/dictation/DictationScreen.test.tsx:19`. Falta probar emisión real y resultado de IPC. |
| Dictado:65 · CLI local | FAIL | `src-tauri/src/bin/dictum-cli.rs:23`, `:41`, `:103`. Las sondas de CLI pasaron en disco local y descartaron comandos retirados. La lectura de WAV conserva el incumplimiento de C2. |
| Modelos:9 · Catálogo y estado | PASS | `src-tauri/src/transcribe/native.rs:72`, `src/features/models/components/ModelsView.tsx:54`. Catálogo, activo y progreso en `src/features/models/ModelsScreen.test.tsx:34`. |
| Modelos:18 · Descarga e importación | PARTIAL | `src-tauri/src/transcribe/native.rs:110`, `:280`. Descarga exitosa, verificación de datos corruptos, importación y error simulado en `src-tauri/src/transcribe/native.rs:1012`, `:1042`, `:1143`, `src/features/models/ModelsScreen.test.tsx:34`. Véase C6. |
| Modelos:32 · Selección | PASS | `src-tauri/src/model_commands.rs:13`, `:27`. Persistencia y rechazo de modelo ausente en `:52`. |
| Modelos:41 · Estado de Ollama | PASS | `src-tauri/src/live_cleanup.rs:155`, `src/features/models/components/ModelsView.tsx:25`. Conversión del estado en `src-tauri/src/live_cleanup.rs:293` y UI en `src/features/models/ModelsScreen.test.tsx:93`, `:107`, `:117`. |
| Migración:9 · Esquema versionado | PASS | `src-tauri/src/store.rs:61`, `:190`. Primera persistencia y segunda lectura sin escritura en `:480`, `:516`. |
| Migración:18 · Usuario legacy en la nube | PARTIAL | `src-tauri/src/settings_migration.rs:36`, `:47`. Fixture realista, prioridades y respaldo en `src-tauri/src/store.rs:446`, `:480` y `src-tauri/src/settings_migration.rs:73`. Falta conectar el arranque migrado al aviso de Modelos en una prueba. |
| Migración:43 · Sin reseteo silencioso | PASS | `src-tauri/src/settings_migration.rs:7`, `src-tauri/src/store.rs:190`. Fixtures y recuperación en `src-tauri/src/store.rs:446`, `:553`, `:575`. |
| Migración:52 · Datos no destructivos | PASS | `src-tauri/src/store.rs:158`, `:239`. Aserciones sobre ambas tablas y JSON de proveedor en `:527`, `:547`. |
| Vocabulario:9 · Entrada y migración de esquema | PASS | `src-tauri/src/store.rs:158`, `src-tauri/src/vocabulary/repo.rs:44`. Migración transaccional, reapertura y cascada en `src-tauri/src/store.rs:342`, CRUD en `src-tauri/src/vocabulary/repo.rs:106`. |
| Vocabulario:24 · Validación y colisiones | PARTIAL | `src-tauri/src/vocabulary/validate.rs:33`, `src-tauri/src/vocabulary/repo.rs:44`. Pruebas de colisiones en `src-tauri/src/vocabulary/validate.rs:108` y de rollback en `src-tauri/src/vocabulary/repo.rs:140`. Falta el estado de la base tras intentar guardar un canónico duplicado. |
| Vocabulario:43 · Reemplazo determinista | PASS | `src-tauri/src/vocabulary/matcher.rs:15`. Siete comportamientos cubiertos por la tabla de `:94` y normalización en `src-tauri/src/vocabulary/normalize.rs:5`. |
| Vocabulario:82 · «Probar» comparte motor | PASS | `src-tauri/src/vocabulary/commands.rs:35`, `src-tauri/src/commands.rs:696`. Igualdad de resultado y correcciones en `src-tauri/src/commands.rs:1287`. |
| Vocabulario:91 · Integración en el pipeline | FAIL | Corrección común antes del pulido, términos activos y crudo separado en `src-tauri/src/commands.rs:500`, `:544`, `:635`, `:640`, y prompt de Whisper en `src-tauri/src/transcribe/native.rs:813`. Batch y paridad pasan. Live carece de una prueba de inserción final y el rechazo por unidad contradice la exigencia de insertar sin pulido en V16. |
| Vocabulario:110 · Añadir desde última dictación | PASS | `src/features/dictation/components/DictationView.tsx:50`, `:77`, `src/features/dictation/api.ts:26`. Prellenado y error persistente en `src/features/dictation/DictationScreen.test.tsx:37`. El repo real valida y conserva datos en `src-tauri/src/vocabulary/repo.rs:140`. |

**26 requisitos** · 16 PASS · 5 PARTIAL · 5 FAIL · 0 UNTESTED.

## Matriz de escenarios

| ID y escenario | Estado | Código y prueba o brecha |
|---|---|---|
| A1 · App:13 · Idioma del navegador | PASS | `src/shared/i18n/catalog.ts:145`, `src/App.tsx:55`. Shell en inglés con `en-US` en `src/app/App.test.tsx:34`. |
| A2 · App:18 · Claves completas | PASS | `src/shared/i18n/catalog.ts:4`, `:141`. Recorre todas las claves ES/EN en `src/shared/i18n/catalog.test.ts:17`. |
| A3 · App:27 · Navegación | PASS | `src/app/Sidebar.tsx:19`, `src/App.tsx:57`. Clic y destino activo en `src/app/App.test.tsx:22`. |
| A4 · App:36 · Con correcciones | PASS | `src/features/dictation/components/DictationView.tsx:64`. Crudo, final y corrección visibles en `src/features/dictation/DictationScreen.test.tsx:23`. |
| A5 · App:41 · Vacío | PASS | `src/features/dictation/components/DictationView.tsx:64`. Estado vacío y ausencia de botón en `src/features/dictation/DictationScreen.test.tsx:19`. |
| A6 · App:50 · Grabando | PASS | `src/routes/Overlay.tsx:38`, `:67`. Estado y parcial entre muestras en `src/routes/Overlay.test.tsx:35`. |
| A7 · App:59 · Probar | PASS | `src/features/vocabulary/VocabularyScreen.tsx:62`. Invocación y visualización en `src/features/vocabulary/VocabularyScreen.test.tsx:75`. |
| A8 · App:64 · Error de colisión | PASS | `src/features/vocabulary/VocabularyScreen.tsx:38`, `:64`. Error traducido y diálogo abierto en `src/features/vocabulary/VocabularyScreen.test.tsx:52`. |
| A9 · App:73 · Sin nube | PASS | `src/features/settings/SettingsScreen.tsx:37`, `:72`. Exclusión de proveedor, claves y sync en `src/app/App.test.tsx:46`. |
| A10 · App:82 · Primera ejecución | PASS | `src-tauri/src/store.rs:84`, `src/App.tsx:53`. Asistente inicial y shell ausente en `src/app/App.test.tsx:67`. |
| A11 · App:87 · Completado | PASS | `src/App.tsx:22`, `:53`. Con el flag guardado se vuelve directamente a Inicio en `src/app/App.test.tsx:139`. |
| A12 · App:92 · Finalizar | PASS | `src/features/onboarding/OnboardingScreen.tsx:112`, `src-tauri/src/store.rs:252`. Selección, guardado simulado, error recuperable y reapertura en `src/app/App.test.tsx:90`. |
| D1 · Dictado:13 · Sin tráfico externo | PARTIAL | `src-tauri/src/commands.rs:502`, `:789`, `src-tauri/src/live_cleanup.rs:138`. `src-tauri/tests/cli.rs:4` descarta el endpoint de STT legado sin modelo instalado. Falta observar el tráfico de una dictación de escritorio con modelo. |
| D2 · Dictado:18 · Funciones eliminadas | PARTIAL | `src-tauri/src/lib.rs:95`, `src-tauri/src/store.rs:61`. Ajustes retirados en `src-tauri/src/store.rs:446` y exclusión de la UI en `src/app/App.test.tsx:46`. Los comandos IPC se comprobaron por inspección. |
| D3 · Dictado:27 · Hold con Live | PASS | `src-tauri/src/store.rs:112`, `src/features/settings/SettingsScreen.tsx:60`. Normalización al leer en `src-tauri/src/store.rs:646` y al activar Live en `src/app/App.test.tsx:55`. |
| D4 · Dictado:32 · Hold sin Live | UNTESTED | `src-tauri/src/hotkey.rs:72` arranca al pulsar y procesa al soltar. Las pruebas de `:176` y `:182` comprueban Escape y doble pulsación. Falta ejercicio del flujo hold. |
| D5 · Dictado:41 · Ollama caído | PARTIAL | `src-tauri/src/commands.rs:560`, `:611`, `:635`. Resultado determinista probado en `src-tauri/src/format.rs:1549` y estado no disponible en `src-tauri/src/live_cleanup.rs:293`. Falta ejercitar caída, inserción y `polished=false` en la misma dictación. |
| D6 · Dictado:46 · Pulido correcto | PARTIAL | `src-tauri/src/live_cleanup.rs:106`, `src-tauri/src/commands.rs:574`, `:611`, `:635`. Aceptación del formateador en `src-tauri/src/format.rs:1366` y estado simulado en `src/routes/Overlay.test.tsx:57`. Falta la inserción por el flujo real de Ollama. |
| D7 · Dictado:55 · Actualización | PARTIAL | `src-tauri/src/commands.rs:389`, `:468`, `:474`. Estado serializado en `:1398` y suscripción simulada en `src/features/dictation/DictationScreen.test.tsx:23`. Falta probar emisión real y `at` en el retorno IPC. |
| D8 · Dictado:60 · Reinicio | PASS | `src-tauri/src/commands.rs:63`, `:481`. Un nuevo `AppState` con el mismo almacén queda vacío en `:1419`. |
| D9 · Dictado:69 · Transcribir WAV | FAIL | `src-tauri/src/bin/dictum-cli.rs:103`, `:114`, `:129`. La sonda transcribió en disco local. El código permite lectura remota. La prueba de `src-tauri/tests/cli.rs:4` no cubre archivos remotos ni inferencia exitosa. |
| D10 · Dictado:74 · Comando retirado | PASS | El enum de `src-tauri/src/bin/dictum-cli.rs:23` ofrece modelos y transcripción. Las sondas directas `providers` y `keys` devolvieron «unrecognized subcommand». La regresión existente de `src-tauri/tests/cli.rs:62` cubre el flag retirado. |
| M1 · Modelos:13 · Listado | PASS | `src/features/models/components/ModelsView.tsx:59`. Parakeet activo y Whisper descargable en `src/features/models/ModelsScreen.test.tsx:34`. |
| M2 · Modelos:22 · Hash inválido | PARTIAL | `src-tauri/src/transcribe/native.rs:292`, `:298`. Verificador en `:1012` y error simulado en `src/features/models/ModelsScreen.test.tsx:43`. Falta ejecutar descarga inválida con descarte del parcial. |
| M3 · Modelos:27 · Importar | PASS | `src-tauri/src/transcribe/native.rs:110`, `:158`. Carpeta real de fixture y estado instalado en `:1042`. Formulario y recarga en `src/features/models/ModelsScreen.test.tsx:67`. |
| M4 · Modelos:36 · Modelo no instalado | PASS | `src-tauri/src/model_commands.rs:27`. Rechazo de Whisper Base y selección intacta en `:62`. |
| M5 · Modelos:45 · Sin servicio | PASS | `src-tauri/src/live_cleanup.rs:155`, `src/features/models/components/ModelsView.tsx:36`. Estado derivado de respuestas ausentes en `src-tauri/src/live_cleanup.rs:293`. Instrucción visible con IPC simulado en `src/features/models/ModelsScreen.test.tsx:107`. |
| M6 · Modelos:50 · Modelo ausente | PASS | `src-tauri/src/live_cleanup.rs:171`, `src/features/models/components/ModelsView.tsx:45`. Rust verifica servicio disponible y modelo ausente en `src-tauri/src/live_cleanup.rs:299`. UI muestra el comando en `src/features/models/ModelsScreen.test.tsx:93`. |
| S1 · Migración:13 · Persistencia | PASS | `src-tauri/src/store.rs:217`, `:239`. Versión 2 escrita y trigger que detecta una segunda escritura en `:511`. |
| S2 · Migración:22 · Configurado en la nube | PASS | `src-tauri/src/settings_migration.rs:7`, `:47`, `src/App.tsx:53`. El fixture pierde campos retirados y conserva onboarding en `src-tauri/src/store.rs:446`, `:503`. El flag evita el asistente en `src/app/App.test.tsx:139`. |
| S3 · Migración:28 · Modelo local no instalado | PARTIAL | `src-tauri/src/settings_migration.rs:56`, `src/App.tsx:53`, `src/features/models/ModelsScreen.tsx:66`. Ajuste de respaldo en `src-tauri/src/store.rs:446`; aviso con estado preparado en `src/features/models/ModelsScreen.test.tsx:59`. Falta arrancar la app con el fixture migrado y abrir Modelos en una sola prueba. |
| S4 · Migración:33 · Idioma francés | PASS | `src-tauri/src/settings_migration.rs:39`. El fixture `fr` se convierte en `auto` en `src-tauri/src/store.rs:506`. |
| S5 · Migración:38 · Pulido unificado | PASS | `src-tauri/src/settings_migration.rs:42`, `src/features/settings/SettingsScreen.tsx:66`. El fixture v1 termina con ambos flags verdaderos y conserva `inlineDraft` en `src-tauri/src/store.rs:509`. |
| S6 · Migración:47 · Fixture legacy | PASS | `src-tauri/src/settings_migration.rs:7`. Fixture `src-tauri/tests/fixtures/legacy-cloud-config.json:1` con flag conservado en `src-tauri/src/store.rs:446`, `:507`. |
| S7 · Migración:56 · Datos intactos | PASS | `src-tauri/src/store.rs:158`, `:239`. Filas intactas y JSON de proveedor preservado en `:527`, `:547`. |
| V1 · Vocabulario:13 · Migrar base existente | PASS | `src-tauri/src/store.rs:158`. Tres filas, metadatos, versión 1 y reapertura en `:342`. |
| V2 · Vocabulario:19 · Borrado en cascada | PASS | `src-tauri/src/store.rs:151`, `:174`, `src-tauri/src/vocabulary/repo.rs:87`. Dos variantes eliminadas en `src-tauri/src/store.rs:375`. |
| V3 · Vocabulario:28 · Término duplicado | PARTIAL | `src-tauri/src/vocabulary/validate.rs:45`, `src-tauri/src/vocabulary/repo.rs:44`. Código exacto de duplicado en `src-tauri/src/vocabulary/validate.rs:118`. El rollback solo se afirma directamente para otro conflicto en `src-tauri/src/vocabulary/repo.rs:140`. |
| V4 · Vocabulario:33 · Colisión de variante | PASS | `src-tauri/src/vocabulary/validate.rs:76`. Entrada conflictiva nombrada y BD intacta en `src-tauri/src/vocabulary/repo.rs:140`. |
| V5 · Vocabulario:38 · Variante igual a un término | PASS | `src-tauri/src/vocabulary/validate.rs:69`. Término propio y ajeno en `:119`, `:120`. |
| V6 · Vocabulario:47 · Reemplazo básico | PASS | `src-tauri/src/vocabulary/matcher.rs:54`. Frase esperada y una corrección en `:95`. |
| V7 · Vocabulario:52 · Mayúsculas y acentos | PASS | `src-tauri/src/vocabulary/matcher.rs:7`, `:35`. `TAURY` → `Taurí` en `:96`. |
| V8 · Vocabulario:57 · Límites de palabra | PASS | `src-tauri/src/vocabulary/matcher.rs:28`, `:44`. Conserva `cloudflare` y corrige `cloud` en `:97`. |
| V9 · Vocabulario:62 · Gana la más larga | PASS | `src-tauri/src/vocabulary/matcher.rs:26`, `:43`. Variantes superpuestas y una corrección en `:82`, `:95`. |
| V10 · Vocabulario:67 · Entrada deshabilitada | PASS | `src-tauri/src/vocabulary/matcher.rs:17`. Conserva la variante inactiva y cero correcciones en `:99`. |
| V11 · Vocabulario:72 · Sin variantes habilitadas en el texto | PASS | `src-tauri/src/vocabulary/matcher.rs:56`, `:68`. Texto intacto y lista vacía en `:99`, `:103`. |
| V12 · Vocabulario:77 · Una sola pasada | PASS | `src-tauri/src/vocabulary/matcher.rs:56`, `:64`. Caso `B C C` produce `A B C` una vez en `:100`. |
| V13 · Vocabulario:86 · Paridad probar/pipeline | PASS | `src-tauri/src/vocabulary/commands.rs:35`, `src-tauri/src/commands.rs:696`. Comparación de ambos resultados y sus correcciones con entradas guardadas en `:1306`. |
| V14 · Vocabulario:95 · Crudo preservado | PASS | `src-tauri/src/commands.rs:454`, `:673`. Inserción y comparación crudo/final en `:1353`, `:1368`. |
| V15 · Vocabulario:100 · Live solo al final | UNTESTED | Parciales crudos de solo anexado en `src-tauri/src/commands.rs:734`, `:804`, corrección final en `:640`. La UI prueba visualización en `src/routes/Overlay.test.tsx:35`, sin inserción. La prueba de Nemotron en `src-tauri/tests/native_smoke.rs:86` está omitida y solo comprueba reconocimiento. |
| V16 · Vocabulario:105 · Pulido no revierte | FAIL | Una unidad protegida vuelve a su forma corregida en `src-tauri/src/commands.rs:1309`. Con más unidades el código conserva las que sí pasa Ollama. La regresión en `src-tauri/src/format.rs:1535` confirma una unidad pulida y una rechazada por Protected, en contra del resultado global especificado. |
| V17 · Vocabulario:114 · Añadir término desde Inicio | PASS | `src/features/dictation/components/DictationView.tsx:77`, `src/features/dictation/api.ts:26`, `src-tauri/src/vocabulary/commands.rs:20`. Prellenado, persistencia delegada a Rust, colisión y reintento en `src/features/dictation/DictationScreen.test.tsx:37`; escritura y rollback en `src-tauri/src/vocabulary/repo.rs:106`, `:140`. |

**52 escenarios** · 40 PASS · 8 PARTIAL · 2 FAIL · 2 UNTESTED.

## Coherencia con diseño y cierre

| Decisión de diseño | Resultado |
|---|---|
| Dominio Rust, repositorio SQLite y adaptador IPC | Alineado. El matcher se comparte, el repositorio valida en transacción inmediata y SQL protege la unicidad de variantes. `src-tauri/src/vocabulary/matcher.rs:15`, `src-tauri/src/vocabulary/repo.rs:44`, `src-tauri/src/store.rs:174`. |
| Términos activos, crudo y Live | Alineado en código estático. Corrección antes de Ollama y de la inserción en el camino común y crudo conservado en memoria. Los rechazos se manejan por unidad, con el resultado de C3. `src-tauri/src/commands.rs:500`, `:544`, `:635`, `:640`. |
| Migración tolerante, no destructiva y modelo local | Alineado para v0/v1. El diseño mencionaba forzar el campo de proveedor offline. La forma activa posterior elimina el campo y conserva el efecto local. `src-tauri/src/settings_migration.rs:7`, `:36`, `src-tauri/src/store.rs:61`, `:239`. |
| Estado y transporte de Ollama | Misma dirección y cliente sin proxy ni redirecciones. El diagnóstico consulta estado y catálogo local. Antes de enviar texto se aplica además la comprobación de metadatos de `checked_model`. `src-tauri/src/live_cleanup.rs:138`, `:155`, `:184`. |
| Shell Prisma y eliminación | Las cuatro rutas, tokens, IPC compartido y borrado de funciones activas están presentes. El idioma de la cápsula y del fallo inicial diverge del catálogo. `src/app/Sidebar.tsx:4`, `src/shared/theme/tokens.css:1`, `src/shared/ipc/invoke.ts:5`, `src-tauri/src/lib.rs:95`, `src/routes/Overlay.tsx:27`. |

**Veredicto final: FAIL.** Las suites ejecutadas pasan. Quedan cinco requisitos con incumplimientos y dos escenarios sin prueba directa. La revisión no justifica archivar el cambio como verificado.

