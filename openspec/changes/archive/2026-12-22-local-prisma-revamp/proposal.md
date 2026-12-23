# Propuesta: local-prisma-revamp

## Intención

Convertir dictum en una app 100 % local con la interfaz Prisma. Hoy la app arrastra nube, historial, snippets y modo comando que el usuario no usa. Además, el vocabulario no influye en Parakeet: solo Whisper usa `biasing`. El núcleo del cambio es un vocabulario que corrija de forma determinista.

## Alcance

### Incluido
- Vocabulario: término canónico, variantes "suena como", nota, habilitado, "probar" y "añadir término desde la última dictación" en Inicio.
- Motor Rust puro `vocabulary::apply`, usado por el pipeline y por "probar", sobre el texto final antes del pulido con Ollama.
- Migración del esquema con `PRAGMA user_version`: columnas `enabled` y `note`, y tabla `vocabulary_variant`.
- Frontend Prisma: carpetas por feature, i18n ES/EN (sin FR), tokens de diseño y pantallas Inicio, cápsula, Vocabulario, Modelos + Ollama, Ajustes y Onboarding.
- Migración de ajustes que fuerza el proveedor offline y un modelo local válido, sin volver a mostrar el onboarding.
- Eliminación de STT en la nube, proveedores, claves API, keychain, sync, historial, snippets, modo comando, tono por app, fallback, zero-retention y coste.
- `dictum-cli` reducido a comandos locales.
- README y PRIVACY actualizados.

### Fuera de alcance
- Hotwords de sherpa-onnx (spike aparte).
- Variantes en el prompt de Ollama (capa 2, más adelante).
- División mecánica de `commands.rs` (cambio posterior).
- Purga del Credential Manager.

## Decisiones (confirmar con usuario)
1. **No destructivo**: no se borran las tablas history/snippets ni los JSON de proveedores; simplemente se dejan de usar.
2. Se conserva `dictum-cli`, solo con comandos locales: models list/download/import y transcribe WAV.
3. Las variantes coinciden sin distinguir mayúsculas ni acentos y respetando límites de palabra; gana la más larga.
4. Orden de entrega: primero lo que se añade y al final lo que se borra, para que la app funcione tras cada slice:
   - (a) backend de vocabulario;
   - (b) base del frontend, luego Inicio + cápsula, Vocabulario, Modelos, y Ajustes + Onboarding;
   - (c) migración de ajustes;
   - (d) eliminaciones en el backend;
   - (e) documentación.

## Capacidades

### Nuevas
- `vocabulary`: entradas con variantes, validación de colisiones, reemplazo determinista, probar y añadir desde la última dictación.
- `local-dictation`: pipeline solo local (modos de hotkey, Live con Nemotron, pulido con Ollama, prosodia, ganancia de susurro, modo de inserción) y `last_dictation` en memoria.
- `local-models`: catálogo, descarga/importación, selección y estado de Ollama.
- `settings-migration`: esquema de ajustes v2, forzado offline, preservación del onboarding.
- `app-shell-ui`: shell Prisma, i18n ES/EN, Inicio, Ajustes, Onboarding y cápsula.

### Modificadas
Ninguna: `openspec/specs/` no tiene specs todavía.

## Enfoque
- Capa 1: reemplazo determinista sobre el texto final.
  - El texto crudo se conserva para la comparación.
  - Los términos canónicos se siguen enviando al prompt de Ollama, al check `Protected` y al prompt de Whisper.
- Live: los parciales siguen siendo solo de anexado; el reemplazo se aplica solo al texto final mediante `live_update`.
- El código nuevo vive fuera de `commands.rs`.

## Áreas afectadas

| Área | Impacto |
|---|---|
| `src-tauri/src/vocabulary.rs`, `store.rs` | Nuevo / Modificado |
| `src-tauri/src/commands.rs`, `format.rs`, `hotkey.rs` | Modificado |
| `src-tauri/src/transcribe/{generic,vendors,aws,realtime,live_vendors}.rs`, `keychain.rs`, `sync.rs` | Eliminado / reducido |
| `src-tauri/src/bin/dictum-cli.rs`, `Cargo.toml` | Modificado |
| `src/` (features, shared, i18n, styles) | Reescrito |
| `README*`, `PRIVACY.md`, `docs/provider-*` | Modificado / eliminado |

## Riesgos

| Riesgo | Prob. | Mitigación |
|---|---|---|
| Falsos positivos (p. ej. "cloud storage" → "Claude") | Media | Flag por entrada, correcciones visibles en Inicio, "probar" |
| Una migración de ajustes resetea el onboarding (`unwrap_or_default`) | Media | Test con un fixture legacy de un usuario configurado en la nube |
| Retecleo visible en Live | Media | Reemplazo solo al final; optimizar después |
| Slices de borrado > 400 líneas | Alta | Encadenar PRs o pedir `size:exception` |

## Plan de rollback
- La app diaria corre desde `D:\Proyectos\dictum-local-runtime`. Antes de desplegar cada slice se respalda el exe anterior, y si algo falla se restaura.
- Los datos no se borran (decisión 1): la migración solo añade columnas y una tabla, que el exe anterior ignora.
- Cada slice es un PR que se puede revertir con `git revert`.

## Criterios de éxito
- [ ] Una variante declarada se corrige con Parakeet, Nemotron y Whisper; "probar" da el mismo resultado que el pipeline.
- [ ] Un usuario legacy configurado en la nube arranca con un modelo local válido y sin onboarding.
- [ ] No queda tráfico de red salvo descargas de modelos y Ollama en loopback.
- [ ] La UI funciona en ES y EN y pasa `npm test` y `-TestRust` en cada slice.
