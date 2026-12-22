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
