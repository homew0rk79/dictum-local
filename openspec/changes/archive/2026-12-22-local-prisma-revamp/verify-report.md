# Segunda verificación de local-prisma-revamp

**Veredicto: FAIL.** La corrección final de Live sin pulido puede borrar texto ajeno al dictado al cambiar el foco o mover el cursor. Las suites solicitadas pasaron.

Revisión independiente de `main` y `origin/main` en `5499ed0b1976eb0cf6df63a18ec4d77642f5c08b`, merge del PR #25. Se ejecutó `git fetch origin` y se verificó que el árbol rastreado y el índice estaban limpios. Ya existían `.atl/skill-registry.md` y `verify-report-1.md` como archivos sin seguimiento. Modo Strict TDD según `openspec/config.yaml:10`. Se leyeron la propuesta, las cinco especificaciones, el diseño y las tareas. Las afirmaciones de progreso se contrastaron con el código y las pruebas. Las 30 tareas están marcadas, con el desvío documental indicado en W3.

## CRITICAL

- **C7 · Live sin pulido puede borrar texto ajeno al dictado.** Se registra el destino al iniciar (`src-tauri/src/commands.rs:284`), pero los parciales comprueban el foco solo cuando el pulido al final está activo (`src-tauri/src/commands.rs:690`). Sin pulido, la rama final llama a `live_update` con el borrador memorizado sin comprobar que el destino, el cursor o el texto anterior sean los mismos (`src-tauri/src/commands.rs:610`). Si hay una variante que corregir, `live_update` emite un retroceso por unidad UTF-16 del sufijo anterior y escribe el sufijo corregido en el foco actual (`src-tauri/src/inject.rs:96`, `:111`). También puede borrar texto del campo actual al limpiar el borrador después de que falle el motor Live (`src-tauri/src/commands.rs:629`). La rama con pulido ya dispone de un reemplazo que comprueba destino y borrador (`src-tauri/src/commands.rs:561`, `:574`). La llamada de corrección final ya estaba en el commit 0da70aa5, anterior al PR #25. El defecto se establece por el flujo de código. Su manifestación en controles de escritorio se dejó para la lista manual.

## WARNING

- **C2 aceptado · WAV en UNC o unidad de red.** La CLI abre la ruta indicada por el usuario mediante `tokio::fs::read` (`src-tauri/src/bin/dictum-cli.rs:103`). La sonda con disco local pasó. Una ruta remota elegida explícitamente puede generar tráfico del sistema de archivos.
- **W2 · Trazabilidad RED/GREEN incompleta.** Las primeras filas de dominio registran errores de importación como RED y la prueba de red figura después de retirar el proveedor (`openspec/changes/local-prisma-revamp/apply-progress.md:7`, `:104`). Se ejecutaron los tests actuales y se revisaron sus aserciones. Los RED históricos y la red de seguridad previa por tarea quedan sin confirmar.
- **W3 residual · La ruta documental difiere de la tarea.** El ejemplo de STT se retiró. La tarea e.1 cita `NOTAS.md`, ausente de los archivos rastreados. Las notas están en `README.md:36` y `README.en.md:13`, como documenta `openspec/changes/local-prisma-revamp/apply-progress.md:138`.
- **W4 · La prueba de la cápsula depende de estilos y clases.** Comprueba alturas en píxeles y `signal-active` junto a resultados visibles por accesibilidad (`src/routes/Overlay.test.tsx:51`, `:109`).
- **W5 · Cobertura parcial de migración, duplicados y registro IPC.** El aviso usa un ajuste preparado (`src/features/models/ModelsScreen.test.tsx:59`), el duplicado se prueba en el validador (`src-tauri/src/vocabulary/validate.rs:118`), el rollback con otra colisión (`src-tauri/src/vocabulary/repo.rs:140`) y el registro de comandos se verificó estáticamente (`src-tauri/src/lib.rs:95`).
- **W6 · Los diagnósticos técnicos pueden seguir en inglés.** Los títulos, el reintento y las fases están localizados. El detalle original se muestra en arranque fallido, en la cápsula y en Inicio (`src/App.tsx:37`, `:53`, `src/routes/Overlay.tsx:88`, `:96`, `src/features/dictation/DictationScreen.tsx:60`). Antes de recibir los ajustes, el error de arranque usa el idioma del sistema mediante `auto` (`src/App.tsx:16`).

## SUGGESTION

- Una prueba del adaptador de inserción con foco y cursor variables permitiría comprobar el comportamiento de C7 sin depender del escritorio. Para el pulido, una respuesta controlada en loopback permitiría verificar conjuntamente el texto enviado, el resultado insertado y `polished`.

## Revisión de los hallazgos de la primera pasada

| ID | Resultado | Evidencia |
|---|---|---|
| C1 | Corregido para el título, el reintento y los estados de la interfaz | Bootstrap traduce título, timeout y botón (`src/App.tsx:27`, `:49`). Rust envía idioma guardado al iniciar o fallar, junto con fases y códigos (`src-tauri/src/commands.rs:328`, `:366`, `:393`, `:532`, `:804`, `:930`). La cápsula usa ese idioma y traduce los estados (`src/routes/Overlay.tsx:39`, `:62`). Pasan las pruebas ES/EN de arranque y cápsula, incluyendo `auto` y fallback (`src/app/App.test.tsx:22`, `src/routes/Overlay.test.tsx:26`, `:67`). Diagnóstico técnico en W6. |
| C2 | Aceptado, WARNING | Lectura en `src-tauri/src/bin/dictum-cli.rs:103`. La sonda transcribió un WAV local. |
| C3 | Corregido | Un rechazo devuelve el texto de entrada íntegro y cero unidades pulidas (`src-tauri/src/format.rs:1022`, `:1074`). El llamador entrega `fixed.text` a Ollama y usa el resultado completo para insertar y guardar `polished` (`src-tauri/src/commands.rs:537`, `:547`, `:564`, `:608`). Pasan las regresiones multisentencia por palabras omitidas y `Protected` y la de vocabulario corregido (`src-tauri/src/format.rs:1484`, `:1515`, `src-tauri/src/commands.rs:1237`). |
| C4 | Corregido | Lectura y escritura unifican ambos flags con OR (`src-tauri/src/store.rs:110`, `:237`, `:254`). Ajustes escribe ambos y el arranque de dictado los lee (`src/features/settings/SettingsScreen.tsx:66`, `src-tauri/src/commands.rs:290`). Pasa el test v2 con ambas discrepancias y ambos flags apagados, comprobando SQLite y `config.json` (`src-tauri/src/store.rs:577`). |
| C5 | Pendiente de escritorio por decisión del orquestador | D4 se conserva como UNTESTED. La ejecución del caso Live con editor estable también sigue pendiente. C7 se registra aparte por evidencia de código. |
| C6 | Corregido | El test HTTP loopback entrega bytes incorrectos a la descarga real y comprueba error, ausencia del parcial y estado sin instalar (`src-tauri/src/transcribe/native.rs:1143`, `:1182`). Pasa junto al test de reanudación y la prueba UI del error de verificación (`src-tauri/src/transcribe/native.rs:1198`, `src/features/models/ModelsScreen.test.tsx:34`). |
| W1 | Aceptado | Enlace voluntario de instalación de Ollama, documentado y cubierto por UI (`src/features/models/components/ModelsView.tsx:38`, `src/features/models/ModelsScreen.test.tsx:107`, `PRIVACY.md:17`). |
| W2 | Persiste | Se verificó el GREEN actual. D1.1 describe expresamente una prueba posterior al retiro (`openspec/changes/local-prisma-revamp/apply-progress.md:106`). |
| W3 | Ejemplo retirado | `git diff HEAD^1 HEAD` muestra la eliminación de `examples/providers/openai-compatible.json`. `git ls-tree` y la búsqueda en el árbol rastreado confirman su ausencia. Véase W3 residual. |
| W4 | Persiste | Siguen las aserciones visuales acopladas, con aserciones funcionales adicionales (`src/routes/Overlay.test.tsx:51`, `:109`). |
| W5 | Persiste | Las pruebas que pasan cubren partes de S3, V3 y D2, como indica la matriz. |

## Ejecución

| Comando o sonda | Resultado |
|---|---|
| `powershell -NoProfile -File D:\Proyectos\transcriptor-prueba\build-repo.ps1 -TestRust` | **96 aprobadas, 0 fallidas, 0 omitidas**. Salida 0. |
| `cargo test --locked --all-targets` con el entorno portátil | **98 aprobadas, 0 fallidas, 1 omitida**. Salida 0. 96 de biblioteca y 2 de CLI. Dos destinos binarios sin pruebas. La prueba optativa de inferencia requiere el conjunto de modelos y el WAV JFK (`src-tauri/tests/native_smoke.rs:14`). |
| `cargo clippy --locked --all-targets -- -D warnings` con el entorno portátil | Salida 0 y 0 diagnósticos de Clippy. El script de `sherpa-onnx-sys` informó la copia de DLL. |
| `npm test` | **44 aprobadas, 0 fallidas, 0 omitidas** en **9 archivos**. Salida 0. |
| `npx tsc --noEmit` | Salida 0 y 0 diagnósticos. |
| `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check` | Salida 0. |
| CLI con almacén aislado y WAV sintético PCM mono de 16 kHz | `models import whisper-base` verificó y activó pesos locales, salida 0. `transcribe` devolvió «The local dictation test is working today.», salida 0. `providers` y `keys` devolvieron «unrecognized subcommand», salida 2 en ambos casos. |
| Catálogo ES/EN mediante carga directa de TypeScript | **140 claves**, cada una con ES y EN no vacíos. Preferencia ausente y `auto` con `fr-FR` resolvieron a `es`. Los valores iniciales de Rust y del frontend son `es` (`src-tauri/src/store.rs:82`, `src/lib/defaults.ts:5`). Pasó también `src/shared/i18n/catalog.test.ts:17`. |

La configuración de `build-repo.ps1` se reutilizó en memoria para todos los destinos y Clippy. Frontend ejecutó 11 casos unitarios en 4 archivos y 33 de interfaz o integración con IPC simulado en 5 archivos. Rust ejecutó unidades puras, integración de componentes, SQLite, servidor HTTP local y dos pruebas de proceso CLI. La cobertura porcentual está fuera de la configuración de verificación (`openspec/config.yaml:16`). Las pruebas de captura, hotkey e inserción en Windows quedan en la lista manual.

## Evidencia Strict TDD

Las tablas de progreso identifican casos RED/GREEN, y los tests actuales asociados a las cinco correcciones pasaron. El contraste detectó importaciones ausentes usadas como RED, una prueba de red posterior al retiro y falta de evidencia histórica por tarea para confirmar la red de seguridad. La triangulación actual del matcher incluye reemplazo, no coincidencia, desactivación y una sola pasada con resultados diferentes (`src-tauri/src/vocabulary/matcher.rs:94`). El validador diferencia colisiones con tres códigos (`src-tauri/src/vocabulary/validate.rs:116`). Las pruebas nuevas de pulido comparan el texto completo y el estado entre aceptación, borrado y rechazo de un término. Las aserciones acopladas a CSS se registran en W4.

## Red y funciones retiradas

| Superficie | Evidencia |
|---|---|
| Descarga de modelos | 10 URLs de catálogo, 6 de Hugging Face y 4 de GitHub (`src-tauri/catalog/local-models.json:6`, `:186`). GET por reqwest a la URL del modelo, con redirecciones de distribución y verificación antes de activar (`src-tauri/src/transcribe/native.rs:222`, `:292`). |
| Ollama | `127.0.0.1:11434`. GET `/api/status` y `/api/tags`, POST `/api/show` y `/api/chat`. El cliente desactiva proxy y redirecciones y verifica nube desactivada y modelo local antes del envío (`src-tauri/src/live_cleanup.rs:11`, `:106`, `:138`, `:184`). |
| Tráfico por acción del usuario | Instalador de Ollama y rutas WAV elegidas, decisiones W1 y C2. |
| Desarrollo, IPC y pruebas | `localhost:1420` para desarrollo, `ipc.localhost` y `asset.localhost` del WebView, referencia de esquema Tauri, `ms-settings:` para permisos y servidores loopback en pruebas (`src-tauri/tauri.conf.json:2`, `:8`, `:46`, `src-tauri/src/commands.rs:917`, `src-tauri/src/transcribe/native.rs:1150`). |

Se repitieron búsquedas con `rg -ni` de URLs HTTP/HTTPS/WS/WSS, clientes, sockets, `fetch` y apertura de URLs en `src`, `src-tauri/src`, catálogo, capacidades y configuración Tauri. Las coincidencias ejecutables corresponden a las superficies de la tabla. La sonda CLI y las pruebas del endpoint legado complementan esta inspección. La revisión carece de una captura de tráfico durante el dictado de escritorio.

Se buscaron proveedores retirados, claves, keychain, formateo alojado, modo comando, sync, historial, snippets, tarifas, zero-retention y dependencias relacionadas. El registro IPC (`src-tauri/src/lib.rs:95`), `AppSettings` (`src-tauri/src/store.rs:61`) y la UI de Ajustes contienen la superficie local. Los restos aparecen como fixtures, comentarios de conservación, documentación histórica y nombres que también se usan en código nativo. La recuperación por batch en Live usa el motor local (`src-tauri/src/commands.rs:492`, `:519`). `git ls-tree` confirma que el ejemplo antiguo de configuración quedó retirado.

## Matriz de requisitos

Cada estado cubre el requisito completo. PASS exige evidencia ejecutada del comportamiento. PARTIAL indica verificación de solo una parte. FAIL identifica un defecto confirmado por código. UNTESTED indica que falta ejecutar el comportamiento del escenario. Las abreviaturas A, D, M, S y V corresponden a `app-shell-ui`, `local-dictation`, `local-models`, `settings-migration` y `vocabulary`.

| Requisito | Estado | Escenarios y evidencia adicional |
|---|---|---|
| A:9 · i18n ES/EN | PARTIAL | A1–A2. Estados traducidos, con diagnósticos técnicos y arranque antes de cargar ajustes según W6. |
| A:23 · Navegación y tema | PASS | A3. Las cuatro rutas y tema en `src/App.tsx:20`, `:58` y `src/shared/theme/tokens.css:1`. |
| A:32 · Inicio | PASS | A4–A5 y V17. Estado, modelo, diferencias y pulido se presentan en `src/features/dictation/components/DictationView.tsx:62`. |
| A:46 · Cápsula flotante | PASS | A6, más pruebas de procesamiento y resultado en `src/routes/Overlay.test.tsx:26`, `:76`. |
| A:55 · Pantalla de Vocabulario | PASS | A7–A8, edición, toggle y borrado en `src/features/vocabulary/VocabularyScreen.test.tsx:23`. |
| A:69 · Ajustes | PASS | A9. Micrófono, inserción, hotkey, Live, pulido, idioma y tema en `src/features/settings/SettingsScreen.tsx:37`. |
| A:78 · Onboarding | PASS | A10–A12. Entrada y persistencia de la preferencia comprobadas en capas. |
| D:9 · Solo proveedor local | PARTIAL | D1–D2. Red deducida por inspección y sonda de endpoint legado. Falta observar el dictado con modelo en escritorio. |
| D:23 · Hotkey e inserción | PARTIAL | D3–D4. Prosodia y ganancia cubiertas por Rust. Hold requiere escritorio. |
| D:37 · Pulido con Ollama | PARTIAL | D5–D6 y V16. Validador y fallback probados en piezas del flujo. Falta observar resultado e inserción con Ollama desde escritorio. |
| D:51 · Última dictación en memoria | PARTIAL | D7–D8. La actualización en memoria y la UI se prueban por separado. Falta emisión real por IPC. |
| D:65 · CLI local | PASS | D9–D10 dentro del alcance aceptado para rutas. |
| M:9 · Catálogo y estado | PASS | M1, más progreso, recarga y selección en `src/features/models/ModelsScreen.test.tsx:34`. |
| M:18 · Descarga e importación | PASS | M2–M3. Transporte de prueba, verificación, descarte y activación en Rust. |
| M:32 · Selección | PASS | M4. La misma prueba persiste un modelo instalado y descarta el ausente. |
| M:41 · Estado de Ollama | PASS | M5–M6. La UI cubre también modo local falso y desconocido (`src/features/models/ModelsScreen.test.tsx:117`). |
| S:9 · Esquema versionado | PASS | S1. Pruebas fijan esquema 2 y verifican escritura única. |
| S:18 · Usuario legacy en la nube | PARTIAL | S2–S5. Migración real y aviso UI por separado en S3. |
| S:43 · Sin reseteo silencioso | PASS | S6. Campos mal tipados, respaldo y error con archivos intactos en `src-tauri/src/store.rs:555`, `:623`. |
| S:52 · Datos no destructivos | PASS | S7. Historial, snippets y JSON preservados. |
| V:9 · Modelo de entrada y migración | PASS | V1–V2. Esquema y cascada confirmados en BD real. |
| V:24 · Validación y colisiones | PARTIAL | V3–V5. El error de duplicado y el rollback por otra colisión están probados por separado. |
| V:43 · Reemplazo determinista | PASS | V6–V12. El matcher comprueba texto, correcciones y offsets. |
| V:82 · Probar usa el mismo motor | PASS | V13. Paridad de texto y correcciones con vocabulario persistido. |
| V:91 · Integración en el pipeline | FAIL | V14–V16. C7 impide garantizar que se corrija el borrador al final cuando el foco o cursor cambia. |
| V:110 · Añadir desde última dictación | PASS | V17. Prellenado, corrección del error y guardado a través del mismo comando Rust. |

**26 requisitos** · 18 PASS · 7 PARTIAL · 1 FAIL · 0 UNTESTED.

## Matriz de escenarios

| ID y escenario | Estado | Código y prueba o brecha |
|---|---|---|
| A1 · Idioma del navegador | PASS | `src/App.tsx:58` usa el catálogo. La shell en inglés con `en-US` pasa en `src/app/App.test.tsx:54`. |
| A2 · Claves completas | PASS | `src/shared/i18n/catalog.test.ts:17` recorre ambas traducciones. La carga directa contó 140 claves. |
| A3 · Navegación | PASS | Sidebar y destino en `src/app/Sidebar.tsx:19`. Prueba de clic e ítem activo en `src/app/App.test.tsx:42`. |
| A4 · Con correcciones | PASS | `src/features/dictation/components/DictationView.tsx:64`. Crudo, final y corrección visibles en `src/features/dictation/DictationScreen.test.tsx:23`. |
| A5 · Vacío | PASS | El estado vacío y ausencia de acción pasan en `src/features/dictation/DictationScreen.test.tsx:19`. |
| A6 · Grabando | PASS | La cápsula conserva el parcial entre muestras en `src/routes/Overlay.tsx:39` y `src/routes/Overlay.test.tsx:45`. |
| A7 · Probar | PASS | Llama a IPC desde `src/features/vocabulary/VocabularyScreen.tsx:62`. `src/features/vocabulary/VocabularyScreen.test.tsx:75` comprueba la salida y las correcciones. |
| A8 · Error de colisión | PASS | Error localizado y diálogo abierto en `src/features/vocabulary/VocabularyScreen.test.tsx:52`. |
| A9 · Sin nube | PASS | `src/features/settings/SettingsScreen.tsx:37` y prueba `src/app/App.test.tsx:66`. |
| A10 · Primera ejecución | PASS | Default sin completar en `src-tauri/src/store.rs:84`. La prueba inicia en el asistente en `src/app/App.test.tsx:87`. |
| A11 · Completado | PASS | Gating en `src/App.tsx:56`. `src/app/App.test.tsx:159` comprueba reapertura con el flag guardado por el mock. |
| A12 · Finalizar | PASS | `src/features/onboarding/OnboardingScreen.tsx:112`. Selección, guardado, reintento y reapertura con IPC simulado en `src/app/App.test.tsx:110` y persistencia del almacén en `src-tauri/src/store.rs:254`. |
| D1 · Sin tráfico externo | PARTIAL | Inferencia y Ollama locales en `src-tauri/src/commands.rs:484`, `:537`, `:762`. `src-tauri/tests/cli.rs:4` cubre endpoint legado. Falta observación de red en escritorio con un modelo. |
| D2 · Funciones eliminadas | PARTIAL | `src-tauri/src/lib.rs:95` y las pruebas `src-tauri/src/store.rs:446` y `src/app/App.test.tsx:66`. Se verificó el registro IPC por inspección. |
| D3 · Hold con Live | PASS | Normalización en `src-tauri/src/store.rs:110` y prueba `:694`. UI ajusta toggle en `src/app/App.test.tsx:66`. |
| D4 · Hold sin Live | UNTESTED | `src-tauri/src/hotkey.rs:72` distingue pulsación y liberación. Las pruebas de Escape y doble pulsación no recorren ese flujo. |
| D5 · Ollama caído | PARTIAL | Fallback `src-tauri/src/commands.rs:539` y salida `:608`. Pasa finalización determinista en `src-tauri/src/format.rs:1545`. Falta inserción con servicio realmente caído. |
| D6 · Pulido correcto | PARTIAL | La aceptación pasa en `src-tauri/src/format.rs:1501`. `src-tauri/src/commands.rs:547`, `:564` y `:608` conectan la salida con inserción y estado. Falta la ejecución completa con Ollama. |
| D7 · Actualización | PARTIAL | `src-tauri/src/commands.rs:373`, `:425`, `:456`. Serialización en `:1348` y suscripción simulada en `src/features/dictation/DictationScreen.test.tsx:23`. Falta observar emisión real y retorno IPC. |
| D8 · Reinicio | PASS | Nuevo estado con mismo almacén y última dictación vacía en `src-tauri/src/commands.rs:1369`. |
| D9 · Transcribir WAV | PASS | `src-tauri/src/bin/dictum-cli.rs:103`, `:114`. Sonda fresca con Whisper Base y WAV local terminó con código 0. Rutas remotas elegidas por el usuario aceptadas como WARNING. |
| D10 · Comando retirado | PASS | `src-tauri/src/bin/dictum-cli.rs:23`. Las dos sondas por proceso rechazaron `providers` y `keys`. `src-tauri/tests/cli.rs:62` rechaza también el flag antiguo. |
| M1 · Listado | PASS | `src/features/models/components/ModelsView.tsx:59`. Prueba del estado y la descarga en `src/features/models/ModelsScreen.test.tsx:34`. |
| M2 · Hash inválido | PASS | `src-tauri/src/transcribe/native.rs:292` y prueba real con HTTP loopback `:1143`. UI muestra fallo de verificación en `src/features/models/ModelsScreen.test.tsx:34`. |
| M3 · Importar | PASS | `src-tauri/src/transcribe/native.rs:110`, `:158`, pruebas de carpetas reales `:1042`, formulario y recarga `src/features/models/ModelsScreen.test.tsx:67`. |
| M4 · Modelo no instalado | PASS | `src-tauri/src/model_commands.rs:27`. Prueba de rechazo con selección intacta en `:62`. |
| M5 · Sin servicio | PASS | Conversión de respuesta ausente `src-tauri/src/live_cleanup.rs:293`, instrucciones UI `src/features/models/ModelsScreen.test.tsx:107`. |
| M6 · Modelo ausente | PASS | Estado Rust `src-tauri/src/live_cleanup.rs:299`. Comando y reconsulta en `src/features/models/ModelsScreen.test.tsx:93`. |
| S1 · Persistencia | PASS | Migración y guardado en `src-tauri/src/store.rs:217`, `:239`. El trigger prueba que la segunda lectura no escribe (`:511`). |
| S2 · Configurado en la nube | PASS | `src-tauri/src/settings_migration.rs:7`, `:44`. Configuración real migrada en `src-tauri/src/store.rs:482` y gating de UI en A11. |
| S3 · Modelo local no instalado | PARTIAL | Respaldo local en `src-tauri/src/settings_migration.rs:44` y aviso que se puede cerrar en `src/features/models/ModelsScreen.test.tsx:59`. Falta el arranque de escritorio con el fixture. |
| S4 · Idioma francés | PASS | `src-tauri/src/settings_migration.rs:39` y aserción de `auto` en `src-tauri/src/store.rs:508`. |
| S5 · Pulido unificado | PASS | `src-tauri/src/store.rs:110`. Prueba v1 `:509` y prueba v2 de lectura/guardado `:577`. |
| S6 · Fixture legacy | PASS | `src-tauri/tests/fixtures/legacy-cloud-config.json:1`, comprobado en `src-tauri/src/store.rs:482`, `:507`. |
| S7 · Datos intactos | PASS | `src-tauri/src/store.rs:163`, `:529` y `:549` verifican filas, columnas y JSON conservados. |
| V1 · Migrar base existente | PASS | Migración `src-tauri/src/store.rs:160` y prueba de 3 filas, versión y reapertura `:344`. |
| V2 · Borrado en cascada | PASS | Restricción y borrado ejercitados en `src-tauri/src/store.rs:375`. |
| V3 · Término duplicado | PARTIAL | Código de error en `src-tauri/src/vocabulary/validate.rs:118` y transacción en `src-tauri/src/vocabulary/repo.rs:44`. Falta aserción de BD para ese error concreto. |
| V4 · Colisión de variante | PASS | `src-tauri/src/vocabulary/repo.rs:140` comprueba conflicto y datos preservados. |
| V5 · Variante igual a un término | PASS | Casos propio y ajeno en `src-tauri/src/vocabulary/validate.rs:119`. |
| V6 · Reemplazo básico | PASS | Matcher y resultado exacto en `src-tauri/src/vocabulary/matcher.rs:54`, `:95`. |
| V7 · Mayúsculas y acentos | PASS | `src-tauri/src/vocabulary/matcher.rs:96` prueba `TAURY` → `Taurí`. |
| V8 · Límites de palabra | PASS | `src-tauri/src/vocabulary/matcher.rs:97` conserva `cloudflare`. |
| V9 · Gana la más larga | PASS | Variantes competidoras y una corrección `src-tauri/src/vocabulary/matcher.rs:82`, `:95`. |
| V10 · Entrada deshabilitada | PASS | `src-tauri/src/vocabulary/matcher.rs:99` conserva texto y devuelve cero correcciones. |
| V11 · Sin variantes habilitadas en el texto | PASS | Texto intacto y lista vacía en `src-tauri/src/vocabulary/matcher.rs:99`, `:103`. |
| V12 · Una sola pasada | PASS | `src-tauri/src/vocabulary/matcher.rs:100` prueba `B C C` → `A B C` una vez. |
| V13 · Paridad probar/pipeline | PASS | `src-tauri/src/vocabulary/commands.rs:35` y `src-tauri/src/commands.rs:669` comparten `apply`. Pasa la comparación de texto y correcciones `:1237`. |
| V14 · Crudo preservado | PASS | `src-tauri/src/commands.rs:1274`, `:1348` comprueban la separación de crudo, corregido y final. |
| V15 · Live solo al final | FAIL | Anexado por prefijo en `src-tauri/src/commands.rs:707` y aplicación final en `:613`. C7 puede aplicar el resultado final en otro destino. Sigue pendiente ejercer el camino con foco estable. |
| V16 · Pulido no revierte | PARTIAL | `src-tauri/src/format.rs:1515` confirma rechazo por `Protected` y texto íntegro. `src-tauri/src/commands.rs:1237` cubre la entrada corregida. Falta observar el rechazo y la inserción por la misma sesión real de Ollama. |
| V17 · Añadir término desde Inicio | PASS | `src/features/dictation/DictationScreen.test.tsx:37` prueba prellenado, error y reintento. `src-tauri/src/vocabulary/repo.rs:106`, `:140` prueban escritura y rollback. |

**52 escenarios** · 42 PASS · 8 PARTIAL · 1 FAIL · 1 UNTESTED.

## Coherencia con diseño

| Decisión | Resultado |
|---|---|
| Motor de vocabulario compartido y SQLite | Implementado con `apply` único, validación Rust y transacción inmediata (`src-tauri/src/vocabulary/commands.rs:35`, `src-tauri/src/commands.rs:669`, `src-tauri/src/vocabulary/repo.rs:44`). |
| Dictado crudo, términos activos y corrección final | Texto crudo aparte y términos activos en el pipeline de transcripción y pulido (`src-tauri/src/commands.rs:482`, `:526`, `src-tauri/src/transcribe/native.rs:813`). El riesgo C7 afecta a la corrección final de Live sin pulido. |
| Migración tolerante y no destructiva | v2 elimina el campo de proveedor activo y preserva el efecto local. Se conservan onboarding y datos, con aviso de modelo en la UI (`src-tauri/src/settings_migration.rs:7`, `:36`, `src-tauri/src/store.rs:217`, `src/features/models/ModelsScreen.tsx:66`). |
| Ollama y descargas | Transporte y comprobaciones coinciden con las decisiones locales. La regresión de descarga corrupta ejecuta descarte y estado no instalado. |
| Prisma y retiro de funciones | Shell, catálogo, tokens e IPC compartido presentes. Quedan W3 y W6 como desvíos menores. |

## Lista manual de Windows

Usar un editor y documentos descartables para las pruebas de inserción. Los resultados quedan pendientes.

- [ ] **Hotkey hold, Live desactivado.** Seleccionar Mantener, guardar, dar foco al editor y mantener la combinación mientras se habla. Soltarla. Verificar inicio al pulsar, procesamiento al soltar y una sola inserción en el editor.
- [ ] **Corrección final Live.** Seleccionar Nemotron y confirmar que Live fuerza Alternar. Con pulido apagado, dictar una variante lo bastante despacio para ver los parciales anexados. Detener sin mover el cursor. Verificar una sola corrección final y ningún texto duplicado. Repetir en dos documentos descartables y cambiar de campo o mover el cursor tras un parcial. El segundo texto y el texto fuera del borrador deben quedar intactos. Caso C7.
- [ ] **Variante con dictado real.** Guardar `cloud code` → `Claude Code`. Probar con Parakeet, Whisper y Nemotron. Comparar el texto crudo de Inicio con «Probar» y verificar que el texto insertado conserva el canónico. Si el ASR ya reconoce el canónico, repetir con una variante que aparezca en el crudo. Verificar que desactivarla deja de aplicar la corrección.
- [ ] **Ollama, aceptación, caída y rechazo.** Con servicio local, modelo instalado y pulido activo, dictar una frase que el modelo pueda puntuar sin cambiar el contenido. Verificar texto insertado y marca de pulido. Repetir con el servicio detenido y comprobar que se inserta el texto corregido sin marca. En un entorno de prueba con respuesta controlada, devolver dos frases donde una elimine un término canónico activo. Debe insertarse el dictado corregido entero, sin conservar el pulido de la otra frase y con `polished=false`.
- [ ] **Importar carpeta de un modelo.** Desde Modelos importar una carpeta local válida de Parakeet o Nemotron. Verificar estado Instalado, selección y disponibilidad tras reiniciar. Repetir desde una copia incompleta y comprobar que el error no activa ese modelo ni altera el origen.
- [ ] **Actualización y red del escritorio.** Confirmar en Inicio que la última dictación aparece tras insertar y queda vacía tras reiniciar. Si se dispone de captura de conexiones de proceso, dictar con pulido apagado y encendido para verificar que solo el segundo caso contacta `127.0.0.1:11434` cuando está configurado.

## Addendum (orquestador)

- **C7 resuelto** en PR #26 (merge `89ec03e`). Se añadió `live_final_action` en `src-tauri/src/commands.rs`. La corrección final de Live solo se aplica si el control original sigue enfocado y no hay modificadores pulsados; si no, el texto corregido va al portapapeles. Test unitario `live_final_correction_only_types_into_the_original_unmodified_target`: 97 de Rust aprobadas, CI verde.
- Sin CRITICAL abiertos. Veredicto final: **PASS WITH WARNINGS** (W2–W6 aceptados como deuda menor; C2 y W1 aceptados por decisión del usuario/orquestador). Pruebas de escritorio pendientes según la lista manual.
