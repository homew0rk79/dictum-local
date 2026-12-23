# Informe de archivo: local-prisma-revamp

**Fecha**: 2026-12-22
**Destino**: `openspec/changes/archive/2026-12-22-local-prisma-revamp/`
**Veredicto final**: PASS WITH WARNINGS

## Alcance

Revamp Prisma de dictum: shell ES/EN, dictado exclusivamente local, modelos locales, migración de ajustes v2 y vocabulario compartido. Abarca los PR #10 a #26.

## Specs sincronizadas

Como no existían specs principales, cada delta se copió como spec completa:

| Dominio | Acción | Requisitos |
|---|---|---|
| app-shell-ui | Creada | 7 |
| local-dictation | Creada | 5 |
| local-models | Creada | 4 |
| settings-migration | Creada | 4 |
| vocabulary | Creada | 6 |

Total: 26 requisitos, igual que la matriz de la verificación.

## Verificación

- Primera pasada (`verify-report-1.md`): FAIL, con C1 a C7.
- Segunda pasada (`verify-report.md`): sin CRITICAL abiertos tras el addendum del orquestador. C7 se resolvió en PR #26 (merge `89ec03e`), con el test `live_final_correction_only_types_into_the_original_unmodified_target`.
- Suites reportadas: Rust 97 aprobadas (tras PR #26), frontend 44 aprobadas, tsc y clippy sin diagnósticos.

## Warnings aceptados

- C2: lectura de WAV en rutas UNC o de red elegidas por el usuario.
- W1: enlace voluntario de instalación de Ollama.
- W2: trazabilidad RED/GREEN incompleta en apply-progress.
- W3: ejemplo de STT retirado y referencia a `NOTAS.md` que no existe.
- W4: prueba de la cápsula acoplada a estilos y clases.
- W5: cobertura parcial de migración, duplicados y registro IPC.
- W6: diagnósticos técnicos todavía en inglés.

## Pruebas manuales pendientes en escritorio Windows

- Hotkey hold con Live desactivado (D4, UNTESTED).
- Corrección final de Live con editor estable (C7 y V15).
- Variante con dictado real (Parakeet, Whisper, Nemotron).
- Ollama: aceptación, caída y rechazo por `Protected`.
- Importación de carpeta de modelo y copia incompleta.
- Actualización de última dictación y tráfico de red solo a `127.0.0.1:11434`.

## Trazabilidad

- Engram (claves): `sdd/local-prisma-revamp/{proposal,spec,design,tasks,apply-progress,verify-report}`. IDs de observación pendientes de registrar.
- Archivos: `openspec/changes/archive/2026-12-22-local-prisma-revamp/` (proposal, design, tasks, explore, apply-progress, verify-report, verify-report-1, specs/)
