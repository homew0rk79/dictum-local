# Progreso de implementación de local-prisma-revamp

## a1 · `feat/vocab-engine`

Completadas a1.1 y a1.4. Pendientes a1.2, a1.3 y a1.5 mientras se resuelve el contrato del matcher.

| Tarea | Base | RED | GREEN | Casos adicionales | REFACTOR |
| --- | --- | --- | --- | --- | --- |
| a1.1 `vocabulary/normalize.rs` | 110 aprobadas | `E0432`, faltaba `normalize` | 111 aprobadas | Ñ precompuesta y descompuesta, marcas `Mc` y `Me` preservadas | Sin cambios |
| a1.4 `store.rs` | 111 aprobadas | `user_version` devolvió 0, 1 fallo | 112 aprobadas | Reapertura, tres filas conservadas, `norm` único y borrado en cascada | 112 aprobadas tras simplificar la prueba |

Para quitar solo marcas `Mn`, se usa `unicode-general-category` junto a `unicode-normalization`. La migración ejecuta el esquema existente y la actualización a v1 en una transacción inmediata.

### Decisión pendiente

- La variante `B C` del término `A B` satisface las reglas de colisión. En una pasada, `B C C` pasa a `A B C`. En la segunda, el sufijo `B C` vuelve a coincidir. La idempotencia universal requiere ajustar las coincidencias admitidas o la validación de entradas.
- El ejemplo `Taurí`/`tauri` de la especificación tiene claves normalizadas idénticas. El diseño rechaza también las variantes iguales al término propio. El escenario de acentos necesita un ejemplo con claves distintas si se conserva esa regla.
