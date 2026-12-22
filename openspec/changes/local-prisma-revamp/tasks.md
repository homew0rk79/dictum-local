# Tasks: local-prisma-revamp

## Review Workload Forecast

| Field | Value |
|-------|-------|
| Estimated changed lines | ~6,000 (additions ~3,000; deletions ~3,000 mostly in d1/d2) |
| 400-line budget risk | High |
| Chained PRs recommended | Yes |
| Suggested split | a1 → a2 → b0 → b1 → b2 → b3 → b4 → c → d1 → d2 → e |
| Delivery strategy | ask-on-risk |
| Chain strategy | pending |

Decision needed before apply: Yes
Chained PRs recommended: Yes
Chain strategy: pending
400-line budget risk: High

Slices over 400: d1 (~1,500, deletions; split or `size:exception`), d2 (~2,000, deletions; split or `size:exception`). a1 (~400) and b2/b4 (~400) sit at the limit.

## Reglas globales (todo agente)

- Fuente de verdad: `openspec/changes/local-prisma-revamp/{proposal,design}.md` y `specs/*/spec.md`. Decisiones cerradas: la ñ NO se pliega a n; el pulido migrado queda activo si `enabled` o `pasteAtEnd` era true.
- Strict TDD: por unidad, RED (test que falla) → GREEN → REFACTOR. Tests + código + docs en el mismo commit de trabajo. Conventional commits, sin atribución de IA.
- NO compilar/build. Rust: `powershell -File D:\Proyectos\transcriptor-prueba\build-repo.ps1 -TestRust`. Frontend: `npm test` (vitest).
- Una rama por slice; el orden de dependencias es obligatorio. Marcar `[x]` al terminar.

## a1 — `feat/vocab-engine` (base: main; ~400 líneas)

Archivos: `src-tauri/src/vocabulary/{mod,normalize,matcher,validate,repo}.rs`, `src-tauri/src/store.rs` (`connection` → `pub(crate)`, migración v1), `src-tauri/Cargo.toml` (+`unicode-normalization`). Tests: `-TestRust`.
- [x] a1.1 RED+GREEN `normalize.rs`: NFD, quitar `Mn`, minúsculas, conservar ñ. Spec: vocabulary "Mayúsculas y acentos".
- [x] a1.2 RED+GREEN `matcher.rs`: tokens alfanuméricos, separadores solo espacio/`-`, gana lo más largo, sin solapes, ignora desactivadas, devuelve `Applied` (offsets en bytes). Specs: "Reemplazo básico", "Límites de palabra", "Gana la más larga", "Entrada deshabilitada", "Sin variantes habilitadas en el texto", "Una sola pasada".
- [x] a1.3 RED+GREEN `validate.rs`: `VocabError` (serde `code`), límite 80 bytes, `<>=`/control, dedupe de variantes. Specs: "Término duplicado", "Colisión de variante", "Variante igual a un término".
- [x] a1.4 RED+GREEN migración `PRAGMA user_version` 0→1 en transacción: `enabled`, `note`, tabla `vocabulary_variant` (`norm UNIQUE`, cascada, índice). Test con `Store::in_directory`. Specs: "Migrar base existente", "Borrado en cascada".
- [x] a1.5 `repo.rs`: list/save (validación + transacción)/delete/toggle.
- Aceptación: todos los escenarios de `specs/vocabulary` salvo pipeline/"Probar"/"Añadir desde Inicio" pasan.

## a2 — `feat/vocab-pipeline` (base: a1; ~300)

Archivos: `vocabulary/commands.rs`, `src-tauri/src/lib.rs`, `commands.rs` (process_capture), `live_cleanup.rs`, `AppState`. Tests: `-TestRust`.
- [x] a2.1 Comandos `list_vocabulary`, `save_vocab_entry`, `delete_vocab_entry`, `toggle_vocab_entry`, `test_vocabulary` (misma `apply`). Spec: "Paridad probar/pipeline".
- [x] a2.2 Enganche tras `combine_transcript_parts`: `fixed` alimenta `live_cleanup::clean`, `finalize_without_model`, `live_update`, `spawn_live_cleanup`, salida batch; `raw` se conserva. Specs: "Crudo preservado", "Live solo al final", "Pulido no revierte".
- [x] a2.3 `last_dictation` en memoria + evento `last-dictation` + `get_last_dictation`. Specs local-dictation "Actualización", "Reinicio".
- [x] a2.4 `check_ollama(model)` (loopback, reutiliza `checked_model`) y `select_model(id)`. Specs local-models "Sin servicio", "Modelo ausente", "Modelo no instalado".

## b0 — `feat/ui-foundation` (base: a2; ~300)

Archivos: `src/shared/{ipc/invoke.ts,i18n/*,theme/{tokens,base}.css,ui/*}`, `src/app/{main.tsx,App.tsx,Shell,Sidebar}`. Tests: `npm test`.
- [x] b0.1 RED+GREEN i18n tipado (`catalog`, `t`, `auto`→es/en, fallback es). Specs app-shell-ui "Idioma del navegador", "Claves completas" (test de completitud es/en).
- [x] b0.2 `invoke.ts` envuelto con fallback `isTauri`; tokens Prisma (claro/oscuro/`[data-theme]`); Shell+Sidebar. Spec "Navegación".

## b1 — `feat/ui-home-capsule` (base: b0; ~350)

Archivos: `src/features/dictation/*`, `overlay.css`, `?window=overlay`. Tests: `npm test`.
- [x] b1.1 RED+GREEN Inicio (contenedor + presentacionales) con `last-dictation`. Specs "Con correcciones", "Vacío"; "Añadir término desde Inicio" (vocab).
- [x] b1.2 OverlayApp/cápsula transparente. Spec "Grabando".

## b2 — `feat/ui-vocabulary` (base: b1; ~400)

Archivos: `src/features/vocabulary/*`. Tests: `npm test`.
- [x] b2.1 RED+GREEN lista, edición, toggle, borrado; errores `VocabError` traducidos. Spec "Error de colisión".
- [x] b2.2 "Probar" llama siempre a `test_vocabulary` (sin matcher en TS). Spec "Probar".

## b3 — `feat/ui-models` (base: b2; ~300)

Archivos: `src/features/models/*`. Tests: `npm test`.
- [ ] b3.1 RED+GREEN catálogo/estado, descarga, importar, selección vía `select_model`; banner de modelo no instalado. Specs local-models "Listado", "Hash inválido", "Importar", "Modelo no instalado".
- [x] b3.2 Estado de Ollama con `check_ollama`, completado en b3b.

## b3b — `feat/ui-ollama-panel` (base: main después de b3)

- [x] b3b.1 Panel Prisma ES/EN. Detecta Ollama y el modo solo local, muestra el modelo de pulido configurado, permite copiar el comando de descarga y volver a comprobar. Specs local-models «Sin servicio» y «Modelo ausente».
- La importación de carpetas extraídas sigue pendiente en b3.1.

## b4 — `feat/ui-settings-onboarding` (base: b3; ~400)

Archivos: `src/features/{settings,onboarding}/*`, `App.tsx` (gating). Tests: `npm test`.
- [x] b4.1 RED+GREEN Ajustes sin opciones de nube. Spec "Sin nube".
- [x] b4.2 Onboarding: primera ejecución, completado no reaparece, finalizar. Specs "Primera ejecución", "Completado", "Finalizar".
- [x] b4.3 Borrar `src/routes/*`, `components/*`, `lib/{bridge,providers,i18n}` ya reemplazados.

## c — `feat/settings-migration` (base: b4; ~250)

Archivos: `src-tauri/src/settings_migration.rs`, `store.rs`, `tests/fixtures/legacy-cloud-config.json`. Tests: `-TestRust`.
- [x] c.1 RED+GREEN función pura: `settings_schema`<2 → offline, modelo válido/primer instalado/`whisper-base`, `realtime.model`→`nemotron-streaming`, `fr`→`auto`, pulido `enabled=pasteAtEnd=(a||b)`, conserva onboarding/setupVerified. Specs settings-migration "Configurado en la nube", "Modelo local no instalado", "Idioma francés", "Pulido unificado".
- [x] c.2 Parse tolerante (Value → fallback `config.json` → claves por separado; onboarding desde `Value`; persistir solo si éxito). Specs "Persistencia", "Fixture legacy", "Datos intactos".

## d1 — `chore/remove-cloud-stt` (base: c; ~1,500, dividir o `size:exception`)

Archivos: STT, proveedores, IPC, ajustes y `dictum-cli`. Live conserva una sola sesión Nemotron con prosodia. Tests: `-TestRust`, todos los destinos Rust y `npm test`.
- [x] d1.1 Quitar STT HTTP/WebSocket y verificar que se ignora el endpoint heredado (spec «Sin tráfico externo»).
- [x] d1.2 Retirar proveedores, catálogo, keychain, campos de nube y comandos asociados. Conservar la lectura de ajustes heredados.
- [x] d1.3 Retirar el formateador alojado, tono por app, modo comando, atajo y `last_inserted`. Verificar la salida batch con vocabulario y snippets.
- [x] d1.4 Limitar la CLI a `models list/download/import` y `transcribe <wav>` nativo. Podar las dependencias de STT y claves sin consumidores.

## d2 — `chore/remove-legacy` (base: d1; ~2,000, dividir o `size:exception`)

Archivos: `sync.rs`, `format.rs`, `store.rs` (historial/snippets/campos muertos, con tablas preservadas) y `Cargo.toml`. Tests: `-TestRust`.
- [x] d2.1 Retirar sync, historial, snippets y `expand_snippets`. Spec «Funciones eliminadas».
- [x] d2.3 Quitar las dependencias de sync que queden sin consumidores (`aes-gcm`, `argon2`, `rand`, `base64`, `url`).

## e — `docs/local-prisma-revamp` (base: d2; ~100)

- [ ] e.1 Actualizar README/NOTAS.md: vocabulario, solo local, migración. Sin tests de código.
