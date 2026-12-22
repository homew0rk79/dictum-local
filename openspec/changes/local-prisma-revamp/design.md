# Diseño: local-prisma-revamp

## Enfoque técnico

Primero se añade y al final se borra. El vocabulario es un módulo Rust con tres capas: dominio puro, repo SQLite y adaptadores Tauri. Se engancha una sola vez, justo después de `combine_transcript_parts`, y desde ahí alimenta las tres salidas de `process_capture`. El frontend se reescribe por features sobre una base común (i18n tipado, tokens Prisma, `invoke` envuelto). Al final se elimina la nube.

## Decisiones de arquitectura

| Decisión | Alternativas | Por qué |
|---|---|---|
| `src-tauri/src/vocabulary/{mod,normalize,matcher,validate,repo,commands}.rs` | Meterlo en `commands.rs` o en `store.rs` | El dominio se puede testear sin Tauri ni BD y `commands.rs` no crece |
| Plegado: NFD, quitar marcas `Mn` y minúsculas, **conservando la ñ**. Crate `unicode-normalization` | Tabla manual; no plegar | Es determinista y ocupa poco. "año"≠"ano" |
| Coincidencia por secuencia de tokens alfanuméricos. Dentro de un match solo se aceptan espacios o `-` como separadores. Gana lo más largo (en tokens y luego en caracteres), de izquierda a derecha y sin solapes | Regex por variante | Respeta los límites de palabra y no cruza una frase ("cloud. Code" no coincide) |
| Colisiones validadas en Rust dentro de una transacción. `norm` es `UNIQUE` en la BD | Validar solo en TS | Una sola fuente de verdad (NOTAS.md) |
| El matcher se compila en cada dictado, leyendo las entradas activas | Caché en `AppState` | Cuesta menos de 1 ms y no hace falta invalidar nada |
| `apply` se ejecuta sobre el texto final **antes** de Ollama. `raw` se conserva | Aplicarlo después del pulido | El pulido ya ve el canónico y el check `Protected` lo protege |
| Live: solo se reemplaza el texto final (`live_update`) | Reemplazar en cada parcial | `append_realtime_text` exige extender un prefijo |
| `last_dictation` en memoria y emitido como evento `last-dictation` | Persistirlo | Es privado y el historial desaparece |
| Errores tipados `VocabError` (serde `code`) | `String` | El frontend los traduce con i18n |
| Migración de BD con `PRAGMA user_version` 0→1 en una transacción | Más `table_info` sueltos | Versionado explícito, no destructivo |
| `settings_migration.rs` puro y parse tolerante | `unwrap_or_default` | Hoy, un fallo de parseo resetea el onboarding |
| `commands.rs` no se divide en este cambio | Dividirlo ya | Presupuesto de 400 líneas |

## Backend: vocabulario

```rust
pub struct Entry { id: i64, term: String, variants: Vec<String>, note: String, enabled: bool, source: String, created_at: i64 }
pub struct Draft { id: Option<i64>, term: String, variants: Vec<String>, note: String, enabled: bool }
pub struct Applied { from: String, to: String, start: usize, end: usize } // offsets en bytes sobre el texto de entrada
pub struct Outcome { text: String, applied: Vec<Applied> }
pub fn apply(text: &str, entries: &[Entry]) -> Outcome;            // ignora las desactivadas
pub fn validate(d: &Draft, others: &[Entry]) -> Result<Draft, VocabError>;
#[serde(tag = "code")] enum VocabError { EmptyTerm, TooLong, InvalidChars, DuplicateTerm{other}, VariantIsTerm{variant, other}, VariantTaken{variant, other} }
```

- **Validación:** el término y las variantes ocupan como mucho 80 bytes, empiezan y terminan en un carácter alfanumérico y no contienen `<>=` ni caracteres de control. Las variantes repetidas dentro de una misma entrada se deduplican.
- **Colisiones:** una variante no puede tener la misma clave que ningún término (incluido el propio) ni que una variante de otra entrada. La clave unifica espacios y guiones además del plegado Unicode.
- **Una pasada:** `apply` es determinista y conserva el texto si no contiene variantes activas. Solo examina el texto de entrada. Con `A B` como término y `B C` como variante, `B C C` produce `A B C`, aunque una nueva llamada podría corregir el sufijo.
- **Migración v1:**
  - `ALTER dictionary ADD enabled INTEGER NOT NULL DEFAULT 1`.
  - `ALTER dictionary ADD note TEXT NOT NULL DEFAULT ''`.
  - `CREATE TABLE vocabulary_variant(id INTEGER PRIMARY KEY, term_id INTEGER NOT NULL REFERENCES dictionary(id) ON DELETE CASCADE, variant TEXT NOT NULL, norm TEXT NOT NULL UNIQUE)` y un índice sobre `term_id`.
  - `foreign_keys=ON` ya está activo en `connection()`. `Store::connection` pasa a ser `pub(crate)`.
- **Comandos** (registrados en `lib.rs`):
  - `list_vocabulary`, `save_vocab_entry(draft)->Entry`, `delete_vocab_entry(id)`, `toggle_vocab_entry(id, enabled)`.
  - `test_vocabulary(text)->Outcome`: usa la misma `apply` y las mismas entradas.
  - `get_last_dictation()->Option<LastDictation{raw, corrected, final_text, applied, polished, inserted, at}>`.
  - `check_ollama(model)->{reachable, model_present, models}`: reutiliza `checked_model`, solo loopback.
  - `select_model(id)->AppSettings`: sustituye a `validate_api_key("offline")`.
- **Enganche:**
  - Tras `let raw = combine_transcript_parts(..)` se calcula `let fixed = vocabulary::apply(&raw, &entries)`.
  - `fixed.text` sustituye a `raw` en `live_cleanup::clean`, `finalize_without_model`, `live_update`, `spawn_live_cleanup` y en la salida batch.
  - `dictionary` (canónicos activos) sigue llegando a `biasing`, al prompt de Ollama y al check `Protected`. `get_live_cleanup` usa también solo las entradas activas.

```mermaid
sequenceDiagram
  participant H as Hotkey
  participant P as process_capture
  participant ASR as native (Parakeet/Nemotron/Whisper)
  participant V as vocabulary::apply
  participant O as live_cleanup (Ollama 127.0.0.1)
  participant I as inject
  participant UI as Inicio
  H->>P: stop
  P->>ASR: chunks o final Live (biasing=canónicos)
  ASR-->>P: raw
  P->>V: apply(raw, activas)
  V-->>P: fixed + applied
  alt pulido
    P->>O: clean(fixed, canónicos)
    O-->>P: texto (Protected)
  end
  P->>I: type / live_update(draft, final)
  P->>UI: emit last-dictation {raw, fixed, final, applied}
```

## Migración de ajustes

- Se añade `settings_schema: u32` (serde default 0). Si es menor que 2, se aplican estos cambios:
  - `provider` y `realtime.provider` pasan a `"offline"`.
  - Si `model` no está en el catálogo local, se toma el primer modelo instalado según la preferencia (`parakeet-v3`, …). Si no hay ninguno, `whisper-base`.
  - Si `realtime.model` no es válido, pasa a `nemotron-streaming`.
  - `uiLanguage` `fr` pasa a `auto`. Los valores válidos son `auto|es|en`.
  - Pulido: `enabled = pasteAtEnd = (enabled || pasteAtEnd)`.
  - `onboardingComplete` y `setupVerified` se conservan tal cual.
- **Parse tolerante:**
  1. Se parsea primero a `Value`. Si el JSON de SQLite no es válido, se usa `config.json`.
  2. Si el struct falla, se descartan solo las claves de primer nivel que fallen al deserializarse por separado.
  3. `onboardingComplete` se lee directamente del `Value`.
  4. El resultado se persiste solo si la migración tuvo éxito.
- La UI detecta un modelo no instalado y muestra un banner en Modelos, sin volver a lanzar el onboarding.

## Frontend

```
src/app/        main.tsx (?window=overlay → OverlayApp), App.tsx (bootstrap + gating onboarding), Shell, Sidebar
src/shared/     ipc/invoke.ts (invoke/listen + isTauri fallback), i18n/{catalog.ts, I18nProvider, useT}, ui/*, theme/{tokens.css, base.css}
src/features/{dictation,vocabulary,models,settings,onboarding}/
                api.ts · types.ts · XScreen.tsx (contenedor) · components/* (presentacionales) · *.test.tsx
```

- **i18n:** `catalog = {'vocab.title': {es, en}, …} as const`, con `t(key: Key, vars?)`. El idioma `auto` resuelve a `es` si `navigator.language` empieza por `es`, a `en` si empieza por `en`, y a `es` en cualquier otro caso.
- **Tokens:** solo la variante Prisma. Se portan desde `styles.css` del prototipo a `:root` (claro), `@media (prefers-color-scheme: dark)` y `[data-theme]`. El overlay tiene su propio `overlay.css` con fondo transparente.
- **Contenedores:** solo ellos llaman a `api.ts`. Los presentacionales reciben props y callbacks.
- **"Probar"** llama siempre a `test_vocabulary`. No hay un matcher en TS.

## Plan de eliminación

| Elemento | Acción |
|---|---|
| `transcribe/{generic,vendors,aws}.rs`, `keychain.rs`, `sync.rs`, `catalog/providers.json` | Borrar |
| `realtime.rs` | Se reduce a los tipos `RealtimeSession/Event` |
| `live_vendors.rs` | Se queda solo con `native()` y los helpers de prosodia |
| `run_realtime` | Una sola sesión nativa, sin reconexión a la nube |
| `store.rs` | Se quitan los providers, el historial, los snippets y los campos de ajustes muertos. **Las tablas history/snippets se mantienen** y simplemente dejan de usarse |
| `format.rs` | Se borran `format_text`, `build_system_prompt`, `infer_tone`, `FormatIntent` y `expand_snippets` |
| `hotkey.rs`, `AppState` | Se quitan el modo comando y `last_inserted` |
| `Cargo.toml` | Fuera tokio-tungstenite, hmac, crc32fast, aes-gcm, argon2, keyring, rand y base64 (verificar), url (verificar) y el feature `multipart` de reqwest |
| `dictum-cli` y `tests/cli.rs` | Solo `models list/download/import` y `transcribe <wav>` mediante `NativeProvider` |
| `src/routes/*`, `components/*`, `lib/{bridge,providers,i18n}` | Se borran a medida que cada slice los reemplaza |

## Estrategia de tests

| Capa | Qué se prueba | Cómo |
|---|---|---|
| Dominio | Plegado, límites de palabra, gana lo más largo, separadores, idempotencia, entradas desactivadas y colisiones | Tests unitarios table-driven (`-TestRust`) |
| Repo/migración | BD v0 con filas → v1, cascada al borrar, `UNIQUE norm` | `Store::in_directory` sobre un directorio temporal |
| Ajustes | Fixture `legacy-cloud-config.json`: llega offline, con modelo válido y sin onboarding | Función pura más fixture |
| Frontend | Completitud del catálogo, presentacionales y contenedores con `api.ts` mockeado | Vitest + Testing Library, `vi.mock` |

## Orden de slices y PRs

1. **a1:** dominio, migración v1 y repo (unas 400 líneas).
2. **a2:** comandos, enganche al pipeline, `last_dictation`, `check_ollama` y `select_model` (unas 300).
3. **b0:** base del frontend.
4. **b1:** Inicio y cápsula.
5. **b2:** Vocabulario.
6. **b3:** Modelos.
7. **b4:** Ajustes y Onboarding.
8. **c:** migración de ajustes.
9. **d1:** STT en la nube, proveedores y keychain (necesita `size:exception` o dividirse).
10. **d2:** sync, historial, snippets, modo comando, formato en la nube, dependencias y CLI.
11. **e:** documentación.

## Preguntas abiertas

- [ ] ¿Se confirma que la ñ se conserva al plegar acentos?
- [ ] ¿Se confirma que el pulido migrado queda activo si lo estaba `enabled` o `pasteAtEnd`?
