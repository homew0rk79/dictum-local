# Progreso de implementación de local-prisma-revamp

## a1 · `feat/vocab-engine`

Completadas a1.1–a1.4. Queda a1.5, CRUD de vocabulario, fuera del presupuesto de cambios de esta rama.

| Tarea | Base | RED | GREEN | Casos adicionales | REFACTOR |
| --- | --- | --- | --- | --- | --- |
| a1.1 `vocabulary/normalize.rs` | 110 aprobadas | `E0432`, faltaba `normalize` | 111 aprobadas | Ñ precompuesta y descompuesta, marcas `Mc` y `Me` preservadas | Sin cambios |
| a1.2 `vocabulary/matcher.rs` | 112 aprobadas | `E0432`, faltaban `Entry` y `apply` | 113 aprobadas | Límites, alternativa más larga, entradas desactivadas, offsets y una pasada | 113 aprobadas |
| a1.3 `vocabulary/validate.rs` | 113 aprobadas | `E0432`, faltaban `Draft`, `VocabError` y `validate` | 114 aprobadas | Códigos serializados, colisiones propias y ajenas, límite y deduplicación | 114 aprobadas |
| a1.4 `store.rs` | 111 aprobadas | `user_version` devolvió 0, 1 fallo | 112 aprobadas | Reapertura, tres filas conservadas, `norm` único y borrado en cascada | 112 aprobadas tras simplificar la prueba |

Para quitar solo marcas `Mn`, se usa `unicode-general-category` junto a `unicode-normalization`. La migración ejecuta el esquema existente y la actualización a v1 en una transacción inmediata.

### Decisión de alcance

- Se autorizó una pasada determinista sin prohibir solapes. Se conserva el texto sin variantes habilitadas, y las claves de los términos se reservan frente a todas las variantes. La prueba `B C C` → `A B C` verifica que la salida no vuelve a recorrerse.
- El escenario de acentos usa `Taurí`/`táury`. La validación rechaza `Taurí`/`tauri` por colisión con el término propio.

## a2 · feat/vocab-pipeline

| Tarea | Base | RED | GREEN | Casos adicionales | REFACTOR |
| --- | --- | --- | --- | --- | --- |
| a1.5 CRUD SQLite | 114 aprobadas | Faltaban las funciones del repositorio | 116 aprobadas | Metadatos legacy, variantes deduplicadas, toggle, cascada y edición rechazada sin cambios | Sin cambios |
| a2.1 Comandos Tauri | 116 aprobadas | Faltaba el adaptador de prueba | 118 aprobadas | Paridad con variantes guardadas y desactivadas | 118 aprobadas |
| a2.2 Dictado | 116 aprobadas | Faltaba la corrección del texto final | 118 aprobadas | Texto crudo preservado y salida de Ollama rechazada por Protected | 118 aprobadas |
| a2.3 Última dictación | 116 aprobadas | Faltaban el tipo y el estado | 118 aprobadas | Contrato serializado y estado vacío al recrear AppState | 118 aprobadas |

El evento last-dictation y el getter están disponibles para la ventana principal. La actualización final de Live y la entrega del evento se revisaron en código. Queda pendiente la comprobación en una sesión de escritorio.

a2.4 queda abierta para otro PR por el presupuesto de revisión. El sync heredado de d2 reemplaza el diccionario en las importaciones y puede borrar variantes locales.

## b0 · feat/ui-foundation

| Tarea | Base | RED | GREEN | REFACTOR |
| --- | --- | --- | --- | --- |
| b0.1 Catálogo ES/EN | 25 frontend, 118 Rust | Faltaba el catálogo y Rust rechazaba guardar `es` | 30 frontend, 119 Rust. Idioma automático, fallback, claves completas y persistencia de ES comprobados | Se comprueba la lectura de `fr` heredado como ES |
| b0.2 Shell, tema e IPC | 30 frontend | Faltaban el shell y el envoltorio IPC | 34 frontend. Navegación, destino activo, catálogo local y fallback IPC | Las pruebas pasan tras reutilizar el catálogo heredado |

El tema sigue a Windows. El selector persistente queda para b4. Las pantallas heredadas conservan el texto en inglés hasta su migración. Quedan por mover el bootstrap de `src/App.tsx` y los controles compartidos. La activación de modelos desde Modelos corresponde a b3.

## b1 · feat/ui-home-capsule

| Tarea | Base | RED | GREEN | REFACTOR |
| --- | --- | --- | --- | --- |
| b1.1 Inicio | 34 frontend | Faltaba Inicio. El guardado aún no actualizaba Vocabulario | 2 pruebas nuevas. Vacío, evento, crudo y final, copiado, colisión y guardado | La selección se lee del texto crudo al abrir el diálogo. Pruebas y tipos aprobados |
| b1.2 Cápsula | 36 frontend, 119 Rust | Faltaban los parciales y el estado de pulido confirmado | Parcial conservado entre muestras, pulido confirmado y error. 37 frontend, 119 Rust | El punto de entrada abre la cápsula sin montar el shell |

La cápsula usa el idioma automático y conserva los mensajes de diagnóstico del backend. Queda la revisión visual en WebView2.

## b2 · feat/ui-vocabulary

| Tarea | Base | RED | GREEN | Casos adicionales | REFACTOR |
| --- | --- | --- | --- | --- | --- |
| b2.1 Vocabulario | 37 frontend | Faltaban la pantalla y la búsqueda en el destino de la barra lateral | Lista, búsqueda, alta, edición, toggle y borrado verificados vía IPC simulado | Colisión ES y variante igual a un término EN conservan el borrador | Se retira Dictionary y se conserva la ruta de vista previa |
| b2.2 Probar | 40 frontend | Faltaba el campo de texto crudo | `test_vocabulary` recibe el texto y se muestra la corrección de Rust | Segunda frase sin correcciones | El resultado se limpia al editar la frase o cambiar el vocabulario |
| Extra · puntuación en variantes | 119 Rust de b1 | Rust aceptaba `next.js` como variante y la UI mostraba un error genérico | 119 Rust y 42 frontend | Rechazo de punto y barra, y aceptación de un canónico con punto y una variante con marca combinante, guion y número | Sin cambios |

`npx tsc --noEmit` pasó. Queda la revisión visual en WebView2.


## b3 · feat/ui-models

| Tarea | Base | RED | GREEN | REFACTOR |
| --- | --- | --- | --- | --- |
| a2.4 Selección y Ollama | 119 Rust | Faltaban la selección persistente y el diagnóstico | 121 Rust. Guarda ASR y Live, rechaza modelos ausentes y distingue Ollama apagado, modelo ausente y modelo local instalado | Los dos comandos conservan 121 pruebas aprobadas |
| b3.1 Catálogo Prisma | 42 frontend | Faltaban el indicador de modelo en uso y los controles de la pantalla Prisma | 44 frontend. Listado, aviso, progreso, error de verificación, importación de paquete y selección | Se reutilizan los comandos del catálogo y el lector de progreso existentes |

La importación existente recibe el paquete original y verifica su SHA-256. La importación de carpetas extraídas sigue pendiente. El panel de Ollama de b3.2 queda fuera de este PR por el presupuesto de revisión.

## b3b · feat/ui-ollama-panel

| Tarea | Base | RED | GREEN | Casos adicionales | REFACTOR |
| --- | --- | --- | --- | --- | --- |
| b3b.1 Estado de Ollama en Modelos | 7 pruebas de Modelos e i18n | Faltaba el comando de descarga. Luego faltaban los avisos de conexión, modo local y errores | 12 aprobadas en Modelos e i18n con IPC simulado | Inicio e instalación en ES, nube activa o sin confirmar, modelo inválido y reintento tras error | Se aisló el estado de copiado por consulta. 49 pruebas de frontend y `npx tsc --noEmit` aprobados |

El panel usa el resultado de `check_ollama` y el modelo de `settings.liveCleanup.model`. Las instrucciones de modo solo local siguen la [documentación de Ollama](https://docs.ollama.com/faq#how-do-i-disable-ollamas-cloud-features). Quedan pendientes la revisión visual en WebView2 y la importación de carpetas extraídas de b3.1.

## b4 · feat/ui-settings-onboarding

| Tarea | Base | RED | GREEN | Casos adicionales | REFACTOR |
| --- | --- | --- | --- | --- | --- |
| b4.1 Ajustes | 49 pruebas de frontend | Faltaba el control Prisma de micrófono y se podía activar Live sin Nemotron | Ajustes locales, idioma y tema persistidos, Live convierte mantener en alternar | Live avisa y sigue apagado si falta Nemotron | Se comparten los campos de micrófono e idioma con el asistente |
| b4.2 Onboarding | Ajustes y navegación aprobados | La vista previa omitía el asistente y el flujo heredado dependía de un proveedor | Primera ejecución, micrófono, descarga y selección, Ollama opcional, dictado de prueba y reapertura en Inicio | Un fallo al guardar conserva el asistente y permite reintentar | Se reutilizan el catálogo, el progreso de descarga y el diagnóstico de Ollama |
| b4.3 Limpieza | 19 pruebas de integración y regresión previas al borrado | Limpieza estructural con pruebas de regresión como base | 36 pruebas de frontend aprobadas tras retirar las rutas y sus pruebas obsoletas | La cápsula y los destinos Prisma existentes siguen cubiertos | Los IPC activos usan los módulos de cada feature |

Pasaron `npm test`, `npx tsc --noEmit` y `git diff --check`. El tema persiste en el almacenamiento del WebView y el idioma se guarda mediante `save_settings`. El dictado de prueba reutiliza la captura de escritorio. Queda pendiente verificar micrófono, atajos, inicio con Windows y dictado en WebView2 real.

## c · feat/settings-migration

| Tarea | Base | RED | GREEN | Casos adicionales | REFACTOR |
| --- | --- | --- | --- | --- | --- |
| c.1 Migración offline | 121 Rust y 36 frontend | Conservaba OpenRouter y el aviso no se podía cerrar | Ajustes v2, proveedor local y aviso descartable | Parakeet preferido, otro instalado, selección local válida y `whisper-base` sin instalación. Pulido probado en ambas direcciones y apagado | 126 Rust y 36 frontend aprobadas |
| c.2 Lectura y persistencia | 121 Rust | Un campo mal tipado reiniciaba el onboarding | Conserva onboarding, datos y ajustes válidos. La segunda lectura omite la escritura | JSON truncado recuperado desde `config.json` y error con datos intactos si falta el respaldo | 126 Rust aprobadas |
| Extra · Inicio con Windows | 121 Rust | Faltaba el selector del comando | El iniciador portátil se registra de forma literal | Variable ausente o vacía conserva el ejecutable entre comillas y `--hidden` | 126 Rust aprobadas |

La migración guarda v2 en SQLite y conserva `config.json` como respaldo. Pasa francés a `auto` según la especificación, retira el proveedor de respaldo para transcripción y conserva la inferencia de verificación de las versiones que omitían `setupVerified`. Pasaron `npx tsc --noEmit` y `git diff --check`. Las pruebas de inicio con Windows ejecutan el selector puro.

## d1 · `chore/remove-cloud-stt`

Parte 9/11 con `size:exception`. Se adelantó desde d2 el retiro del formateador alojado y el modo comando porque ambos dependían del catálogo y el keychain. La CLI pasó a los motores nativos en el mismo cambio. El evaluador detecta si un ejecutable antiguo requiere `--provider offline`.

| Tarea | RED | GREEN | REFACTOR |
| --- | --- | --- | --- |
| d1.1 STT y Live nativos | La fixture seguía exponiendo ajustes de nube. La prueba de red de la CLI se ejecutó después del retiro | La CLI ignora el endpoint heredado. La sesión Nemotron y las pruebas de prosodia compilan y pasan sus comprobaciones automáticas | Una sesión nativa con parciales, final y recuperación por batch local |
| d1.2 Ajustes e IPC | La fixture conservaba `formatting` tras la lectura | Los ajustes v1 y v2 conservan el onboarding, el atajo de dictado y los modelos locales. Se conservan los archivos de proveedor del usuario | Se ignoran las claves retiradas mediante deserialización |
| d1.3 Formato y modo comando | La prueba de batch falló al faltar `batch_text` | Batch inserta texto corregido y expande snippets. Se mantienen el final de Live y el pulido de Ollama | Batch usa la misma corrección que Live y Ollama |
| d1.4 CLI y dependencias | La prueba anterior esperaba tráfico HTTP para transcribir | La CLI rechaza `--endpoint` y exige un modelo local | Se retiraron `async-trait`, `crc32fast`, `hmac`, `keyring`, `tokio-tungstenite` y `reqwest/multipart` |

Pasaron 99 pruebas de Rust y 2 de integración de la CLI, 36 pruebas de frontend, `npx tsc --noEmit` y `git diff --check`. En Windows se seleccionó `rc.exe` para los recursos Tauri al ejecutar el script portátil. La prueba de inferencia con audio real compiló y quedó omitida porque requiere los modelos fijados y un WAV. Sync, historial y snippets siguen en d2. No se tocó el runtime diario ni el almacén de credenciales de Windows.

## d2 ? chore/remove-legacy

Parte 10/11 con size:exception. Se retiraron la sincronizaci?n cifrada, historial, snippets y coste de los ajustes, comandos y flujo de dictado. Batch inserta el texto corregido por vocabulario. La ?ltima dictaci?n vive en memoria. El inicio, el guardado de ajustes y la captura dejan de acceder a las tablas existentes de historial y snippets. SQLite conserva las tablas, sus filas y su esquema. Tambi?n se conservan los archivos de usuario y el diccionario.

| Tarea | Base | RED | GREEN | Casos adicionales | REFACTOR |
| --- | --- | --- | --- | --- | --- |
| d2.1 Batch, SQLite y ajustes | 99 Rust y 36 frontend | Batch expand?a una frase de la fixture y los ajustes Rust y TS segu?an exponiendo history | Batch entrega el texto corregido al adaptador de inserci?n. Las filas de historial quedan intactas y se conserva el onboarding con ajustes v1 y v2 | Cancelaci?n antes de insertar, tabla heredada sin columnas a?adidas y recuperaci?n desde config.json | Se retir? el purgado de inicio, guardado y dictado, junto con los campos usados solo por historial. Pasaron 93 Rust y 36 frontend |
| d2.3 Dependencias | Cinco dependencias directas exclusivas de sync | Los cinco usos directos estaban en sync.rs | Cargo regener? el lockfile con el toolchain port?til. Pasaron todos los destinos Rust | Cambio estructural del manifiesto. La verificaci?n usa el lockfile en modo --locked | Tauri y reqwest resuelven sus dependencias transitivas |

Se retiraron aes-gcm, argon2, rand, base64 y url como dependencias directas. Pasaron 93 pruebas de biblioteca, 2 de integraci?n CLI, 36 de frontend, la comprobaci?n de tipos, cargo fmt y git diff --check. La prueba nativa con audio real compil? y qued? omitida porque requiere los modelos fijados y un WAV. Sigue pendiente la documentaci?n de e.1 y la importaci?n de carpetas extra?das de b3.1.

## b3.1 · `feat/model-folder-import`

| Tarea | Base | RED | GREEN | REFACTOR |
| --- | --- | --- | --- | --- |
| b3.1 Importación desde disco | 93 Rust y 36 frontend | Rust devolvía un error del sistema ante una ruta inexistente y creaba el destino dentro de una fuente solapada. ES/EN carecían del campo y los mensajes para carpetas. | 95 Rust y 38 frontend. Carpeta válida, incompleta, vacía, inexistente y solapada, hash de Whisper, reintento y estado instalado en ES/EN. | El instalador de paquetes verificados se comparte con la descarga una vez completa. El importador usa un directorio temporal propio y conserva los archivos de origen y la descarga parcial. |

La pantalla reutiliza el campo de ruta para aceptar el archivo original o la carpeta que contiene directamente los archivos del modelo seleccionado. Para carpetas ONNX se comprueban los nombres del catálogo y que los archivos requeridos tengan contenido, incluidos los tres archivos del tokenizador Qwen. El catálogo fija el SHA-256 del paquete original y carece de hashes por archivo extraído. Los archivos Whisper conservan la comprobación de tamaño y hash.

La importación copia solo desde una unidad local y rechaza enlaces, uniones de Windows y archivos que requieren descarga. Publica la carpeta administrada después de la copia. Las pruebas usan archivos de muestra e IPC simulado. Queda pendiente probar con modelos reales en WebView2.

Pasaron `npx tsc --noEmit`, `cargo check --locked --all-targets`, Clippy, el chequeo de formato y `git diff --check`.

## e · `docs/local-prisma-revamp`

Completada e.1. Los README, la política de privacidad y la guía de modelos describen Prisma, el dictado local, el vocabulario, Live, Ollama opcional, la instalación, la compilación en Windows y la migración. Los documentos de proveedores se identifican como archivos históricos del proyecto original. Las notas de migración quedan en el README, ya que el repositorio carece de `NOTAS.md`.

Los pasos se contrastaron con `origin/main` en `80b6d80`. La última publicación consultada, v1.1.0, precede a Prisma. Con la configuración predeterminada, el pulido inserta el texto al terminar aunque Live esté activo. La revisión fue documental y no incluyó compilación ni pruebas de escritorio.

## fix (verify)

Base de la revisión en `5ecb009`. Pasaron 95 pruebas de Rust y 38 de frontend antes de los cambios.

| Hallazgo | RED | GREEN | Refactor |
| --- | --- | --- | --- |
| C1 · Idioma | Fallaron el arranque en ES, las etiquetas en la cápsula y el título del error. La regresión de Live detectó el aviso ausente. | `App.test.tsx` comprueba error y reintento en ES/EN. `Overlay.test.tsx` cubre ES/EN guardados, modo automático, fallback a ES, fases, portapapeles, Live y detalle del error. | Se reutilizan los códigos de fase y el catálogo. El idioma guardado viaja en el evento de inicio y en el de error del comando. |
| C3 · Rechazo completo | La salida anterior conservaba cambios de Ollama en unidades contiguas al rechazo. | Las pruebas de `format.rs` y `commands.rs` verifican texto corregido íntegro y cero unidades pulidas ante cambios de términos, omisiones o salida inválida. Las pruebas de aceptación siguen pasando. | La validación devuelve el dictado corregido al primer rechazo. |
| C4 · Interruptor único | El fixture v2 devolvía `(true, false)`. | `normalizes_v2_polish_flags_on_read_and_save` comprueba ambas discrepancias, el estado apagado y el guardado normalizado en SQLite y `config.json`. | La lectura y el guardado comparten la normalización. |
| C6 · Paquete corrupto | Al retirar temporalmente el borrado, la prueba falló por el archivo parcial residual. | `corrupt_download_discards_partial_and_leaves_model_uninstalled` verifica el error, la eliminación del parcial y el estado sin instalar con HTTP en loopback. | Se restauró el borrado existente. El caso de descarga reanudada válida también pasa. |
| W3 · Ejemplo obsoleto | La comprobación de existencia encontró el archivo. | La comprobación de ruta y la búsqueda en archivos rastreados confirmaron que se retiraron el ejemplo y su referencia. | Comprobación estructural. |

Pasaron 96 pruebas de biblioteca, 98 en todos los destinos de Rust y 44 de frontend. También pasaron Clippy con advertencias denegadas, `cargo fmt --check`, `npx tsc --noEmit` y `git diff --check`. La prueba nativa con audio real quedó omitida porque requiere los modelos fijados y un WAV.
